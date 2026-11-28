//! Coffee Can core.
//!
//! The user's own Google Sheet is the database. This crate knows the sheet's
//! layout, reads and writes it through the Sheets API, and computes what the
//! apps display. It holds no data of its own and talks to no other server.

pub mod catalog;
pub mod edits;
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

pub use edits::{HoldingPatch, LotPatch, NewHolding, NewLot, PriceInput};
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

/// What Google says about a symbol the user typed.
#[derive(Debug, Clone, PartialEq)]
pub enum SymbolStatus {
    /// Google has a price for it.
    Priced,
    /// Google knows the symbol but is not giving a price right now.
    KnownButUnpriced,
    /// The symbol is on an exchange Google does not serve in Sheets.
    UnsupportedExchange,
    NotFound,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SymbolCheck {
    /// The spelling that works in a sheet. People often copy symbols from the
    /// Google Finance website, which puts the exchange last (`GCW00:COMEX`);
    /// in a sheet it goes first.
    pub symbol: String,
    pub status: SymbolStatus,
    pub name: Option<String>,
    /// Per unit, in `currency`, converted from minor units such as pence.
    pub price: Option<f64>,
    pub currency: Option<String>,
    /// Google's own words when there is no price.
    pub message: Option<String>,
}

/// Spellings worth trying for what the user typed: as typed, and with the
/// two sides of a colon swapped.
fn symbol_candidates(input: &str) -> Vec<String> {
    let typed = input.trim().to_uppercase();
    let mut out = vec![typed.clone()];
    if let Some((left, right)) = typed.split_once(':') {
        let swapped = format!("{}:{}", right.trim(), left.trim());
        if !left.trim().is_empty() && !right.trim().is_empty() && swapped != typed {
            out.push(swapped);
        }
    }
    out
}

/// Reads one row of the scratch tab written by [`Engine::check_symbol`].
fn read_symbol_row(symbol: &str, row: &raw::Row) -> SymbolCheck {
    let price_cell = row.cell(1);
    let quote = row.cell(3).text().map(|c| c.to_uppercase());
    let (currency, scale) = match quote.as_deref() {
        Some(code) => {
            let (major, scale) = valuation::quote_unit(code);
            (Some(major.to_string()), scale)
        }
        None => (None, 1.0),
    };
    let message = price_cell.error().map(str::to_string);
    let status = match (price_cell.number(), message.as_deref()) {
        (Some(_), _) => SymbolStatus::Priced,
        (None, Some(m)) if m.contains("not authorized to access data for exchange") => {
            SymbolStatus::UnsupportedExchange
        }
        (None, Some(m)) if m.contains("Historical GOOGLEFINANCE data is not available") => {
            SymbolStatus::KnownButUnpriced
        }
        // The price formula's fallback hides Google's "not authorized" error, so
        // exchanges known to be refused are recognised by their prefix.
        _ if symbol.split_once(':').is_some_and(|(prefix, _)| {
            catalog::EXCHANGES
                .iter()
                .any(|e| !e.supported && e.prefix == prefix)
        }) =>
        {
            SymbolStatus::UnsupportedExchange
        }
        _ => SymbolStatus::NotFound,
    };
    SymbolCheck {
        symbol: symbol.to_string(),
        status,
        // The name formula falls back to the symbol itself; that is not a name.
        name: row.cell(2).text().filter(|name| name != symbol),
        price: price_cell.number().map(|p| p * scale),
        currency,
        message,
    }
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

    /// Runs one edit: read the sheet, plan the writes against what was read,
    /// apply them, and sync so the caller gets the portfolio as it now is.
    fn edit(
        &self,
        spreadsheet_id: &str,
        plan: impl FnOnce(&raw::Spreadsheet, &Book) -> Result<Vec<serde_json::Value>>,
    ) -> Result<Synced> {
        let (sheet, loaded) = self.load_with_sheet(spreadsheet_id)?;
        let requests = plan(&sheet, &loaded.book)?;
        if !requests.is_empty() {
            self.google.batch_update(spreadsheet_id, requests)?;
        }
        let mut synced = self.sync(spreadsheet_id, false)?;
        let mut repairs = loaded.repairs;
        repairs.append(&mut synced.repairs);
        synced.repairs = repairs;
        Ok(synced)
    }

    /// Adds a holding and its first lots. Returns the new holding's id.
    pub fn add_holding(
        &self,
        spreadsheet_id: &str,
        holding: &NewHolding,
        lots: &[NewLot],
    ) -> Result<(String, Synced)> {
        let id = new_id(repair::HOLDING_IDS.prefix);
        let lot_ids: Vec<String> = lots
            .iter()
            .map(|_| new_id(repair::LOT_IDS.prefix))
            .collect();
        let synced = self.edit(spreadsheet_id, |sheet, book| {
            edits::add_holding(sheet, book, holding, lots, &id, &lot_ids)
        })?;
        Ok((id, synced))
    }

    pub fn update_holding(
        &self,
        spreadsheet_id: &str,
        holding_id: &str,
        patch: &HoldingPatch,
    ) -> Result<Synced> {
        self.edit(spreadsheet_id, |sheet, book| {
            edits::update_holding(sheet, book, holding_id, patch)
        })
    }

    /// Deletes a holding and all its lots.
    pub fn delete_holding(&self, spreadsheet_id: &str, holding_id: &str) -> Result<Synced> {
        self.edit(spreadsheet_id, |sheet, book| {
            edits::delete_holding(sheet, book, holding_id)
        })
    }

    /// Adds a lot to a holding. Returns the new lot's id.
    pub fn add_lot(
        &self,
        spreadsheet_id: &str,
        holding_id: &str,
        lot: &NewLot,
    ) -> Result<(String, Synced)> {
        let id = new_id(repair::LOT_IDS.prefix);
        let synced = self.edit(spreadsheet_id, |sheet, book| {
            edits::add_lot(sheet, book, holding_id, lot, &id)
        })?;
        Ok((id, synced))
    }

    pub fn update_lot(
        &self,
        spreadsheet_id: &str,
        lot_id: &str,
        patch: &LotPatch,
    ) -> Result<Synced> {
        self.edit(spreadsheet_id, |sheet, book| {
            edits::update_lot(sheet, book, lot_id, patch)
        })
    }

    pub fn delete_lot(&self, spreadsheet_id: &str, lot_id: &str) -> Result<Synced> {
        self.edit(spreadsheet_id, |sheet, book| {
            edits::delete_lot(sheet, book, lot_id)
        })
    }

    /// Changes the currency every amount is shown in.
    pub fn set_view_currency(&self, spreadsheet_id: &str, code: &str) -> Result<Synced> {
        self.edit(spreadsheet_id, |sheet, _| {
            edits::set_view_currency(sheet, code)
        })
    }

    /// Asks Google about a symbol before the user commits to it.
    ///
    /// The app has no symbol search of its own (that would need a server), so
    /// it writes the price formula into a hidden scratch tab of the user's
    /// spreadsheet, reads what it evaluates to, and deletes the tab. Two
    /// requests.
    pub fn check_symbol(&self, spreadsheet_id: &str, input: &str) -> Result<SymbolCheck> {
        let candidates = symbol_candidates(input);
        if candidates[0].is_empty() {
            return Err(Error::InvalidInput("type a symbol to check".into()));
        }
        let mut seed = [0u8; 4];
        getrandom::getrandom(&mut seed).expect("system randomness");
        let sheet_id = i64::from(u32::from_le_bytes(seed) >> 2) + 1_000_000;
        let title = format!("_cc_scratch_{sheet_id}");

        use layout::Cell;
        let mut requests = vec![json!({"addSheet": {"properties": {
            "sheetId": sheet_id, "title": title, "hidden": true,
            "gridProperties": {"rowCount": candidates.len() + 1, "columnCount": 4},
        }}})];
        for (row, symbol) in candidates.iter().enumerate() {
            let key = formulas::a1(0, row);
            requests.push(layout::set_cells_request(
                sheet_id,
                row,
                0,
                &[
                    Cell::Text(symbol),
                    Cell::Formula(&formulas::price(&key)),
                    Cell::Formula(&formulas::name(&key)),
                    Cell::Formula(&formulas::quote_currency(&key)),
                ],
            ));
        }
        let written = self.google.batch_update_returning(
            spreadsheet_id,
            requests,
            &format!("'{title}'!A1:D{}", candidates.len()),
        );
        // Remove the scratch tab whatever happened to the read.
        let removed = self.google.batch_update(
            spreadsheet_id,
            vec![json!({"deleteSheet": {"sheetId": sheet_id}})],
        );
        let written = written?;
        removed?;

        let sheets = raw::parse(&written["updatedSpreadsheet"]);
        let scratch = sheets
            .tabs
            .iter()
            .find(|t| t.title.starts_with("_cc_scratch_"))
            .ok_or_else(|| Error::Unexpected("the symbol check returned no scratch tab".into()))?;
        let checks: Vec<SymbolCheck> = candidates
            .iter()
            .enumerate()
            .filter_map(|(row, symbol)| Some(read_symbol_row(symbol, scratch.row(row)?)))
            .collect();
        // Prefer a spelling with a price, then one Google at least recognises.
        let rank = |check: &SymbolCheck| match check.status {
            SymbolStatus::Priced => 0,
            SymbolStatus::KnownButUnpriced => 1,
            SymbolStatus::UnsupportedExchange => 2,
            SymbolStatus::NotFound => 3,
        };
        checks
            .into_iter()
            .min_by_key(rank)
            .ok_or_else(|| Error::Unexpected("the symbol check returned no rows".into()))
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
    fn an_edit_is_read_write_read() {
        let fake = Arc::new(FakeTransport::default());
        let settled = raw::testing::synced().to_string();
        for body in [settled.as_str(), "{}", settled.as_str()] {
            fake.push(200, body);
        }
        let holding = NewHolding {
            key: "MSFT".into(),
            name: None,
            asset_type: "Stocks".into(),
            subtype: String::new(),
            theme: String::new(),
            debt: false,
            currency: None,
            price: PriceInput::Ticker,
            yield_pct: None,
            income_monthly: None,
        };
        let lot = NewLot {
            quantity: 2.0,
            purchase_date: None,
            cost_basis: Some(900.0),
        };
        let (id, _) = Engine::with_google(client(&fake))
            .add_holding("s1", &holding, &[lot])
            .unwrap();
        assert!(repair::is_well_formed(&id, "h_"));
        let sent = fake.sent();
        assert_eq!(sent.len(), 3);
        let write = sent[1].body.as_deref().unwrap();
        assert!(write.contains("MSFT") && write.contains(&id));
    }

    #[test]
    fn a_rejected_edit_writes_nothing() {
        let fake = Arc::new(FakeTransport::default());
        fake.push(200, &raw::testing::synced().to_string());
        let result = Engine::with_google(client(&fake)).delete_holding("s1", "h_nope1");
        assert!(matches!(result, Err(Error::InvalidInput(_))));
        assert_eq!(fake.sent().len(), 1);
    }

    #[test]
    fn symbol_candidates_include_the_swapped_spelling() {
        assert_eq!(
            symbol_candidates(" gcw00:comex "),
            vec!["GCW00:COMEX", "COMEX:GCW00"]
        );
        assert_eq!(symbol_candidates("msft"), vec!["MSFT"]);
        assert_eq!(symbol_candidates("LON:"), vec!["LON:"]);
    }

    /// A scratch-tab response shaped like the one Google returns.
    fn scratch_response(rows: &[(&str, serde_json::Value, &str, &str)]) -> String {
        let text = |s: &str| {
            if s.is_empty() {
                json!({})
            } else {
                json!({"userEnteredValue": {"stringValue": s}, "effectiveValue": {"stringValue": s}})
            }
        };
        let rows: Vec<_> = rows
            .iter()
            .map(|(symbol, price, name, currency)| json!({"values": [text(symbol), {"effectiveValue": price}, text(name), text(currency)]}))
            .collect();
        json!({"updatedSpreadsheet": {"sheets": [
            {"properties": {"sheetId": 1, "title": "Holdings", "index": 0}},
            {"properties": {"sheetId": 5_000_000, "title": "_cc_scratch_5000000", "index": 6}, "data": [{"rowData": rows}]},
        ]}})
        .to_string()
    }

    #[test]
    fn check_symbol_prefers_the_spelling_google_prices_and_removes_the_tab() {
        let no_data = json!({"errorValue": {"type": "N_A", "message": "the query for the symbol: 'VOD:LON' returned no data."}});
        let fake = Arc::new(FakeTransport::default());
        fake.push(
            200,
            &scratch_response(&[
                ("VOD:LON", no_data, "VOD:LON", ""),
                (
                    "LON:VOD",
                    json!({"numberValue": 104.1}),
                    "Vodafone Group plc",
                    "GBX",
                ),
            ]),
        );
        fake.push(200, "{}");
        let check = Engine::with_google(client(&fake))
            .check_symbol("s1", "vod:lon")
            .unwrap();
        assert_eq!(check.symbol, "LON:VOD");
        assert_eq!(check.status, SymbolStatus::Priced);
        assert_eq!(check.name.as_deref(), Some("Vodafone Group plc"));
        assert_eq!(check.currency.as_deref(), Some("GBP"));
        assert!((check.price.unwrap() - 1.041).abs() < 1e-9);
        let sent = fake.sent();
        assert_eq!(sent.len(), 2);
        assert!(sent[1].body.as_deref().unwrap().contains("deleteSheet"));
    }

    #[test]
    fn check_symbol_tells_refused_from_unknown_from_unsupported() {
        let refused = json!({"errorValue": {"message": "Historical GOOGLEFINANCE data is not available outside of the Google Sheets UI."}});
        let no_data = || json!({"errorValue": {"message": "returned no data."}});
        let check = |input: &str, rows: &[(&str, serde_json::Value, &str, &str)]| {
            let fake = Arc::new(FakeTransport::default());
            fake.push(200, &scratch_response(rows));
            fake.push(200, "{}");
            Engine::with_google(client(&fake))
                .check_symbol("s1", input)
                .unwrap()
        };
        let gold = check(
            "COMEX:GCW00",
            &[
                ("COMEX:GCW00", refused, "COMEX:GCW00", ""),
                ("GCW00:COMEX", no_data(), "GCW00:COMEX", ""),
            ],
        );
        assert_eq!(
            (gold.status, gold.name),
            (SymbolStatus::KnownButUnpriced, None)
        );
        let tokyo = check(
            "TYO:7203",
            &[
                ("TYO:7203", no_data(), "TYO:7203", ""),
                ("7203:TYO", no_data(), "7203:TYO", ""),
            ],
        );
        assert_eq!(tokyo.status, SymbolStatus::UnsupportedExchange);
        assert_eq!(
            check("NOPE", &[("NOPE", no_data(), "NOPE", "")]).status,
            SymbolStatus::NotFound
        );
    }

    #[test]
    fn check_symbol_still_removes_the_tab_when_the_write_fails() {
        let fake = Arc::new(FakeTransport::default());
        fake.push(400, r#"{"error":{"code":400,"message":"bad"}}"#);
        fake.push(200, "{}");
        assert!(Engine::with_google(client(&fake))
            .check_symbol("s1", "MSFT")
            .is_err());
        assert_eq!(fake.sent().len(), 2);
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
