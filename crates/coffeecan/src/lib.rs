//! Coffee Can core.
//!
//! The user's own Google Sheet is the database. This crate knows the sheet's
//! layout, reads and writes it through the Sheets API, and computes what the
//! apps display. It holds no data of its own and talks to no other server.

pub mod allocation;
pub mod backfill;
pub mod catalog;
pub mod closed;
pub mod dates;
pub mod edits;
pub mod error;
pub mod estimate;
pub mod export;
#[cfg(feature = "ffi")]
pub mod ffi;
pub mod form;
pub mod formulas;
pub mod google;
pub mod history;
pub mod import;
pub mod income;
pub mod layout;
pub mod mcp;
pub mod model;
pub mod names;
pub mod performance;
pub mod private;
pub mod raw;
pub mod repair;
pub mod review;
pub mod sample;
pub mod scrub;
pub mod sharing;
pub mod tax;
pub mod tiles;
pub mod transport;
pub mod upkeep;
pub mod valuation;

#[cfg(feature = "ffi")]
uniffi::setup_scaffolding!();

pub use edits::{
    AccountPatch, BondTerms, HoldingPatch, HoldingSave, LotPatch, NewAccount, NewHolding, NewLot,
    PriceInput,
};
pub use error::{Error, Result};
pub use google::{Google, TokenProvider};
pub use history::{Change, History, HoldingChange, Recap, Series};
pub use model::{Book, Holding, Lot, Notice, PriceSource};
pub use repair::Repair;
pub use valuation::{
    AccountView, BondView, HoldingView, LastPrice, Line, LotView, Pieces, PortfolioView, Position,
};

use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;

/// A spreadsheet this app created in the user's Drive.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct SpreadsheetRef {
    pub id: String,
    pub name: String,
    pub url: String,
}

#[derive(Debug, Clone)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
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
    /// True when the spreadsheet is shared with the user to view only.
    pub view_only: bool,
    /// Fixes and upkeep the app applied to the sheet during this sync.
    pub repairs: Vec<Repair>,
    /// Problems the app does not fix by itself.
    pub notices: Vec<Notice>,
    /// True when the app had to write to the sheet to get fresh quotes.
    pub nudged: bool,
}

/// The rows of the two history tabs as last read, kept so that the next read
/// asks only for what was added since. Disposable, like the rest of the cache.
#[derive(serde::Serialize, serde::Deserialize)]
struct KeptLog {
    snapshots_id: i64,
    fx_id: i64,
    /// Every row, the header first, as Google gave them.
    snapshots: Vec<serde_json::Value>,
    fx: Vec<serde_json::Value>,
    /// The last row of each as text, as it was when read: the next read
    /// starts on that row, and goes on from the kept rows only if it is
    /// still the same.
    snapshots_end: String,
    fx_end: String,
}

/// How many rows of a history tab one request asks for.
const LOG_ROWS_AT_A_TIME: usize = 5_000;

/// What the cache file holds. It is disposable: deleting it loses nothing.
#[derive(serde::Serialize, serde::Deserialize)]
struct Cached {
    /// The sheet's `=NOW()` value at the last sync.
    sheet_now: Option<f64>,
    view: PortfolioView,
    /// The last price seen for each holding, for days Google gives none.
    #[serde(default)]
    last_prices: valuation::LastPrices,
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

/// The history after an update, plus what the update did.
#[derive(Debug, Clone, PartialEq)]
pub struct HistoryUpdate {
    pub history: History,
    /// Snapshot rows appended for today (zero when today was already logged
    /// and nothing changed).
    pub rows_logged: usize,
    /// True when the Snapshots or FX history tab was missing and was rebuilt.
    pub tabs_recreated: bool,
    /// Weekdays between app snapshots that were filled in during this update.
    pub dates_filled: usize,
    /// Symbols whose historical prices Google refused or does not have. Their
    /// holdings were filled with the last price the log had.
    pub series_missing: Vec<String>,
    /// The portfolio valued again after the update. A holding with no price
    /// today is shown at the last price in the log, which the first sync on a
    /// new device does not have yet.
    pub view: PortfolioView,
    /// Dates before first use that were reconstructed from purchase dates
    /// during this update. This happens once per spreadsheet.
    pub dates_estimated: usize,
    /// Why filling or estimating stopped early, if it did. The history is
    /// still returned.
    pub backfill_error: Option<String>,
}

/// What Google says about a symbol the user typed.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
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
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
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

/// Daily prices by symbol, as fetched for a backfill.
type SeriesBySymbol = std::collections::HashMap<String, std::collections::BTreeMap<i64, f64>>;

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
    /// The spreadsheets known to be shared with the user to view only: read,
    /// never written to. See [`Engine::check_access`].
    view_only: std::sync::Mutex<std::collections::HashSet<String>>,
}

impl Engine {
    pub fn new(transport: Arc<dyn transport::Transport>, tokens: Arc<dyn TokenProvider>) -> Self {
        Self {
            google: Google::new(transport, tokens),
            cache_dir: None,
            view_only: Default::default(),
        }
    }

    pub fn with_google(google: Google) -> Self {
        Self {
            google,
            cache_dir: None,
            view_only: Default::default(),
        }
    }

    /// Asks Google whether the user may change this spreadsheet, and keeps
    /// the answer: true when they may only view it. A spreadsheet somebody
    /// shared as a viewer is then read as it is. Nothing is repaired in it,
    /// no day is logged, and an edit is refused with [`Error::ViewOnly`]
    /// before anything is sent. Asked at each sync by the apps, since the
    /// owner can change the sharing at any time.
    pub fn check_access(&self, spreadsheet_id: &str) -> Result<bool> {
        if spreadsheet_id == sample::SAMPLE_ID {
            return Ok(true);
        }
        let view_only = !self.google.can_edit(spreadsheet_id)?;
        self.mark_view_only(spreadsheet_id, view_only);
        Ok(view_only)
    }

    fn mark_view_only(&self, spreadsheet_id: &str, view_only: bool) {
        let mut known = self.view_only.lock().unwrap_or_else(|e| e.into_inner());
        if view_only {
            known.insert(spreadsheet_id.to_string());
        } else {
            known.remove(spreadsheet_id);
        }
    }

    pub fn is_view_only(&self, spreadsheet_id: &str) -> bool {
        // The sample is nobody's to change.
        spreadsheet_id == sample::SAMPLE_ID
            || self
                .view_only
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .contains(spreadsheet_id)
    }

    /// The portfolio as it stands, read without anything being repaired,
    /// refreshed or written: for looking at what a change would do before
    /// it is made. The spreadsheet is treated as view only while it is read.
    pub fn look(&self, spreadsheet_id: &str) -> Result<PortfolioView> {
        let was = self.is_view_only(spreadsheet_id);
        self.mark_view_only(spreadsheet_id, true);
        let read = self.sync(spreadsheet_id, false);
        if spreadsheet_id != sample::SAMPLE_ID {
            self.mark_view_only(spreadsheet_id, was);
        }
        read.map(|synced| synced.view)
    }

    /// Every write to a spreadsheet goes through here or `write_returning`.
    /// One known to be view only is not written to. One that turns out to be
    /// (Google refuses the write, though the read before it went through) is
    /// remembered as such, and the caller is told so, not that access is lost.
    fn write(
        &self,
        spreadsheet_id: &str,
        requests: Vec<serde_json::Value>,
    ) -> Result<serde_json::Value> {
        if self.is_view_only(spreadsheet_id) {
            return Err(Error::ViewOnly);
        }
        self.refused(
            spreadsheet_id,
            self.google.batch_update(spreadsheet_id, requests),
        )
    }

    fn write_returning(
        &self,
        spreadsheet_id: &str,
        requests: Vec<serde_json::Value>,
        range: &str,
    ) -> Result<serde_json::Value> {
        if self.is_view_only(spreadsheet_id) {
            return Err(Error::ViewOnly);
        }
        let answer = self
            .google
            .batch_update_returning(spreadsheet_id, requests, range);
        self.refused(spreadsheet_id, answer)
    }

    fn refused(
        &self,
        spreadsheet_id: &str,
        answer: Result<serde_json::Value>,
    ) -> Result<serde_json::Value> {
        if let Err(Error::AccessLost(_)) = answer {
            self.mark_view_only(spreadsheet_id, true);
            return Err(Error::ViewOnly);
        }
        answer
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

    /// The values of the two history tabs, header first.
    ///
    /// The log only grows at its end, so the rows read before are kept on
    /// the device and only the rows after them are asked for. Each request
    /// starts on the last row kept: if that row is no longer what it was
    /// (rows deleted, sorted or changed by hand, or a tab made again), the
    /// whole log is read again. A change by hand to an earlier row is not
    /// seen until then.
    ///
    /// The rows come a set number at a time and are kept as they arrive, so
    /// a long log is never one slow answer, and a read that is cut short
    /// goes on from where it stopped the next time.
    fn read_log(
        &self,
        spreadsheet_id: &str,
        snapshots_id: i64,
        fx_id: i64,
    ) -> Result<(serde_json::Value, serde_json::Value)> {
        let path = self
            .cache_path(spreadsheet_id)
            .map(|p| p.with_extension("history.json"));
        let keep = |log: &KeptLog| {
            let Some(path) = &path else { return };
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Ok(text) = serde_json::to_string(log) {
                let _ = std::fs::write(path, text);
            }
        };
        let empty = || KeptLog {
            snapshots_id,
            fx_id,
            snapshots: Vec::new(),
            fx: Vec::new(),
            snapshots_end: String::new(),
            fx_end: String::new(),
        };
        let mut log = path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|text| serde_json::from_str::<KeptLog>(&text).ok())
            .filter(|k| k.snapshots_id == snapshots_id && k.fx_id == fx_id)
            .unwrap_or_else(empty);

        // Adds what one answer holds of a tab to the rows kept. `Ok(true)`
        // when the tab has more; `Err` when the row the request started on
        // is not the last one kept.
        fn take(
            values: &serde_json::Value,
            sheet_id: i64,
            kept: &mut Vec<serde_json::Value>,
            end: &mut String,
        ) -> std::result::Result<bool, ()> {
            let rows = values["valueRanges"]
                .as_array()
                .and_then(|ranges| {
                    ranges
                        .iter()
                        .find(|r| r["dataFilters"][0]["gridRange"]["sheetId"] == sheet_id)
                })
                .and_then(|r| r["valueRange"]["values"].as_array().cloned())
                .unwrap_or_default();
            let full = rows.len() >= LOG_ROWS_AT_A_TIME;
            let overlap = usize::from(!kept.is_empty());
            if overlap == 1 && rows.first().map(|r| r.to_string()).as_ref() != Some(&*end) {
                return Err(());
            }
            if let Some(last) = rows.last() {
                *end = last.to_string();
            }
            kept.extend(rows.into_iter().skip(overlap));
            Ok(full)
        }

        let (mut more_snapshots, mut more_fx) = (true, true);
        let mut restarts = 0;
        while more_snapshots || more_fx {
            let mut from = Vec::new();
            if more_snapshots {
                from.push((snapshots_id, log.snapshots.len().saturating_sub(1)));
            }
            if more_fx {
                from.push((fx_id, log.fx.len().saturating_sub(1)));
            }
            let kept_some = !(log.snapshots.is_empty() && log.fx.is_empty());
            let values =
                match self
                    .google
                    .values_of_sheets_from(spreadsheet_id, &from, LOG_ROWS_AT_A_TIME)
                {
                    // Rows were deleted from a tab since it was kept (a holding
                    // taken out with its history, or by hand): the row to start
                    // on is past the end of the sheet, which Google refuses.
                    // Read it all again.
                    Err(Error::Google { status: 400, .. }) if kept_some && restarts < 2 => {
                        restarts += 1;
                        log = empty();
                        (more_snapshots, more_fx) = (true, true);
                        continue;
                    }
                    other => other?,
                };
            let before = (log.snapshots.len(), log.fx.len());
            let taken = (|| {
                if more_snapshots {
                    more_snapshots = take(
                        &values,
                        snapshots_id,
                        &mut log.snapshots,
                        &mut log.snapshots_end,
                    )?;
                }
                if more_fx {
                    more_fx = take(&values, fx_id, &mut log.fx, &mut log.fx_end)?;
                }
                Ok::<(), ()>(())
            })();
            if taken.is_err() {
                // What was kept no longer matches the sheet: read it all again.
                restarts += 1;
                if restarts > 2 {
                    return Err(Error::Unexpected(
                        "the history tabs kept changing while they were read".into(),
                    ));
                }
                log = empty();
                (more_snapshots, more_fx) = (true, true);
                continue;
            }
            if (log.snapshots.len(), log.fx.len()) != before {
                keep(&log);
            }
        }
        Ok((log.snapshots.into(), log.fx.into()))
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

    /// When the cached view was written, in seconds since 1970: the last time
    /// the spreadsheet was read and valued, on this device.
    pub fn cached_at(&self, spreadsheet_id: &str) -> Option<i64> {
        let written = std::fs::metadata(self.cache_path(spreadsheet_id)?)
            .ok()?
            .modified()
            .ok()?;
        let since = written.duration_since(std::time::UNIX_EPOCH).ok()?;
        Some(since.as_secs() as i64)
    }

    /// The view from the last successful sync, if one was cached.
    pub fn cached_view(&self, spreadsheet_id: &str) -> Option<PortfolioView> {
        if spreadsheet_id == sample::SAMPLE_ID {
            return sample::sample(sample::day()).map(|(view, _)| view);
        }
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
        // The sample portfolio is carried in the app: Google is not asked.
        if spreadsheet_id == sample::SAMPLE_ID {
            let (view, _) = sample::sample(sample::day())
                .ok_or_else(|| Error::Unexpected("the sample portfolio cannot be read".into()))?;
            return Ok(Synced {
                view,
                view_only: true,
                repairs: Vec::new(),
                notices: Vec::new(),
                nudged: false,
            });
        }
        match self.sync_once(spreadsheet_id, force_refresh) {
            // Google refused a write of the upkeep: the spreadsheet is now
            // known to be view only, and is read again as one.
            Err(Error::ViewOnly) => self.sync_once(spreadsheet_id, force_refresh),
            done => done,
        }
    }

    fn sync_once(&self, spreadsheet_id: &str, force_refresh: bool) -> Result<Synced> {
        let (sheet, mut loaded) = self.load_with_sheet(spreadsheet_id)?;
        let view_only = self.is_view_only(spreadsheet_id);
        let mut plan = upkeep::plan(&sheet, &loaded.book);
        if view_only {
            // Somebody else's to keep up: read as it is.
            plan.requests.clear();
            plan.repairs.clear();
        }

        let seen_before = self
            .read_cache(spreadsheet_id)
            .and_then(|cached| cached.sheet_now);
        let frozen = loaded.book.sheet_now.is_some() && loaded.book.sheet_now == seen_before;
        let mut nudged = false;
        // Any write recalculates the sheet, so upkeep already serves as a nudge.
        if !view_only && plan.is_empty() && (force_refresh || frozen) {
            if let Some(request) = upkeep::nudge(&sheet, &utc_stamp()) {
                plan.requests.push(request);
                nudged = true;
            }
        }
        if !plan.is_empty() {
            self.write(spreadsheet_id, plan.requests)?;
            let mut repairs = std::mem::take(&mut loaded.repairs);
            repairs.extend(plan.repairs);
            let (_, again) = self.load_with_sheet(spreadsheet_id)?;
            repairs.extend(again.repairs.iter().cloned());
            loaded = Loaded { repairs, ..again };
        }

        // Remember today's prices, and use remembered ones where today has none.
        let mut last_prices = self
            .read_cache(spreadsheet_id)
            .map(|cached| cached.last_prices)
            .unwrap_or_default();
        let today = loaded.book.sheet_now.map(|now| now.floor() as i64);
        let today = dates::iso(today.unwrap_or_else(dates::today_utc));
        for holding in &loaded.book.holdings {
            let quote = valuation::quote(&loaded.book, holding);
            if let Some(price) = quote.price {
                let last = valuation::LastPrice {
                    price,
                    currency: quote.currency,
                    date: today.clone(),
                };
                last_prices.insert(holding.id.clone(), last);
            }
        }
        let view = valuation::value_with(&loaded.book, &last_prices);
        let cached = Cached {
            sheet_now: loaded.book.sheet_now,
            view,
            last_prices,
        };
        self.write_cache(spreadsheet_id, &cached);
        Ok(Synced {
            view: cached.view,
            view_only,
            repairs: loaded.repairs,
            notices: loaded.notices,
            nudged,
        })
    }

    /// Reads the layout of the two history tabs, rebuilding either if the
    /// user deleted it. History restarts in a rebuilt tab.
    /// The history log as it stands in the spreadsheet, every row of it and
    /// as the app folds it. Reads only: nothing is repaired, logged or kept.
    /// For looking into a day that reads wrong.
    pub fn inspect_log(
        &self,
        spreadsheet_id: &str,
    ) -> Result<(Vec<(usize, history::SnapshotRow)>, history::Log)> {
        let found = self.read_layout(spreadsheet_id)?;
        let tab = |key: &str| {
            found
                .tab(key)
                .cloned()
                .ok_or_else(|| Error::Unexpected(format!("the spreadsheet has no {key} tab")))
        };
        let (snapshots, fx) = (tab(layout::tab::SNAPSHOTS)?, tab(layout::tab::FX_HISTORY)?);
        let (snapshot_rows, fx_rows) =
            self.read_log(spreadsheet_id, snapshots.sheet_id, fx.sheet_id)?;
        Ok((
            history::every_row(&snapshot_rows, &snapshots),
            history::parse_log(&snapshot_rows, &snapshots, &fx_rows, &fx),
        ))
    }

    fn history_tabs(
        &self,
        spreadsheet_id: &str,
    ) -> Result<(layout::TabLayout, layout::TabLayout, bool)> {
        let mut found = self.read_layout(spreadsheet_id)?;
        let wanted = [layout::tab::SNAPSHOTS, layout::tab::FX_HISTORY];
        let mut requests = Vec::new();
        let mut next_id = found.tabs.iter().map(|t| t.sheet_id).max().unwrap_or(0) + 1;
        for key in wanted {
            if found.tab(key).is_none() {
                let spec = layout::tab_spec(key).expect("history tabs have specs");
                requests.push(layout::add_tab_request(spec, next_id));
                requests.extend(layout::tab_setup_requests(spec, next_id, "USD", ""));
                next_id += 1;
            }
        }
        let recreated = !requests.is_empty();
        if recreated {
            self.write(spreadsheet_id, requests)?;
            found = self.read_layout(spreadsheet_id)?;
        }
        // A sheet made by an earlier version may lack columns added since
        // (account, owner, tax treatment). Add them at the end.
        let mut additions = Vec::new();
        for key in wanted {
            let (Some(tab), Some(spec)) = (found.tab(key), layout::tab_spec(key)) else {
                continue;
            };
            let missing: Vec<_> = spec
                .columns
                .iter()
                .filter(|c| tab.column(c.key).is_none())
                .collect();
            if missing.is_empty() {
                continue;
            }
            additions.push(json!({"appendDimension": {
                "sheetId": tab.sheet_id, "dimension": "COLUMNS", "length": missing.len(),
            }}));
            for (offset, column) in missing.into_iter().enumerate() {
                let index = tab.column_count as usize + offset;
                additions.push(layout::set_text_request(
                    tab.sheet_id,
                    0,
                    index,
                    column.header,
                    true,
                ));
                additions.push(layout::column_metadata_request(
                    tab.sheet_id,
                    index,
                    column.key,
                ));
            }
        }
        if !additions.is_empty() {
            self.write(spreadsheet_id, additions)?;
            found = self.read_layout(spreadsheet_id)?;
        }
        let tab = |key: &str| {
            found
                .tab(key)
                .cloned()
                .ok_or_else(|| Error::Unexpected(format!("the {key} tab could not be created")))
        };
        Ok((tab(wanted[0])?, tab(wanted[1])?, recreated))
    }

    /// Logs today's snapshot if needed and returns the history.
    ///
    /// Meant to run after [`Engine::sync`] has put the portfolio on screen:
    /// it reads the whole log, which grows with every day of use.
    ///
    /// "Today" is the date in the spreadsheet's own time zone, read from the
    /// sheet's clock, so a user who travels does not get two snapshots for
    /// one day or none.
    pub fn update_history(&self, spreadsheet_id: &str) -> Result<HistoryUpdate> {
        if spreadsheet_id == sample::SAMPLE_ID {
            let (view, history) = sample::sample(sample::day())
                .ok_or_else(|| Error::Unexpected("the sample portfolio cannot be read".into()))?;
            return Ok(HistoryUpdate {
                history,
                rows_logged: 0,
                tabs_recreated: false,
                dates_filled: 0,
                series_missing: Vec::new(),
                view,
                dates_estimated: 0,
                backfill_error: None,
            });
        }
        match self.history_once(spreadsheet_id) {
            // As in `sync`: found to be view only on the way, read again as one.
            Err(Error::ViewOnly) => self.history_once(spreadsheet_id),
            done => done,
        }
    }

    fn history_once(&self, spreadsheet_id: &str) -> Result<HistoryUpdate> {
        let (sheet, loaded) = self.load_with_sheet(spreadsheet_id)?;
        let book = &loaded.book;
        let view_only = self.is_view_only(spreadsheet_id);
        let (snapshots, fx, tabs_recreated) = if view_only {
            // The log is read as it stands. Where its tabs are missing there
            // is no history to show, and none is made in a sheet that is not
            // the user's to change.
            let found = self.read_layout(spreadsheet_id)?;
            let tab = |key: &str| found.tab(key).cloned();
            match (tab(layout::tab::SNAPSHOTS), tab(layout::tab::FX_HISTORY)) {
                (Some(snapshots), Some(fx)) => (snapshots, fx, false),
                _ => {
                    let last_prices = self
                        .read_cache(spreadsheet_id)
                        .map(|cached| cached.last_prices)
                        .unwrap_or_default();
                    let view_rate = valuation::rate_to_usd(book, &book.view_currency);
                    return Ok(HistoryUpdate {
                        view: valuation::value_with(book, &last_prices),
                        history: history::build(
                            &history::Log::default(),
                            &book.view_currency,
                            view_rate,
                        ),
                        rows_logged: 0,
                        tabs_recreated: false,
                        dates_filled: 0,
                        series_missing: Vec::new(),
                        dates_estimated: 0,
                        backfill_error: None,
                    });
                }
            }
        } else {
            self.history_tabs(spreadsheet_id)?
        };

        let (mut snapshot_rows, mut fx_rows) =
            self.read_log(spreadsheet_id, snapshots.sheet_id, fx.sheet_id)?;
        // What was sold is not held after its sale: rows that say so (of
        // something entered and then recorded as sold on a day long past)
        // are taken out. Deleted holdings keep their past.
        if !view_only && !book.closed.is_empty() {
            let held = book.holdings.iter().map(|h| h.id.clone()).collect();
            let every = history::every_row(&snapshot_rows, &snapshots);
            let gone = history::rows_after_sale(&every, &held, &book.closed);
            if !gone.is_empty() {
                // Rows are only ever added at the end, so these numbers
                // hold even if another device logs in the meantime.
                for part in gone.chunks(500) {
                    let requests = part
                        .iter()
                        .map(|(start, end)| {
                            layout::delete_rows_request(snapshots.sheet_id, *start, *end)
                        })
                        .collect();
                    self.write(spreadsheet_id, requests)?;
                }
                (snapshot_rows, fx_rows) =
                    self.read_log(spreadsheet_id, snapshots.sheet_id, fx.sheet_id)?;
            }
        }
        let mut log = history::parse_log(&snapshot_rows, &snapshots, &fx_rows, &fx);

        let today = book
            .sheet_now
            .map(|now| now.floor() as i64)
            .unwrap_or_else(dates::today_utc);
        let new_rows = history::rows_to_append(&log, today, &history::today_rows(book, today));
        let new_rates = history::fx_to_append(&log, today, book);
        let mut requests = Vec::new();
        if !new_rows.is_empty() {
            let cells: Vec<_> = new_rows
                .iter()
                .map(|row| history::snapshot_cells(row, &snapshots))
                .collect();
            requests.push(layout::append_cells_request(snapshots.sheet_id, &cells));
        }
        if !new_rates.is_empty() {
            let cells: Vec<_> = new_rates
                .iter()
                .map(|row| history::fx_cells(row, &fx))
                .collect();
            requests.push(layout::append_cells_request(fx.sheet_id, &cells));
        }
        // Viewing only, today is still shown, from what was just read: it is
        // not written into the log, which is the owner's to keep.
        if !requests.is_empty() && !view_only {
            self.write(spreadsheet_id, requests)?;
        }
        let rows_logged = if view_only { 0 } else { new_rows.len() };
        log.merge(new_rows, new_rates);

        // Fill the weekdays the app was not opened. Best effort: whatever goes
        // wrong here, the history that exists is still returned.
        let mut dates_filled = 0;
        let mut series_missing = Vec::new();
        let mut backfill_error = None;
        let backfill = (!view_only)
            .then(|| backfill::plan(&log, book, today))
            .flatten();
        if let Some(plan) = backfill {
            let filled =
                self.fetch_series(spreadsheet_id, &plan.queries)
                    .and_then(|(prices, missing)| {
                        let (rows, rates) = backfill::rows(&log, book, &plan, &prices);
                        self.append_history(spreadsheet_id, &snapshots, &fx, &rows, &rates)?;
                        Ok((rows, rates, missing))
                    });
            match filled {
                Ok((rows, rates, missing)) => {
                    log.merge(rows, rates);
                    dates_filled = plan.dates.len();
                    series_missing = missing;
                }
                Err(error) => backfill_error = Some(error.to_string()),
            }
        }

        // Reconstruct from purchase dates what the app did not log itself,
        // for the holdings whose dated lots have changed since it was last
        // done (all of them the first time).
        let mut dates_estimated = 0;
        let estimate = (!view_only)
            .then(|| estimate::plan(&log, book, today))
            .flatten();
        if let Some(plan) = estimate {
            let estimated =
                self.fetch_series(spreadsheet_id, &plan.queries)
                    .and_then(|(prices, missing)| {
                        let (rows, rates) = estimate::rows(&log, book, &plan, &prices, today);
                        self.append_history(spreadsheet_id, &snapshots, &fx, &rows, &rates)?;
                        let done = upkeep::set_setting(
                            &sheet,
                            layout::setting::HISTORY_ESTIMATED,
                            &dates::iso(today),
                        );
                        if let Some(request) = done {
                            self.write(spreadsheet_id, vec![request])?;
                        }
                        Ok((rows, rates, missing))
                    });
            match estimated {
                Ok((rows, rates, missing)) => {
                    dates_estimated = rows
                        .iter()
                        .map(|r| r.date)
                        .collect::<std::collections::BTreeSet<_>>()
                        .len();
                    log.merge(rows, rates);
                    for symbol in missing {
                        if !series_missing.contains(&symbol) {
                            series_missing.push(symbol);
                        }
                    }
                }
                Err(error) => backfill_error = Some(error.to_string()),
            }
        }

        // The log knows the last price of every holding it ever saw. Keep those
        // for holdings that have none today, and value the portfolio again.
        let mut cached = self.read_cache(spreadsheet_id);
        let mut last_prices = cached
            .as_ref()
            .map(|c| c.last_prices.clone())
            .unwrap_or_default();
        for row in &log.rows {
            let (Some(price), date) = (row.price, dates::iso(row.date)) else {
                continue;
            };
            let newer = last_prices
                .get(&row.holding_id)
                .is_none_or(|known| known.date <= date);
            if newer {
                let last = valuation::LastPrice {
                    price,
                    currency: row.currency.clone(),
                    date,
                };
                last_prices.insert(row.holding_id.clone(), last);
            }
        }
        let view = valuation::value_with(book, &last_prices);
        if let Some(cached) = cached.as_mut() {
            cached.last_prices = last_prices;
            cached.view = view.clone();
            self.write_cache(spreadsheet_id, cached);
        }

        let view_rate = valuation::rate_to_usd(book, &book.view_currency);
        Ok(HistoryUpdate {
            view,
            history: history::build(&log, &book.view_currency, view_rate),
            rows_logged,
            tabs_recreated,
            dates_filled,
            series_missing,
            dates_estimated,
            backfill_error,
        })
    }

    /// Appends rows to the two history tabs, a thousand at a time.
    fn append_history(
        &self,
        spreadsheet_id: &str,
        snapshots: &layout::TabLayout,
        fx: &layout::TabLayout,
        rows: &[history::SnapshotRow],
        rates: &[history::FxRow],
    ) -> Result<()> {
        const CHUNK: usize = 1000;
        for chunk in rows.chunks(CHUNK) {
            let cells: Vec<_> = chunk
                .iter()
                .map(|row| history::snapshot_cells(row, snapshots))
                .collect();
            self.write(
                spreadsheet_id,
                vec![layout::append_cells_request(snapshots.sheet_id, &cells)],
            )?;
        }
        for chunk in rates.chunks(CHUNK) {
            let cells: Vec<_> = chunk.iter().map(|row| history::fx_cells(row, fx)).collect();
            self.write(
                spreadsheet_id,
                vec![layout::append_cells_request(fx.sheet_id, &cells)],
            )?;
        }
        Ok(())
    }

    /// Writes one batch of historical formulas into the scratch tab (creating
    /// it first when `create` is set) and reads back what they evaluate to.
    fn scratch_batch(
        &self,
        spreadsheet_id: &str,
        scratch_id: i64,
        create: bool,
        queries: &[backfill::Query],
        rows: usize,
    ) -> Result<Vec<backfill::Outcome>> {
        use layout::Cell;
        let title = format!("_cc_scratch_{scratch_id}");
        let columns = backfill::BATCH * 2;
        let formulas: Vec<String> = queries.iter().map(backfill::formula).collect();
        // Every slot is written, so formulas left from the previous batch go.
        let cells: Vec<Cell> = (0..columns)
            .map(|c| match formulas.get(c / 2) {
                Some(formula) if c % 2 == 0 => Cell::Formula(formula),
                _ => Cell::Blank,
            })
            .collect();
        let mut requests = Vec::new();
        if create {
            requests.push(json!({"addSheet": {"properties": {
                "sheetId": scratch_id, "title": title, "hidden": true,
                "gridProperties": {"rowCount": rows, "columnCount": columns},
            }}}));
        }
        requests.push(layout::set_cells_request(scratch_id, 0, 0, &cells));
        let range = format!("'{title}'!A1:{}{rows}", layout::column_letters(columns - 1));
        let written = self.write_returning(spreadsheet_id, requests, &range)?;
        let parsed = raw::parse(&written["updatedSpreadsheet"]);
        let scratch = parsed
            .tabs
            .iter()
            .find(|t| t.title == title)
            .ok_or_else(|| Error::Unexpected("the scratch tab was not returned".into()))?;
        Ok(backfill::parse_scratch(scratch, queries))
    }

    /// Fetches the series a backfill plan needs, a few at a time, through a
    /// hidden scratch tab that is removed afterwards. Returns the series that
    /// came back, by symbol, and the symbols that did not.
    fn fetch_series(
        &self,
        spreadsheet_id: &str,
        queries: &[backfill::Query],
    ) -> Result<(SeriesBySymbol, Vec<String>)> {
        let mut seed = [0u8; 4];
        getrandom::getrandom(&mut seed).expect("system randomness");
        let scratch_id = i64::from(u32::from_le_bytes(seed) >> 2) + 1_000_000;
        let rows = queries.iter().map(backfill::Query::rows).max().unwrap_or(3);

        let mut created = false;
        let mut prices = SeriesBySymbol::new();
        let mut missing = Vec::new();
        let mut fetch = || -> Result<()> {
            let mut refused: Vec<&backfill::Query> = Vec::new();
            for batch in queries.chunks(backfill::BATCH) {
                let outcomes =
                    self.scratch_batch(spreadsheet_id, scratch_id, !created, batch, rows)?;
                created = true;
                for (query, outcome) in batch.iter().zip(outcomes) {
                    match outcome {
                        // A symbol may be asked for twice (daily and weekly ranges).
                        backfill::Outcome::Prices(series) => {
                            prices
                                .entry(query.symbol.clone())
                                .or_default()
                                .extend(series);
                        }
                        backfill::Outcome::Refused => refused.push(query),
                        backfill::Outcome::NoData => missing.push(query.symbol.clone()),
                    }
                }
            }
            // One more try for refused series, each alone and ending a day
            // earlier: both have been seen to turn a refusal into an answer.
            for query in refused {
                let earlier = backfill::Query {
                    end: query.end - 1,
                    ..query.clone()
                };
                let again = self.scratch_batch(
                    spreadsheet_id,
                    scratch_id,
                    false,
                    std::slice::from_ref(&earlier),
                    rows,
                )?;
                match again.into_iter().next() {
                    Some(backfill::Outcome::Prices(series)) => {
                        prices
                            .entry(query.symbol.clone())
                            .or_default()
                            .extend(series);
                    }
                    _ if !missing.contains(&query.symbol) => missing.push(query.symbol.clone()),
                    _ => {}
                }
            }
            Ok(())
        };
        let outcome = fetch();
        if created {
            // Remove the scratch tab whether or not the fetch succeeded.
            let _ = self.write(
                spreadsheet_id,
                vec![json!({"deleteSheet": {"sheetId": scratch_id}})],
            );
        }
        outcome?;
        Ok((prices, missing))
    }

    /// Runs one edit: read the sheet, plan the writes against what was read,
    /// apply them, and sync so the caller gets the portfolio as it now is.
    fn edit(
        &self,
        spreadsheet_id: &str,
        plan: impl FnOnce(&raw::Spreadsheet, &Book) -> Result<Vec<serde_json::Value>>,
    ) -> Result<Synced> {
        if self.is_view_only(spreadsheet_id) {
            return Err(Error::ViewOnly);
        }
        let (sheet, loaded) = self.load_with_sheet(spreadsheet_id)?;
        let requests = plan(&sheet, &loaded.book)?;
        if !requests.is_empty() {
            self.write(spreadsheet_id, requests)?;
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

    /// Applies everything the holding editor changed in one write: the
    /// holding's fields, changed lots, new lots and deleted lots.
    pub fn save_holding(
        &self,
        spreadsheet_id: &str,
        holding_id: &str,
        save: &HoldingSave,
    ) -> Result<Synced> {
        let new_ids: Vec<String> = save
            .new_lots
            .iter()
            .map(|_| new_id(repair::LOT_IDS.prefix))
            .collect();
        self.edit(spreadsheet_id, |sheet, book| {
            edits::save_holding(sheet, book, holding_id, save, &new_ids)
        })
    }

    /// Deletes a holding and all its lots.
    pub fn delete_holding(&self, spreadsheet_id: &str, holding_id: &str) -> Result<Synced> {
        self.edit(spreadsheet_id, |sheet, book| {
            edits::delete_holding(sheet, book, holding_id)
        })
    }

    /// Deletes a holding, its lots and every row the history log has of it:
    /// for something entered by mistake, which should not stay in the chart
    /// (Isaac, 2026-12-04). The one place the app takes rows out of the log.
    /// The log's rows go first: if that fails the holding is still there to
    /// try again with. What was sold or paid stays recorded.
    pub fn delete_holding_and_history(
        &self,
        spreadsheet_id: &str,
        holding_id: &str,
    ) -> Result<Synced> {
        if self.is_view_only(spreadsheet_id) {
            return Err(Error::ViewOnly);
        }
        let (_, loaded) = self.load_with_sheet(spreadsheet_id)?;
        let known = loaded.book.holdings.iter().any(|h| h.id == holding_id);
        let found = self.read_layout(spreadsheet_id)?;
        let tabs = found
            .tab(layout::tab::SNAPSHOTS)
            .zip(found.tab(layout::tab::FX_HISTORY));
        if let (true, Some((snapshots, fx))) = (known, tabs) {
            let (rows, _) = self.read_log(spreadsheet_id, snapshots.sheet_id, fx.sheet_id)?;
            let every = history::every_row(&rows, snapshots);
            // Rows are only ever added at the end, so these numbers hold
            // even if another device logs in the meantime.
            for part in history::stretches_of(&every, holding_id).chunks(500) {
                let requests = part
                    .iter()
                    .map(|(start, end)| {
                        layout::delete_rows_request(snapshots.sheet_id, *start, *end)
                    })
                    .collect();
                self.write(spreadsheet_id, requests)?;
            }
        }
        self.delete_holding(spreadsheet_id, holding_id)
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

    /// Adds an account. Returns the new account's id.
    pub fn add_account(
        &self,
        spreadsheet_id: &str,
        account: &NewAccount,
    ) -> Result<(String, Synced)> {
        let id = new_id(repair::ACCOUNT_IDS.prefix);
        let synced = self.edit(spreadsheet_id, |sheet, book| {
            edits::add_account(sheet, book, account, &id)
        })?;
        Ok((id, synced))
    }

    /// Changes an account. Renaming it renames it on every lot held in it.
    pub fn update_account(
        &self,
        spreadsheet_id: &str,
        account_id: &str,
        patch: &AccountPatch,
    ) -> Result<Synced> {
        self.edit(spreadsheet_id, |sheet, book| {
            edits::update_account(sheet, book, account_id, patch)
        })
    }

    /// Deletes an account that holds nothing.
    pub fn delete_account(&self, spreadsheet_id: &str, account_id: &str) -> Result<Synced> {
        self.edit(spreadsheet_id, |sheet, book| {
            edits::delete_account(sheet, book, account_id)
        })
    }

    /// Marks holdings as looked at today: their values stand as they are.
    pub fn mark_reviewed(&self, spreadsheet_id: &str, holding_ids: &[String]) -> Result<Synced> {
        let today = dates::iso(dates::today_utc());
        self.edit(spreadsheet_id, |sheet, book| {
            edits::mark_reviewed(sheet, book, holding_ids, &today)
        })
    }

    /// Records the sale of lots of a holding, or of parts of them, on
    /// `date`: they move to the Closed tab with what they paid while held.
    /// A holding with nothing left is removed.
    pub fn close_lots(
        &self,
        spreadsheet_id: &str,
        holding_id: &str,
        date: &str,
        sales: &[closed::Sale],
        note: &str,
    ) -> Result<Synced> {
        self.edit(spreadsheet_id, |sheet, book| {
            edits::close_lots(sheet, book, holding_id, date, sales, note)
        })
    }

    /// Records something bought and sold before the app knew of it: a row
    /// of the Closed tab, no holding and no history.
    pub fn add_closed(&self, spreadsheet_id: &str, lot: &closed::ClosedLot) -> Result<Synced> {
        self.edit(spreadsheet_id, |sheet, _| edits::add_closed(sheet, lot))
    }

    /// Puts right a sold lot, found again by what it said when it was read.
    pub fn update_closed(
        &self,
        spreadsheet_id: &str,
        was: &closed::ClosedLot,
        now: &closed::ClosedEdit,
    ) -> Result<Synced> {
        self.edit(spreadsheet_id, |sheet, book| {
            edits::update_closed(sheet, book, was, now)
        })
    }

    /// Takes the record of a sale out. What was sold is not put back.
    pub fn delete_closed(&self, spreadsheet_id: &str, was: &closed::ClosedLot) -> Result<Synced> {
        self.edit(spreadsheet_id, |sheet, book| {
            edits::delete_closed(sheet, book, was)
        })
    }

    /// Says how a sold lot's gain or loss is taxed: `short`, `long`,
    /// `exempt`, or empty for the app's own reading.
    pub fn set_closed_tax(
        &self,
        spreadsheet_id: &str,
        was: &closed::ClosedLot,
        kind: &str,
    ) -> Result<Synced> {
        self.edit(spreadsheet_id, |sheet, book| {
            edits::set_closed_tax(sheet, book, was, kind)
        })
    }

    /// Replaces the payments recorded for one holding with `payments`.
    pub fn save_distributions(
        &self,
        spreadsheet_id: &str,
        holding_id: &str,
        payments: &[valuation::Distribution],
    ) -> Result<Synced> {
        self.edit(spreadsheet_id, |sheet, book| {
            edits::save_distributions(sheet, book, holding_id, payments)
        })
    }

    /// Replaces the target allocations with `plans`.
    pub fn save_plans(
        &self,
        spreadsheet_id: &str,
        plans: &[allocation::TargetPlan],
    ) -> Result<Synced> {
        self.edit(spreadsheet_id, |sheet, _| edits::save_plans(sheet, plans))
    }

    /// Saves what the user typed for the tax estimate.
    pub fn set_tax_inputs(&self, spreadsheet_id: &str, inputs: &tax::TaxInputs) -> Result<Synced> {
        self.edit(spreadsheet_id, |sheet, _| {
            edits::set_tax_inputs(sheet, inputs)
        })
    }

    /// Keeps how a file from a bank or broker was read, for the next file of
    /// the same shape for the same account: in a Settings row of the
    /// spreadsheet, so that it is there on any Mac. It says where the columns
    /// are and nothing of what a file held.
    pub fn save_import_setup(
        &self,
        spreadsheet_id: &str,
        setup: &import::ImportSetup,
    ) -> Result<Synced> {
        self.edit(spreadsheet_id, |sheet, book| {
            let kept = import::with_setup(&book.import_setups, setup);
            let text = serde_json::to_string(&kept)
                .map_err(|e| Error::Unexpected(format!("the setup could not be written: {e}")))?;
            edits::set_setting(sheet, import::SETTING, layout::Cell::Text(&text))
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
        let written = self.write_returning(
            spreadsheet_id,
            requests,
            &format!("'{title}'!A1:D{}", candidates.len()),
        );
        // Remove the scratch tab whatever happened to the read.
        let removed = self.write(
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
    /// Deletes a spreadsheet: it goes to the trash of the user's Google
    /// Drive, where Google keeps it for thirty days and from where it can
    /// be put back. Only its owner can; for everybody it is shared with it
    /// is gone. The one thing here that takes a whole portfolio away, so
    /// the apps ask for its name to be typed first.
    pub fn delete_spreadsheet(&self, spreadsheet_id: &str) -> Result<()> {
        if spreadsheet_id == sample::SAMPLE_ID {
            return Err(Error::ViewOnly);
        }
        match self.google.trash_file(spreadsheet_id) {
            // Already gone is what was asked for.
            Ok(_) | Err(Error::SheetGone) => {}
            Err(Error::AccessLost(_)) => {
                return Err(Error::InvalidInput(
                    "Only the owner of this spreadsheet can delete it. You can hide it from this app instead."
                        .to_string(),
                ))
            }
            Err(other) => return Err(other),
        }
        self.mark_view_only(spreadsheet_id, false);
        if let Some(dir) = &self.cache_dir {
            // What was kept of it on this device goes too.
            if let Ok(entries) = std::fs::read_dir(dir) {
                for entry in entries.flatten() {
                    if entry
                        .file_name()
                        .to_string_lossy()
                        .starts_with(spreadsheet_id)
                    {
                        let _ = std::fs::remove_file(entry.path());
                    }
                }
            }
        }
        Ok(())
    }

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

    /// A spreadsheet the user chose in Google's file picker, which is how
    /// one that somebody else shared with them comes within the app's reach.
    /// It must be one of the app's own: any other is refused here, before
    /// anything reads it as a portfolio or writes the app's tabs into it.
    pub fn picked_spreadsheet(&self, spreadsheet_id: &str) -> Result<SpreadsheetRef> {
        let layout = self.read_layout(spreadsheet_id)?;
        if layout.schema_version.is_none() && layout.tabs.iter().all(|tab| tab.key.is_none()) {
            return Err(Error::InvalidInput(
                "this is not a Coffee Can spreadsheet".into(),
            ));
        }
        Ok(SpreadsheetRef {
            id: spreadsheet_id.to_string(),
            name: layout.title,
            url: format!("https://docs.google.com/spreadsheets/d/{spreadsheet_id}/edit"),
        })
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
            // Viewing only, the layout is taken as it is found.
            if plan.is_empty() || self.is_view_only(spreadsheet_id) {
                break sheet;
            }
            passes += 1;
            if passes > MAX_LAYOUT_PASSES {
                return Err(Error::Unexpected(
                    "the spreadsheet layout did not settle after repairs".into(),
                ));
            }
            self.write(spreadsheet_id, plan.requests)?;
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
        let accounts = identify(layout::tab::ACCOUNTS, &repair::ACCOUNT_IDS);
        let built = model::build(&sheet, &holdings.ids, &lots.ids, &accounts.ids);

        let mut plan = holdings.plan;
        plan.extend(lots.plan);
        plan.extend(accounts.plan);
        plan.extend(built.plan);
        // Viewing only, rows without an id keep the one given them for this
        // reading; nothing is written into the sheet.
        if !self.is_view_only(spreadsheet_id) {
            if !plan.is_empty() {
                self.write(spreadsheet_id, plan.requests)?;
            }
            repairs.extend(plan.repairs);
        }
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
        assert_eq!(engine.cached_at("s1"), None);

        fake.push(200, &raw::testing::synced().to_string());
        let first = engine.sync("s1", false).unwrap();
        assert!(!first.nudged);
        // The cache says when it was read: a moment ago.
        let read = engine.cached_at("s1").expect("the cache has a time");
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        assert!((now - read).abs() < 60, "{read} against {now}");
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
    fn a_holding_without_a_price_today_is_valued_at_the_last_one_seen() {
        let cache = temp_cache("fallback");
        let fake = Arc::new(FakeTransport::default());
        let engine = Engine::with_google(client(&fake)).with_cache_dir(&cache);
        // In the recording Google refuses gold. Pretend it had a price last time.
        let mut earlier = raw::testing::synced();
        let holdings = &mut earlier["sheets"][0]["data"][0]["rowData"];
        let gold = holdings
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|row| row["values"][2]["effectiveValue"]["stringValue"] == "COMEX:GCW00")
            .unwrap();
        gold["values"][8]["effectiveValue"] = json!({"numberValue": 3600.0});
        earlier["sheets"][3]["data"][0]["rowData"][6]["values"][1]["effectiveValue"] =
            json!({"numberValue": 46354.5});
        fake.push(200, &earlier.to_string());
        let first = engine.sync("s1", false).unwrap();
        assert_eq!(first.view.unvalued, 0);

        // Today it is refused again: the remembered price is used and dated.
        fake.push(200, &raw::testing::synced().to_string());
        let second = engine.sync("s1", false).unwrap();
        let gold = second
            .view
            .holdings
            .iter()
            .find(|h| h.key == "COMEX:GCW00")
            .unwrap();
        assert_eq!(gold.value, Some(3.0 * 3600.0));
        assert_eq!(gold.price_date.as_deref(), Some("2026-11-28"));
        assert!(gold
            .problem
            .as_deref()
            .unwrap()
            .contains("Historical GOOGLEFINANCE"));
        assert_eq!(second.view.unvalued, 0);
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

    /// No request changed the spreadsheet.
    fn nothing_written(fake: &FakeTransport) -> bool {
        fake.sent()
            .iter()
            .all(|sent| !sent.url.contains(":batchUpdate"))
    }

    #[test]
    fn a_spreadsheet_shared_to_view_is_read_and_never_written_to() {
        let cache = temp_cache("viewonly");
        let fake = Arc::new(FakeTransport::default());
        let engine = Engine::with_google(client(&fake)).with_cache_dir(&cache);
        fake.push(200, r#"{"capabilities":{"canEdit":false}}"#);
        assert!(engine.check_access("s1").unwrap());

        // Rows typed by hand, which an editor's sync gives ids and formulas
        // (five requests, three of them writes): here it is one read.
        fake.push(200, &raw::testing::seeded_by_hand().to_string());
        let synced = engine.sync("s1", false).unwrap();
        assert!(synced.view_only);
        assert!(synced.repairs.is_empty() && !synced.nudged);
        assert!(!synced.view.holdings.is_empty());
        assert_eq!(fake.sent().len(), 2);

        // The same reading twice, and asked to refresh: an editor would write a cell to wake the quotes.
        fake.push(200, &raw::testing::seeded_by_hand().to_string());
        assert!(!engine.sync("s1", true).unwrap().nudged);
        assert_eq!(fake.sent().len(), 3);

        // An edit is refused before anything is sent.
        assert_eq!(engine.delete_holding("s1", "h1"), Err(Error::ViewOnly));
        assert_eq!(fake.sent().len(), 3);
        assert!(nothing_written(&fake));

        // Made an editor: the next look says so, and it is written to again.
        fake.push(200, r#"{"capabilities":{"canEdit":true}}"#);
        assert!(!engine.check_access("s1").unwrap());
        assert!(!engine.is_view_only("s1"));
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn a_write_google_refuses_makes_the_spreadsheet_view_only_not_lost() {
        let fake = Arc::new(FakeTransport::default());
        let engine = Engine::with_google(client(&fake));
        let typed = raw::testing::seeded_by_hand().to_string();
        // Not asked first: the read goes through, the write of the ids is refused, and it is read again as it is.
        fake.push(200, &typed);
        fake.push(403, r#"{"error":{"code":403,"message":"The caller does not have permission","status":"PERMISSION_DENIED"}}"#);
        fake.push(200, &typed);
        let synced = engine.sync("s1", false).unwrap();
        assert!(synced.view_only && engine.is_view_only("s1"));
        assert_eq!(fake.sent().len(), 3);
    }

    #[test]
    fn deleting_a_spreadsheet_puts_it_in_the_trash_and_only_its_owner_can() {
        let fake = Arc::new(FakeTransport::default());
        let engine = Engine::with_google(client(&fake));
        fake.push(200, r#"{"id":"s1"}"#);
        engine.delete_spreadsheet("s1").unwrap();
        let sent = fake.sent();
        assert_eq!(sent[0].method, Method::Patch);
        assert!(sent[0].url.contains("/files/s1?"));
        assert_eq!(sent[0].body.as_deref(), Some(r#"{"trashed":true}"#));
        // Somebody it was shared with is told so, and it is not taken for lost.
        fake.push(403, r#"{"error":{"code":403,"message":"The user does not have sufficient permissions for this file."}}"#);
        assert!(matches!(
            engine.delete_spreadsheet("s1"),
            Err(Error::InvalidInput(ref m)) if m.contains("owner")
        ));
        // The sample is nobody's to delete, and nothing is asked of Google.
        assert_eq!(
            engine.delete_spreadsheet(sample::SAMPLE_ID),
            Err(Error::ViewOnly)
        );
        assert_eq!(fake.sent().len(), 2);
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
            notes: String::new(),
            secured_by: None,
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
            dividend: None,
            pay_months: Vec::new(),
            tax_kind: Default::default(),
            not_investable: false,
            commitment: None,
            contract_price: None,
            counts_as: Vec::new(),
            bond: None,
        };
        let lot = NewLot {
            planned: false,
            fee: false,
            pieces: None,
            note: None,
            quantity: 2.0,
            purchase_date: None,
            cost_basis: Some(900.0),
            account: None,
            owner: None,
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

    /// The synced recording with the purchase dates taken off its lots, so
    /// there is no past to reconstruct and history tests exercise one thing
    /// at a time.
    fn settled_sheet() -> String {
        let mut sheet = raw::testing::synced();
        let tagged = |holder: &serde_json::Value, key: &str, value: &str| {
            holder["developerMetadata"].as_array().is_some_and(|tags| {
                tags.iter()
                    .any(|t| t["metadataKey"] == key && t["metadataValue"] == value)
            })
        };
        let lots = sheet["sheets"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|s| tagged(s, "cc.tab", "lots"))
            .unwrap();
        let data = &mut lots["data"][0];
        let column = data["columnMetadata"]
            .as_array()
            .unwrap()
            .iter()
            .position(|c| tagged(c, "cc.col", "purchase_date"))
            .unwrap();
        for row in data["rowData"].as_array_mut().unwrap().iter_mut().skip(1) {
            if let Some(cell) = row["values"].get_mut(column) {
                *cell = json!({});
            }
        }
        sheet.to_string()
    }

    /// A layout read listing the given tabs, each with its spec columns in order.
    fn layout_response(tabs: &[(&str, i64)]) -> String {
        let sheets: Vec<_> = tabs
            .iter()
            .map(|(key, sheet_id)| {
                let spec = layout::tab_spec(key).unwrap();
                let columns: Vec<_> = spec
                    .columns
                    .iter()
                    .map(|c| json!({"developerMetadata": [{"metadataKey": "cc.col", "metadataValue": c.key}]}))
                    .collect();
                json!({
                    "properties": {"sheetId": sheet_id, "title": spec.title, "gridProperties": {"rowCount": 1000, "columnCount": columns.len()}},
                    "developerMetadata": [{"metadataKey": "cc.tab", "metadataValue": key}],
                    "data": [{"columnMetadata": columns}],
                })
            })
            .collect();
        json!({"properties": {"title": "T"}, "sheets": sheets}).to_string()
    }

    fn values_response(snapshot_rows: Vec<serde_json::Value>) -> String {
        let mut rows = vec![json!(["Date", "Holding ID"])];
        rows.extend(snapshot_rows);
        json!({"valueRanges": [
            {"valueRange": {"values": rows}, "dataFilters": [{"gridRange": {"sheetId": 5}}]},
            {"valueRange": {"values": [["Date", "Currency", "To USD"]]}, "dataFilters": [{"gridRange": {"sheetId": 6}}]},
        ]})
        .to_string()
    }

    const HISTORY_TABS: &[(&str, i64)] = &[("snapshots", 5), ("fx_history", 6)];

    #[test]
    fn the_first_history_update_logs_today_in_one_write() {
        let fake = Arc::new(FakeTransport::default());
        fake.push(200, &settled_sheet());
        fake.push(200, &layout_response(HISTORY_TABS));
        fake.push(200, &values_response(vec![]));
        fake.push(200, "{}");
        let update = Engine::with_google(client(&fake))
            .update_history("s1")
            .unwrap();
        assert_eq!(update.rows_logged, 7);
        assert_eq!((update.dates_filled, update.dates_estimated), (0, 0));
        // The sheet's own clock says what day it is.
        assert_eq!(update.history.dates, vec!["2026-11-29"]);
        assert!(update.history.net_worth[0] > 380_000.0);

        let sent = fake.sent();
        assert_eq!(sent.len(), 4);
        let write: serde_json::Value =
            serde_json::from_str(sent[3].body.as_deref().unwrap()).unwrap();
        let appends = write["requests"].as_array().unwrap();
        assert_eq!(
            appends.len(),
            2,
            "snapshot rows and exchange rates go in one request"
        );
        assert_eq!(appends[0]["appendCells"]["sheetId"], 5);
        assert_eq!(
            appends[0]["appendCells"]["rows"].as_array().unwrap().len(),
            7
        );
        let first = &appends[0]["appendCells"]["rows"][0]["values"];
        assert_eq!(
            first[0]["userEnteredFormat"]["numberFormat"]["type"],
            "DATE"
        );
        assert_eq!(first[12]["userEnteredValue"]["stringValue"], "app");
    }

    /// The values of the history tabs once today is logged: exactly what the
    /// first update would have written.
    fn todays_log() -> serde_json::Value {
        let book = {
            let fake = Arc::new(FakeTransport::default());
            fake.push(200, &settled_sheet());
            Engine::with_google(client(&fake)).load("s1").unwrap().book
        };
        let today = book.sheet_now.unwrap().floor() as i64;
        let logged: Vec<serde_json::Value> = history::today_rows(&book, today)
            .iter()
            .map(|r| {
                json!([
                    r.date,
                    r.holding_id,
                    r.key,
                    r.asset_type,
                    r.subtype,
                    r.theme,
                    r.quantity,
                    r.price,
                    r.currency,
                    r.fx_to_usd,
                    r.cost_basis,
                    r.income_rate,
                    "app"
                ])
            })
            .collect();
        let rates: Vec<serde_json::Value> = book
            .rates
            .iter()
            .filter(|r| r.currency != "USD")
            .map(|r| json!([today, r.currency, r.to_usd]))
            .collect();
        let mut values: serde_json::Value = serde_json::from_str(&values_response(logged)).unwrap();
        values["valueRanges"][1]["valueRange"]["values"]
            .as_array_mut()
            .unwrap()
            .extend(rates);
        values
    }

    #[test]
    fn a_later_update_reads_only_the_rows_after_those_it_kept() {
        let cache = temp_cache("kept-log");
        let engine =
            |fake: &Arc<FakeTransport>| Engine::with_google(client(fake)).with_cache_dir(&cache);
        let whole = todays_log();
        let rows = |tab: usize| {
            whole["valueRanges"][tab]["valueRange"]["values"]
                .as_array()
                .unwrap()
                .clone()
        };
        let (snapshots, fx) = (rows(0), rows(1));
        let from = |sent: &transport::Request| -> serde_json::Value {
            let body: serde_json::Value =
                serde_json::from_str(sent.body.as_deref().unwrap()).unwrap();
            body["dataFilters"][0]["gridRange"]["startRowIndex"].clone()
        };
        let tail = |first: serde_json::Value| {
            json!({"valueRanges": [
                {"valueRange": {"values": [first]}, "dataFilters": [{"gridRange": {"sheetId": 5}}]},
                {"valueRange": {"values": [fx.last().unwrap()]}, "dataFilters": [{"gridRange": {"sheetId": 6}}]},
            ]})
            .to_string()
        };

        // Nothing kept yet: the whole log is read.
        let fake = Arc::new(FakeTransport::default());
        fake.push(200, &settled_sheet());
        fake.push(200, &layout_response(HISTORY_TABS));
        fake.push(200, &whole.to_string());
        let first = engine(&fake).update_history("s1").unwrap();
        assert_eq!(from(&fake.sent()[2]), json!(0));

        // Then only from the last row kept, which comes back unchanged.
        let fake = Arc::new(FakeTransport::default());
        fake.push(200, &settled_sheet());
        fake.push(200, &layout_response(HISTORY_TABS));
        fake.push(200, &tail(snapshots.last().unwrap().clone()));
        let second = engine(&fake).update_history("s1").unwrap();
        assert_eq!(from(&fake.sent()[2]), json!(snapshots.len() - 1));
        assert_eq!(fake.sent().len(), 3);
        assert_eq!(second.rows_logged, 0);
        assert_eq!(second.history.dates, first.history.dates);
        assert_eq!(second.history.net_worth, first.history.net_worth);

        // The last row is not what it was: the whole log is read again.
        let fake = Arc::new(FakeTransport::default());
        fake.push(200, &settled_sheet());
        fake.push(200, &layout_response(HISTORY_TABS));
        fake.push(200, &tail(json!([1, "someone sorted the tab"])));
        fake.push(200, &whole.to_string());
        let third = engine(&fake).update_history("s1").unwrap();
        let sent = fake.sent();
        assert_eq!(sent.len(), 4);
        assert_eq!(from(&sent[3]), json!(0));
        assert_eq!(third.history.net_worth, first.history.net_worth);
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn a_long_log_is_read_a_part_at_a_time_and_goes_on_from_where_it_stopped() {
        let cache = temp_cache("log-parts");
        let engine =
            |fake: &Arc<FakeTransport>| Engine::with_google(client(fake)).with_cache_dir(&cache);
        let row = |n: usize| json!([n, format!("h{n}")]);
        let answer = |snapshots: Vec<serde_json::Value>, fx: Option<Vec<serde_json::Value>>| {
            let mut ranges = vec![
                json!({"valueRange": {"values": snapshots}, "dataFilters": [{"gridRange": {"sheetId": 5}}]}),
            ];
            if let Some(fx) = fx {
                ranges.push(json!({"valueRange": {"values": fx}, "dataFilters": [{"gridRange": {"sheetId": 6}}]}));
            }
            json!({"valueRanges": ranges}).to_string()
        };
        let filters = |sent: &transport::Request| -> serde_json::Value {
            let body: serde_json::Value =
                serde_json::from_str(sent.body.as_deref().unwrap()).unwrap();
            body["dataFilters"].clone()
        };
        let first: Vec<_> = (0..LOG_ROWS_AT_A_TIME).map(row).collect();
        let last = LOG_ROWS_AT_A_TIME - 1;

        // The first part arrives, the second request fails.
        let fake = Arc::new(FakeTransport::default());
        fake.push(
            200,
            &answer(first, Some(vec![json!(["Date", "Currency", "To USD"])])),
        );
        fake.push(404, "{}");
        assert!(engine(&fake).read_log("s1", 5, 6).is_err());
        let sent = fake.sent();
        assert_eq!(filters(&sent[0]).as_array().unwrap().len(), 2);
        // Only the tab that has more is asked again, from the last row kept.
        let again = filters(&sent[1]);
        assert_eq!(again.as_array().unwrap().len(), 1);
        assert_eq!(again[0]["gridRange"]["sheetId"], 5);
        assert_eq!(again[0]["gridRange"]["startRowIndex"], last);

        // The next read goes on from there, and does not start over.
        let fake = Arc::new(FakeTransport::default());
        fake.push(
            200,
            &answer(
                (last..last + 6).map(row).collect(),
                Some(vec![json!(["Date", "Currency", "To USD"])]),
            ),
        );
        let (snapshots, fx) = engine(&fake).read_log("s1", 5, 6).unwrap();
        assert_eq!(fake.sent().len(), 1);
        assert_eq!(
            filters(&fake.sent()[0])[0]["gridRange"]["startRowIndex"],
            last
        );
        let snapshots = snapshots.as_array().unwrap();
        assert_eq!(snapshots.len(), LOG_ROWS_AT_A_TIME + 5);
        assert_eq!(snapshots[last], row(last));
        assert_eq!(snapshots[last + 5], row(last + 5));
        assert_eq!(fx.as_array().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn a_second_update_the_same_day_writes_nothing() {
        let values = todays_log();

        let fake = Arc::new(FakeTransport::default());
        fake.push(200, &settled_sheet());
        fake.push(200, &layout_response(HISTORY_TABS));
        fake.push(200, &values.to_string());
        let update = Engine::with_google(client(&fake))
            .update_history("s1")
            .unwrap();
        assert_eq!(update.rows_logged, 0);
        assert_eq!(fake.sent().len(), 3);
        assert_eq!(update.history.dates.len(), 1);
    }

    #[test]
    fn a_gap_is_filled_through_a_scratch_tab_that_is_removed() {
        // One app snapshot on Mon 23 Nov; today is Sun 29 Nov. Tue to Fri are missing.
        let monday = dates::parse_iso("2026-11-23").unwrap();
        let old = json!([
            monday,
            "h_2t8tp",
            "AAPL",
            "Stocks",
            "US stocks",
            "AI",
            10,
            349.0,
            "USD",
            1,
            1500,
            "",
            "app"
        ]);
        let friday = monday as f64 + 4.67;
        fn cell(v: serde_json::Value) -> serde_json::Value {
            json!({"effectiveValue": v})
        }
        // The scratch tab after the only batch: Apple's table in columns A and B,
        // and a refusal for the view currency... which is USD here, so only Apple is asked.
        let scratch = move |title: &str| {
            json!({"updatedSpreadsheet": {"sheets": [{
                "properties": {"sheetId": 9, "title": title, "index": 9},
                "data": [{"rowData": [
                    {"values": [cell(json!({"stringValue": "Date"})), cell(json!({"stringValue": "Close"}))]},
                    {"values": [cell(json!({"numberValue": monday as f64 + 1.67})), cell(json!({"numberValue": 354.07}))]},
                    {"values": [cell(json!({"numberValue": friday})), cell(json!({"numberValue": 358.54}))]},
                ]}],
            }]}})
        };
        let fake = Arc::new(FakeTransport::default());
        fake.push(200, &settled_sheet());
        fake.push(200, &layout_response(HISTORY_TABS));
        fake.push(200, &values_response(vec![old]));
        fake.push(200, "{}"); // today's snapshot
                              // The scratch tab's title is random, so the fake answers with whatever
                              // title the request used: read it back from the request body below.
        fake.push(200, "PLACEHOLDER");
        fake.push(200, "{}"); // delete scratch
        fake.push(200, "{}"); // append filled rows
        let engine = Engine::with_google(client(&fake));
        // Swap the placeholder for a response carrying the right title once the
        // request is known: run with a transport hook instead of guessing.
        *fake.rewrite.lock().unwrap() = Some(Box::new(move |request, body| {
            if body != "PLACEHOLDER" {
                return body.to_string();
            }
            let sent: serde_json::Value =
                serde_json::from_str(request.body.as_deref().unwrap()).unwrap();
            let title = sent["requests"][0]["addSheet"]["properties"]["title"]
                .as_str()
                .unwrap()
                .to_string();
            scratch(&title).to_string()
        }));
        let update = engine.update_history("s1").unwrap();
        assert_eq!(update.backfill_error, None);
        assert_eq!(update.dates_filled, 4);
        assert!(update.series_missing.is_empty());
        assert_eq!(
            update.history.dates,
            vec![
                "2026-11-23",
                "2026-11-24",
                "2026-11-25",
                "2026-11-26",
                "2026-11-27",
                "2026-11-29"
            ]
        );
        // Ten shares at the closes that came back; Thursday carries Tuesday's close.
        assert_eq!(
            &update.history.net_worth[1..5],
            &[3540.7, 3540.7, 3540.7, 3585.4]
        );

        let sent = fake.sent();
        assert_eq!(sent.len(), 7);
        let ask = sent[4].body.as_deref().unwrap();
        assert!(
            ask.contains(
                "GOOGLEFINANCE(\\\"AAPL\\\",\\\"price\\\",DATE(2026,11,17),DATE(2026,11,28)"
            ),
            "{ask}"
        );
        assert!(sent[5].body.as_deref().unwrap().contains("deleteSheet"));
        let filled: serde_json::Value =
            serde_json::from_str(sent[6].body.as_deref().unwrap()).unwrap();
        assert_eq!(
            filled["requests"][0]["appendCells"]["rows"]
                .as_array()
                .unwrap()
                .len(),
            4
        );
    }

    #[test]
    fn a_failed_fill_still_returns_the_history_and_removes_the_scratch_tab() {
        let monday = dates::parse_iso("2026-11-23").unwrap();
        let old = json!([
            monday,
            "h_2t8tp",
            "AAPL",
            "Stocks",
            "US stocks",
            "AI",
            10,
            349.0,
            "USD",
            1,
            1500,
            "",
            "app"
        ]);
        let fake = Arc::new(FakeTransport::default());
        fake.push(200, &settled_sheet());
        fake.push(200, &layout_response(HISTORY_TABS));
        fake.push(200, &values_response(vec![old]));
        fake.push(200, "{}");
        fake.push(
            400,
            r#"{"error":{"code":400,"message":"scratch write failed"}}"#,
        );
        let update = Engine::with_google(client(&fake))
            .update_history("s1")
            .unwrap();
        assert!(update
            .backfill_error
            .as_deref()
            .unwrap()
            .contains("scratch write failed"));
        assert_eq!(update.dates_filled, 0);
        assert_eq!(update.history.dates, vec!["2026-11-23", "2026-11-29"]);
        // The tab was never created, so there is nothing to delete.
        assert_eq!(fake.sent().len(), 5);
    }

    #[test]
    fn history_tabs_from_an_earlier_version_get_their_new_columns() {
        // A Snapshots tab without the account, owner and tax treatment columns.
        let mut old: serde_json::Value =
            serde_json::from_str(&layout_response(HISTORY_TABS)).unwrap();
        let snapshots = &mut old["sheets"][0];
        snapshots["data"][0]["columnMetadata"]
            .as_array_mut()
            .unwrap()
            .truncate(13);
        snapshots["properties"]["gridProperties"]["columnCount"] = json!(13);
        let fake = Arc::new(FakeTransport::default());
        fake.push(200, &settled_sheet());
        fake.push(200, &old.to_string());
        fake.push(200, "{}");
        fake.push(200, &layout_response(HISTORY_TABS));
        fake.push(200, &values_response(vec![]));
        fake.push(200, "{}");
        let update = Engine::with_google(client(&fake))
            .update_history("s1")
            .unwrap();
        assert_eq!(update.rows_logged, 7);
        let added: serde_json::Value =
            serde_json::from_str(fake.sent()[2].body.as_deref().unwrap()).unwrap();
        let requests = added["requests"].as_array().unwrap();
        assert_eq!(requests[0]["appendDimension"]["length"], 3);
        assert_eq!(requests[1]["updateCells"]["start"]["columnIndex"], 13);
        assert_eq!(
            requests[2]["createDeveloperMetadata"]["developerMetadata"]["metadataValue"],
            "account"
        );
    }

    #[test]
    fn missing_history_tabs_are_rebuilt() {
        let fake = Arc::new(FakeTransport::default());
        fake.push(200, &settled_sheet());
        fake.push(200, &layout_response(&[("fx_history", 6)]));
        fake.push(200, "{}");
        fake.push(
            200,
            &layout_response(&[("fx_history", 6), ("snapshots", 7)]),
        );
        let mut values: serde_json::Value = serde_json::from_str(&values_response(vec![])).unwrap();
        values["valueRanges"][0]["dataFilters"][0]["gridRange"]["sheetId"] = json!(7);
        fake.push(200, &values.to_string());
        fake.push(200, "{}");
        let update = Engine::with_google(client(&fake))
            .update_history("s1")
            .unwrap();
        assert!(update.tabs_recreated);
        assert_eq!(update.rows_logged, 7);
        let rebuild = fake.sent()[2].body.clone().unwrap();
        assert!(rebuild.contains("addSheet") && rebuild.contains("Snapshots"));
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
    fn a_picked_spreadsheet_must_be_one_of_the_apps_own() {
        let fake = Arc::new(FakeTransport::default());
        // Somebody's budget: no mark of the app on the spreadsheet or on any tab.
        fake.push(
            200,
            r#"{"properties":{"title":"Budget"},"sheets":[{"properties":{"sheetId":1,"title":"Sheet1"}}]}"#,
        );
        fake.push(
            200,
            r#"{"properties":{"title":"Ours"},"sheets":[{"properties":{"sheetId":2,"title":"Lots"},"developerMetadata":[{"metadataKey":"cc.tab","metadataValue":"lots"}]}]}"#,
        );
        let engine = Engine::with_google(client(&fake));
        assert!(matches!(
            engine.picked_spreadsheet("b1"),
            Err(Error::InvalidInput(_))
        ));
        let ours = engine.picked_spreadsheet("s1").unwrap();
        assert_eq!((ours.id.as_str(), ours.name.as_str()), ("s1", "Ours"));
        assert!(ours.url.ends_with("/d/s1/edit"));
        // Looked at, and nothing written.
        assert!(fake.sent().iter().all(|sent| sent.method == Method::Get));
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
