//! Coffee Can core.
//!
//! The user's own Google Sheet is the database. This crate knows the sheet's
//! layout, reads and writes it through the Sheets API, and computes what the
//! apps display. It holds no data of its own and talks to no other server.

pub mod error;
pub mod formulas;
pub mod google;
pub mod layout;
pub mod model;
pub mod raw;
pub mod repair;
pub mod transport;
pub mod upkeep;
pub mod valuation;

pub use error::{Error, Result};
pub use google::{Google, TokenProvider};
pub use model::{Book, Holding, Lot, Notice, PriceSource};
pub use repair::Repair;
pub use valuation::{HoldingView, Line, LotView, PortfolioView};

use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;

/// A spreadsheet this app created in the user's Drive.
#[derive(Debug, Clone, PartialEq)]
pub struct SpreadsheetRef {
    pub id: String,
    pub name: String,
    pub url: String,
}

#[derive(Debug, Clone)]
pub struct CreateOptions {
    /// File name in Drive.
    pub title: String,
    /// ISO 4217 code every amount is shown in, such as `USD`.
    pub view_currency: String,
    /// IANA zone, such as `America/New_York`. Decides what "today" means.
    pub time_zone: String,
    /// Recorded in Settings as `created_with`.
    pub app_version: String,
}

/// The portfolio as read from the sheet, with what was fixed on the way and
/// what the user should look at.
#[derive(Debug, Clone, PartialEq)]
pub struct Loaded {
    pub book: Book,
    /// Fixes the app applied to the sheet during this load.
    pub repairs: Vec<Repair>,
    /// Problems the app does not fix by itself.
    pub notices: Vec<Notice>,
}

/// The result of a sync: what to display, plus what happened on the way.
#[derive(Debug, Clone, PartialEq)]
pub struct Synced {
    pub view: PortfolioView,
    /// Fixes and upkeep the app applied to the sheet during this sync.
    pub repairs: Vec<Repair>,
    /// Problems the app does not fix by itself.
    pub notices: Vec<Notice>,
    /// True when the app had to write to the sheet to get fresh quotes.
    pub nudged: bool,
}

/// What the cache file holds. It is disposable: deleting it loses nothing.
#[derive(serde::Serialize, serde::Deserialize)]
struct Cached {
    /// The sheet's `=NOW()` value at the last sync.
    sheet_now: Option<f64>,
    view: PortfolioView,
}

/// The current UTC time as `YYYY-MM-DD HH:MM UTC`.
fn utc_stamp() -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    // 25569 is the date serial of 1970-01-01.
    let stamp = model::datetime_from_serial(25_569.0 + seconds / 86_400.0).unwrap_or_default();
    format!("{stamp} UTC")
}

/// A fresh id: the prefix plus five characters that are hard to misread.
fn new_id(prefix: &str) -> String {
    const ALPHABET: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let mut bytes = [0u8; 5];
    getrandom::getrandom(&mut bytes).expect("system randomness");
    let tail: String = bytes
        .iter()
        .map(|b| ALPHABET[*b as usize % ALPHABET.len()] as char)
        .collect();
    format!("{prefix}{tail}")
}

/// Entry point for host apps and the CLI.
pub struct Engine {
    google: Google,
    cache_dir: Option<PathBuf>,
}

impl Engine {
    pub fn new(transport: Arc<dyn transport::Transport>, tokens: Arc<dyn TokenProvider>) -> Self {
        Self {
            google: Google::new(transport, tokens),
            cache_dir: None,
        }
    }

    pub fn with_google(google: Google) -> Self {
        Self {
            google,
            cache_dir: None,
        }
    }

    /// Keeps the last view of each spreadsheet in this directory, so the app
    /// has something to show at launch before the network answers.
    pub fn with_cache_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.cache_dir = Some(dir.into());
        self
    }

    fn cache_path(&self, spreadsheet_id: &str) -> Option<PathBuf> {
        let safe: String = spreadsheet_id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            .collect();
        Some(self.cache_dir.as_ref()?.join(format!("{safe}.json")))
    }

    fn read_cache(&self, spreadsheet_id: &str) -> Option<Cached> {
        let text = std::fs::read_to_string(self.cache_path(spreadsheet_id)?).ok()?;
        serde_json::from_str(&text).ok()
    }

    /// Best effort: a cache that cannot be written is not an error.
    fn write_cache(&self, spreadsheet_id: &str, cached: &Cached) {
        let Some(path) = self.cache_path(spreadsheet_id) else {
            return;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string(cached) {
            let _ = std::fs::write(path, text);
        }
    }

    /// The view from the last successful sync, if one was cached.
    pub fn cached_view(&self, spreadsheet_id: &str) -> Option<PortfolioView> {
        self.read_cache(spreadsheet_id).map(|cached| cached.view)
    }

    /// Reads the sheet and returns everything the main screen shows.
    ///
    /// Besides the repairs of [`Engine::load`], this keeps app-owned formulas,
    /// Settings rows and exchange-rate rows in place.
    ///
    /// Freshness: a sheet nobody has touched for a while recalculates when it
    /// is read, so its quotes are fresh. A sheet used in the last few minutes
    /// returns frozen values until something is written to it. The Settings
    /// `now` cell tells the two apart: if it has not moved since the last
    /// sync, or `force_refresh` is set, the app writes one cell and reads again.
    pub fn sync(&self, spreadsheet_id: &str, force_refresh: bool) -> Result<Synced> {
        let (sheet, mut loaded) = self.load_with_sheet(spreadsheet_id)?;
        let mut plan = upkeep::plan(&sheet, &loaded.book);

        let seen_before = self
            .read_cache(spreadsheet_id)
            .and_then(|cached| cached.sheet_now);
        let frozen = loaded.book.sheet_now.is_some() && loaded.book.sheet_now == seen_before;
        let mut nudged = false;
        // Any write recalculates the sheet, so upkeep already serves as a nudge.
        if plan.is_empty() && (force_refresh || frozen) {
            if let Some(request) = upkeep::nudge(&sheet, &utc_stamp()) {
                plan.requests.push(request);
                nudged = true;
            }
        }
        if !plan.is_empty() {
            self.google.batch_update(spreadsheet_id, plan.requests)?;
            let mut repairs = std::mem::take(&mut loaded.repairs);
            repairs.extend(plan.repairs);
            let (_, again) = self.load_with_sheet(spreadsheet_id)?;
            repairs.extend(again.repairs.iter().cloned());
            loaded = Loaded { repairs, ..again };
        }

        let view = valuation::value(&loaded.book);
        let cached = Cached {
            sheet_now: loaded.book.sheet_now,
            view,
        };
        self.write_cache(spreadsheet_id, &cached);
        Ok(Synced {
            view: cached.view,
            repairs: loaded.repairs,
            notices: loaded.notices,
            nudged,
        })
    }

    /// Creates a new, empty Coffee Can spreadsheet in the user's Drive.
    ///
    /// If a later step fails, the half-built file is moved to the trash so the
    /// user is not left with a spreadsheet the app cannot use.
    pub fn create_spreadsheet(&self, options: &CreateOptions) -> Result<SpreadsheetRef> {
        let currency = options.view_currency.as_str();
        if currency.len() != 3 || !currency.bytes().all(|b| b.is_ascii_uppercase()) {
            return Err(Error::InvalidInput(format!(
                "'{currency}' is not a three-letter currency code"
            )));
        }
        if options.title.trim().is_empty() {
            return Err(Error::InvalidInput("the spreadsheet needs a title".into()));
        }

        let created = self
            .google
            .create_spreadsheet(&layout::create_body(&options.title, &options.time_zone))?;
        let id = created["spreadsheetId"]
            .as_str()
            .ok_or_else(|| Error::Unexpected("create returned no spreadsheetId".into()))?
            .to_string();

        let finish = || -> Result<()> {
            self.google
                .batch_update(&id, layout::setup_requests(currency, &options.app_version))?;
            self.google.set_app_properties(
                &id,
                &json!({layout::APP_PROPERTY_KEY: layout::APP_PROPERTY_VALUE}),
            )?;
            Ok(())
        };
        if let Err(error) = finish() {
            let _ = self.google.trash_file(&id);
            return Err(error);
        }

        Ok(SpreadsheetRef {
            url: created["spreadsheetUrl"]
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| format!("https://docs.google.com/spreadsheets/d/{id}/edit")),
            name: options.title.clone(),
            id,
        })
    }

    /// Coffee Can spreadsheets this app can open, most recently changed first.
    pub fn find_spreadsheets(&self) -> Result<Vec<SpreadsheetRef>> {
        let listed = self
            .google
            .list_files_with_property(layout::APP_PROPERTY_KEY, layout::APP_PROPERTY_VALUE)?;
        let text = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_string();
        Ok(listed["files"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .map(|f| SpreadsheetRef {
                id: text(&f["id"]),
                name: text(&f["name"]),
                url: text(&f["webViewLink"]),
            })
            .collect())
    }

    /// Reads holdings and lots, repairing the layout and row identity first.
    ///
    /// Layout repairs are applied and the sheet read again until the layout is
    /// sound. Identity repairs and lot links are then applied in one write;
    /// the returned book already reflects them.
    pub fn load(&self, spreadsheet_id: &str) -> Result<Loaded> {
        self.load_with_sheet(spreadsheet_id)
            .map(|(_, loaded)| loaded)
    }

    /// [`Engine::load`], also returning the raw sheet as it was read. Row
    /// ids assigned during the load are in the book, not in the raw sheet.
    fn load_with_sheet(&self, spreadsheet_id: &str) -> Result<(raw::Spreadsheet, Loaded)> {
        const MAX_LAYOUT_PASSES: usize = 3;
        let mut repairs = Vec::new();
        let mut passes = 0;
        let sheet = loop {
            let response = self.google.get_by_data_filter(
                spreadsheet_id,
                &raw::read_body(),
                raw::READ_FIELDS,
            )?;
            let sheet = raw::parse(&response);
            let around = if repair::missing_tabs(&sheet).is_empty() {
                repair::Surroundings::default()
            } else {
                self.read_surroundings(spreadsheet_id)?
            };
            let plan = repair::plan_layout(&sheet, &around)?;
            if plan.is_empty() {
                break sheet;
            }
            passes += 1;
            if passes > MAX_LAYOUT_PASSES {
                return Err(Error::Unexpected(
                    "the spreadsheet layout did not settle after repairs".into(),
                ));
            }
            self.google.batch_update(spreadsheet_id, plan.requests)?;
            repairs.extend(plan.repairs);
        };

        let identify = |tab_key: &str, spec: &repair::IdentitySpec| {
            sheet
                .tab(tab_key)
                .map(|t| repair::plan_identity(t, spec, &mut || new_id(spec.prefix)))
                .unwrap_or_default()
        };
        let holdings = identify(layout::tab::HOLDINGS, &repair::HOLDING_IDS);
        let lots = identify(layout::tab::LOTS, &repair::LOT_IDS);
        let built = model::build(&sheet, &holdings.ids, &lots.ids);

        let mut plan = holdings.plan;
        plan.extend(lots.plan);
        plan.extend(built.plan);
        if !plan.is_empty() {
            self.google.batch_update(spreadsheet_id, plan.requests)?;
        }
        repairs.extend(plan.repairs);
        let loaded = Loaded {
            book: built.book,
            repairs,
            notices: built.notices,
        };
        Ok((sheet, loaded))
    }

    /// Lists every tab and reads the header row of the untagged ones, so a
    /// data tab that lost its tag can be recognised.
    fn read_surroundings(&self, spreadsheet_id: &str) -> Result<repair::Surroundings> {
        const MAX_CANDIDATES: usize = 20;
        let listing = self.google.get_spreadsheet(
            spreadsheet_id,
            &[],
            "sheets(properties(sheetId,title),developerMetadata(metadataKey))",
        )?;
        let sheets = listing["sheets"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let id_of =
            |sheet: &serde_json::Value| sheet["properties"]["sheetId"].as_i64().unwrap_or(0);
        let untagged: Vec<(i64, String)> = sheets
            .iter()
            .filter(|s| {
                !s["developerMetadata"].as_array().is_some_and(|entries| {
                    entries
                        .iter()
                        .any(|m| m["metadataKey"] == layout::meta::TAB)
                })
            })
            .map(|s| {
                (
                    id_of(s),
                    s["properties"]["title"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string(),
                )
            })
            .take(MAX_CANDIDATES)
            .collect();

        let mut headers: std::collections::HashMap<i64, Vec<String>> = Default::default();
        if !untagged.is_empty() {
            let ranges: Vec<String> = untagged
                .iter()
                .map(|(_, title)| format!("'{}'!1:1", title.replace('\'', "''")))
                .collect();
            let ranges: Vec<&str> = ranges.iter().map(String::as_str).collect();
            let rows = self.google.get_spreadsheet(
                spreadsheet_id,
                &ranges,
                "sheets(properties(sheetId),data(rowData(values(effectiveValue))))",
            )?;
            for sheet in rows["sheets"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default()
            {
                let cells = sheet["data"][0]["rowData"][0]["values"]
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or_default();
                let texts = cells.iter().map(|c| {
                    c["effectiveValue"]["stringValue"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string()
                });
                headers.insert(id_of(sheet), texts.collect());
            }
        }
        Ok(repair::Surroundings {
            untagged: untagged
                .into_iter()
                .map(|(sheet_id, title)| repair::UntaggedTab {
                    headers: headers.remove(&sheet_id).unwrap_or_default(),
                    sheet_id,
                    title,
                })
                .collect(),
            sheet_ids: sheets.iter().map(id_of).collect(),
        })
    }

    /// Where the tabs and columns of a spreadsheet currently are.
    pub fn read_layout(&self, spreadsheet_id: &str) -> Result<layout::Layout> {
        let response = self
            .google
            .get_spreadsheet(spreadsheet_id, &[], layout::LAYOUT_FIELDS)?;
        Ok(layout::parse_layout(&response))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::google::testing::{client, FakeTransport};
    use crate::transport::Method;

    fn options(currency: &str) -> CreateOptions {
        CreateOptions {
            title: "Coffee Can".into(),
            view_currency: currency.into(),
            time_zone: "America/New_York".into(),
            app_version: "0.1.0".into(),
        }
    }

    #[test]
    fn create_builds_then_tags_the_file() {
        let fake = Arc::new(FakeTransport::default());
        fake.push(200, r#"{"spreadsheetId":"s1","spreadsheetUrl":"https://docs.google.com/spreadsheets/d/s1/edit"}"#);
        fake.push(200, "{}");
        fake.push(200, r#"{"id":"s1"}"#);
        let made = Engine::with_google(client(&fake))
            .create_spreadsheet(&options("USD"))
            .unwrap();
        assert_eq!(made.id, "s1");
        let sent = fake.sent();
        assert_eq!(sent.len(), 3);
        assert!(sent[1].url.ends_with("/s1:batchUpdate"));
        assert_eq!(sent[2].method, Method::Patch);
        assert_eq!(
            sent[2].body.as_deref(),
            Some(r#"{"appProperties":{"coffeecan":"1"}}"#)
        );
    }

    #[test]
    fn create_trashes_the_file_when_setup_fails() {
        let fake = Arc::new(FakeTransport::default());
        fake.push(200, r#"{"spreadsheetId":"s1"}"#);
        fake.push(
            400,
            r#"{"error":{"code":400,"message":"Invalid requests[3]"}}"#,
        );
        fake.push(200, r#"{"id":"s1"}"#);
        let result = Engine::with_google(client(&fake)).create_spreadsheet(&options("USD"));
        assert_eq!(
            result,
            Err(Error::Google {
                status: 400,
                message: "Invalid requests[3]".into()
            })
        );
        let sent = fake.sent();
        assert_eq!(sent.len(), 3);
        assert_eq!(sent[2].body.as_deref(), Some(r#"{"trashed":true}"#));
    }

    #[test]
    fn create_rejects_a_bad_currency_before_calling_google() {
        let fake = Arc::new(FakeTransport::default());
        for bad in ["usd", "US", "EURO", ""] {
            let result = Engine::with_google(client(&fake)).create_spreadsheet(&options(bad));
            assert!(matches!(result, Err(Error::InvalidInput(_))), "{bad}");
        }
        assert!(fake.sent().is_empty());
    }

    #[test]
    fn new_ids_are_well_formed() {
        for _ in 0..200 {
            assert!(repair::is_well_formed(&new_id("h_"), "h_"));
        }
    }

    #[test]
    fn load_assigns_ids_and_links_in_one_write() {
        let fake = Arc::new(FakeTransport::default());
        fake.push(200, &raw::testing::seeded_by_hand().to_string());
        fake.push(200, "{}");
        let loaded = Engine::with_google(client(&fake)).load("s1").unwrap();
        assert_eq!(loaded.book.holdings.len(), 7);
        assert_eq!(loaded.repairs.len(), 16); // 7 holdings and 9 lots got ids
        assert_eq!(loaded.notices.len(), 2);

        let sent = fake.sent();
        assert_eq!(sent.len(), 2);
        assert!(sent[0].url.contains(":getByDataFilter"));
        let write: serde_json::Value =
            serde_json::from_str(sent[1].body.as_deref().unwrap()).unwrap();
        // 16 id cells, 16 row tags, 8 lot-to-holding links.
        assert_eq!(write["requests"].as_array().unwrap().len(), 40);
    }

    #[test]
    fn load_repairs_the_layout_then_reads_again() {
        let mut broken = raw::testing::seeded_by_hand();
        // The price column lost its tag.
        broken["sheets"][0]["data"][0]["columnMetadata"][8] = json!({});
        let fake = Arc::new(FakeTransport::default());
        fake.push(200, &broken.to_string());
        fake.push(200, "{}");
        fake.push(200, &raw::testing::seeded_by_hand().to_string());
        fake.push(200, "{}");
        let loaded = Engine::with_google(client(&fake)).load("s1").unwrap();
        assert_eq!(
            loaded.repairs[0],
            Repair::ColumnRetagged {
                tab: "holdings".into(),
                column: "price".into()
            }
        );
        assert_eq!(fake.sent().len(), 4);
    }

    fn temp_cache(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("coffeecan-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn sync_of_a_settled_sheet_is_one_read_and_no_writes() {
        let fake = Arc::new(FakeTransport::default());
        fake.push(200, &raw::testing::synced().to_string());
        let synced = Engine::with_google(client(&fake))
            .sync("s1", false)
            .unwrap();
        assert_eq!(fake.sent().len(), 1);
        assert!(synced.repairs.is_empty());
        assert!(!synced.nudged);

        let view = &synced.view;
        assert_eq!(view.view_currency, "USD");
        assert_eq!((view.assets > 680_000.0, view.debts), (true, 300_000.0));
        let vodafone = view.holdings.iter().find(|h| h.key == "LON:VOD").unwrap();
        assert_eq!(vodafone.price_currency, "GBP");
        assert!(
            vodafone.price.unwrap() < 5.0,
            "pence were converted to pounds"
        );
        assert_eq!(vodafone.name, "Vodafone Group plc");
        assert!(vodafone.as_of.as_deref().unwrap().starts_with("2026-11-27"));
        // Gold is refused by Google in this recording and is reported, not guessed.
        assert_eq!(view.unvalued, 1);
        assert!(view.total.day_change_partial);
    }

    #[test]
    fn sync_nudges_when_the_sheet_has_not_recalculated_since_last_time() {
        let cache = temp_cache("nudge");
        let fake = Arc::new(FakeTransport::default());
        let engine = Engine::with_google(client(&fake)).with_cache_dir(&cache);
        assert!(engine.cached_view("s1").is_none());

        fake.push(200, &raw::testing::synced().to_string());
        let first = engine.sync("s1", false).unwrap();
        assert!(!first.nudged);
        // Floats may differ in the last digit after a trip through JSON.
        let cached = engine
            .cached_view("s1")
            .expect("the first sync wrote the cache");
        assert_eq!(cached.holdings.len(), first.view.holdings.len());
        assert!((cached.total.value - first.view.total.value).abs() < 1e-6);

        // Same `now` value as last time: the quotes are frozen. Write, read again.
        fake.push(200, &raw::testing::synced().to_string());
        fake.push(200, "{}");
        fake.push(200, &raw::testing::synced().to_string());
        let second = engine.sync("s1", false).unwrap();
        assert!(second.nudged);
        let sent = fake.sent();
        assert_eq!(sent.len(), 4);
        assert!(sent[2].body.as_deref().unwrap().contains(" UTC"));
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn forced_refresh_writes_even_without_a_cache() {
        let fake = Arc::new(FakeTransport::default());
        fake.push(200, &raw::testing::synced().to_string());
        fake.push(200, "{}");
        fake.push(200, &raw::testing::synced().to_string());
        assert!(
            Engine::with_google(client(&fake))
                .sync("s1", true)
                .unwrap()
                .nudged
        );
    }

    #[test]
    fn sync_of_hand_typed_rows_assigns_ids_then_writes_formulas() {
        let fake = Arc::new(FakeTransport::default());
        let typed = raw::testing::seeded_by_hand().to_string();
        for body in [typed.as_str(), "{}", "{}", typed.as_str(), "{}"] {
            fake.push(200, body);
        }
        let synced = Engine::with_google(client(&fake))
            .sync("s1", false)
            .unwrap();
        assert!(synced
            .repairs
            .contains(&Repair::FormulasRestored { count: 16 }));
        assert!(
            !synced.nudged,
            "the upkeep write already refreshes the sheet"
        );
        assert_eq!(fake.sent().len(), 5);
    }

    #[test]
    fn utc_stamp_has_the_expected_shape() {
        let stamp = utc_stamp();
        assert_eq!(stamp.len(), "2026-11-29 10:00 UTC".len());
        assert!(stamp.ends_with(" UTC") && stamp.starts_with("20"));
    }

    #[test]
    fn load_stops_when_holdings_is_gone() {
        let mut broken = raw::testing::seeded_by_hand();
        broken["sheets"].as_array_mut().unwrap().remove(0);
        let fake = Arc::new(FakeTransport::default());
        fake.push(200, &broken.to_string());
        fake.push(200, r#"{"sheets":[{"properties":{"sheetId":2,"title":"Lots"},"developerMetadata":[{"metadataKey":"cc.tab"}]}]}"#);
        let result = Engine::with_google(client(&fake)).load("s1");
        assert_eq!(
            result,
            Err(Error::LayoutNeedsDecision(
                "the Holdings tab is missing".into()
            ))
        );
        assert_eq!(fake.sent().len(), 2);
    }

    #[test]
    fn find_lists_tagged_files() {
        let fake = Arc::new(FakeTransport::default());
        fake.push(
            200,
            r#"{"files":[{"id":"a","name":"Coffee Can","webViewLink":"https://x/a"}]}"#,
        );
        let found = Engine::with_google(client(&fake))
            .find_spreadsheets()
            .unwrap();
        assert_eq!(
            found,
            vec![SpreadsheetRef {
                id: "a".into(),
                name: "Coffee Can".into(),
                url: "https://x/a".into()
            }]
        );
        assert!(fake.sent()[0].url.contains("appProperties%20has"));
    }
}
