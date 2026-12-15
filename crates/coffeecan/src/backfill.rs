//! Filling the days the app was not opened.
//!
//! The log gets a row per holding for every weekday between app snapshots,
//! priced from Google's historical data. The quantities for a day are the
//! ones in the latest app snapshot before it, plus any lot whose purchase
//! date falls in between.
//!
//! Google serves historical prices through the API only some of the time. It
//! refuses more when a sheet asks for many series at once, and sometimes for
//! no visible reason. So this is best effort by design: series are requested
//! a few at a time, a refused one is retried once, and whatever is still
//! missing falls back to the last price the log has. A day filled that way is
//! flat for that holding, not wrong by much, and never blocks the others.
//!
//! This module plans and parses. The engine does the requests.

use crate::dates;
use crate::history::{FxRow, Log, SnapshotRow, Source};
use crate::model::{Book, Holding, PriceSource};
use crate::raw::{Computed, Tab};
use crate::valuation::quote_unit;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Series requested per write. Refusals were seen with dozens in one tab and
/// not with a handful.
pub const BATCH: usize = 6;

/// Most weekdays filled in one run: about a year. Older gaps wait for the
/// next run, most recent first.
pub const MAX_DATES: usize = 260;

/// One historical series to ask Google for.
#[derive(Debug, Clone, PartialEq)]
pub struct Query {
    /// What GOOGLEFINANCE is asked for: a holding's symbol, or a currency
    /// pair such as `CURRENCY:EURUSD`.
    pub symbol: String,
    /// Factor from the quoted unit to the major currency (0.01 for pence).
    pub scale: f64,
    /// First day requested.
    pub start: i64,
    /// Day after the last day wanted. Google's end date is exclusive for
    /// some series.
    pub end: i64,
    /// One point a week instead of one a day, for the distant past.
    pub weekly: bool,
}

impl Query {
    /// Rows the spilled table can take, header included, with some slack.
    pub fn rows(&self) -> usize {
        let days = (self.end - self.start).max(0) as usize;
        (if self.weekly { days / 7 } else { days }) + 3
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// Weekdays to fill, oldest first.
    pub dates: Vec<i64>,
    pub queries: Vec<Query>,
}

/// What came back for one query.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// Close per day, already scaled to the major currency.
    Prices(BTreeMap<i64, f64>),
    /// "Historical GOOGLEFINANCE data is not available outside of the Google
    /// Sheets UI." Worth one retry.
    Refused,
    /// Google has no such series.
    NoData,
}

pub(crate) fn fx_symbol(currency: &str) -> String {
    format!("CURRENCY:{currency}USD")
}

pub(crate) fn ticker<'a>(book: &'a Book, holding_id: &str) -> Option<&'a Holding> {
    book.holdings.iter().find(|h| {
        h.id == holding_id && h.price_source == Some(PriceSource::Ticker) && !h.key.is_empty()
    })
}

/// Weekdays after the first app snapshot and before today that have no rows.
fn missing_dates(log: &Log, today: i64) -> Vec<i64> {
    let Some(first) = log
        .rows
        .iter()
        .filter(|r| r.source == Source::App)
        .map(|r| r.date)
        .min()
    else {
        return Vec::new();
    };
    let logged: BTreeSet<i64> = log.rows.iter().map(|r| r.date).collect();
    let mut missing: Vec<i64> = (first + 1..today)
        .filter(|day| dates::is_weekday(*day) && !logged.contains(day))
        .collect();
    let excess = missing.len().saturating_sub(MAX_DATES);
    missing.drain(..excess);
    missing
}

/// The latest date before `day` that has app rows.
fn base_date(log: &Log, day: i64) -> Option<i64> {
    log.rows
        .iter()
        .filter(|r| r.source == Source::App && r.date < day)
        .map(|r| r.date)
        .max()
}

/// The rows a day starts from: its base snapshot, plus lots bought since.
fn rows_for(log: &Log, book: &Book, day: i64) -> Vec<SnapshotRow> {
    let Some(base) = base_date(log, day) else {
        return Vec::new();
    };
    let mut rows: Vec<SnapshotRow> = log
        .rows
        .iter()
        .filter(|r| r.date == base && r.quantity != 0.0)
        .cloned()
        .collect();
    for holding in &book.holdings {
        let sign = if holding.debt { -1.0 } else { 1.0 };
        let bought = holding.lots.iter().filter(|lot| {
            lot.purchase_date
                .as_deref()
                .and_then(dates::parse_iso)
                .is_some_and(|p| base < p && p <= day)
        });
        // Each new lot is added to its holding's row for its account and
        // owner, or starts one.
        for lot in bought {
            let quantity = sign * lot.quantity.unwrap_or(0.0);
            let cost = lot.cost_basis.unwrap_or(0.0);
            let slot = (
                holding.id.as_str(),
                lot.account.as_str(),
                lot.owner.as_str(),
            );
            match rows.iter_mut().find(|r| r.slot() == slot) {
                Some(row) => {
                    row.quantity += quantity;
                    row.cost_basis = Some(row.cost_basis.unwrap_or(0.0) + cost);
                }
                None => {
                    let (currency, _) = holding
                        .quote_currency
                        .as_deref()
                        .map(quote_unit)
                        .unwrap_or((holding.currency.as_str(), 1.0));
                    rows.push(SnapshotRow {
                        date: day,
                        holding_id: holding.id.clone(),
                        key: holding.key.clone(),
                        asset_type: holding.asset_type.clone(),
                        subtype: holding.subtype.clone(),
                        theme: holding.theme.clone(),
                        quantity,
                        price: None,
                        currency: currency.to_string(),
                        fx_to_usd: (currency == "USD").then_some(1.0),
                        cost_basis: Some(cost),
                        income_rate: None,
                        source: Source::Backfill,
                        account: lot.account.clone(),
                        owner: lot.owner.clone(),
                        tax_treatment: lot.tax_treatment.clone(),
                    });
                }
            }
        }
    }
    rows
}

/// Decides what to fill and which series that needs. `None` when the log
/// has no gaps.
pub fn plan(log: &Log, book: &Book, today: i64) -> Option<Plan> {
    let days = missing_dates(log, today);
    let (first, last) = (*days.first()?, *days.last()?);

    let mut symbols: BTreeMap<String, f64> = BTreeMap::new();
    let mut currencies: BTreeSet<String> = BTreeSet::from([book.view_currency.clone()]);
    for day in &days {
        for row in rows_for(log, book, *day) {
            if let Some(holding) = ticker(book, &row.holding_id) {
                let scale = holding
                    .quote_currency
                    .as_deref()
                    .map_or(1.0, |q| quote_unit(q).1);
                symbols.insert(holding.key.clone(), scale);
            }
            currencies.insert(row.currency);
        }
    }
    currencies.remove("USD");
    currencies.remove("");
    // Start a week early so there is a price to carry across a holiday.
    let query = |symbol: String, scale: f64| Query {
        symbol,
        scale,
        start: first - 7,
        end: last + 1,
        weekly: false,
    };
    let mut queries: Vec<Query> = symbols
        .into_iter()
        .map(|(symbol, scale)| query(symbol, scale))
        .collect();
    queries.extend(currencies.iter().map(|c| query(fx_symbol(c), 1.0)));
    Some(Plan {
        dates: days,
        queries,
    })
}

/// The formula for one series. It spills a two-column table: date, price.
pub fn formula(query: &Query) -> String {
    let date = |serial: i64| {
        let (year, month, day) = dates::ymd(serial);
        format!("DATE({year},{month},{day})")
    };
    // "price" is accepted for every kind of symbol in the historical form;
    // "close" is not (currency pairs and crypto reject it).
    format!(
        "=GOOGLEFINANCE(\"{}\",\"price\",{},{},\"{}\")",
        query.symbol.replace('"', "\"\""),
        date(query.start),
        date(query.end),
        if query.weekly { "WEEKLY" } else { "DAILY" }
    )
}

/// Reads the scratch tab after a batch: query `k` wrote its formula in row 0
/// of column `2k`, and its table spilled below.
pub fn parse_scratch(scratch: &Tab, queries: &[Query]) -> Vec<Outcome> {
    queries
        .iter()
        .enumerate()
        .map(|(index, query)| {
            let column = index * 2;
            let head = scratch.row(0).map(|r| &r.cell(column).computed);
            if let Some(Computed::Error(message)) = head {
                return if message.contains("Historical GOOGLEFINANCE data is not available") {
                    Outcome::Refused
                } else {
                    Outcome::NoData
                };
            }
            let prices: BTreeMap<i64, f64> = scratch
                .data_rows()
                .filter_map(|row| {
                    let day = row.cell(column).number().filter(|n| *n >= 1.0)?;
                    let price = row.cell(column + 1).number()?;
                    Some((day.floor() as i64, price * query.scale))
                })
                .collect();
            if prices.is_empty() {
                Outcome::NoData
            } else {
                Outcome::Prices(prices)
            }
        })
        .collect()
}

/// The latest value on or before a day.
pub(crate) fn on_or_before(series: &BTreeMap<i64, f64>, day: i64) -> Option<f64> {
    series.range(..=day).next_back().map(|(_, value)| *value)
}

/// Builds the rows to append for every date in the plan. `prices` holds the
/// series that came back, by query symbol. A holding or currency without a
/// series keeps the price or rate its base snapshot had.
pub fn rows(
    log: &Log,
    book: &Book,
    plan: &Plan,
    prices: &HashMap<String, BTreeMap<i64, f64>>,
) -> (Vec<SnapshotRow>, Vec<FxRow>) {
    let mut snapshot_rows = Vec::new();
    for day in &plan.dates {
        for mut row in rows_for(log, book, *day) {
            let series = ticker(book, &row.holding_id).and_then(|h| prices.get(&h.key));
            if let Some(price) = series.and_then(|s| on_or_before(s, *day)) {
                row.price = Some(price);
            }
            if row.currency != "USD" {
                if let Some(rate) = prices
                    .get(&fx_symbol(&row.currency))
                    .and_then(|s| on_or_before(s, *day))
                {
                    row.fx_to_usd = Some(rate);
                }
            }
            row.date = *day;
            row.source = Source::Backfill;
            snapshot_rows.push(row);
        }
    }

    (snapshot_rows, fx_rows(log, &plan.dates, prices))
}

/// Exchange-rate rows for the given dates, from the currency-pair series
/// that came back, leaving out what the log already has.
pub fn fx_rows(
    log: &Log,
    days: &[i64],
    prices: &HashMap<String, BTreeMap<i64, f64>>,
) -> Vec<FxRow> {
    let logged: BTreeSet<(i64, &str)> = log
        .fx
        .iter()
        .map(|r| (r.date, r.currency.as_str()))
        .collect();
    let mut out = Vec::new();
    for (symbol, series) in prices {
        let Some(currency) = symbol
            .strip_prefix("CURRENCY:")
            .and_then(|pair| pair.strip_suffix("USD"))
        else {
            continue;
        };
        for day in days {
            if let Some(rate) =
                on_or_before(series, *day).filter(|_| !logged.contains(&(*day, currency)))
            {
                out.push(FxRow {
                    date: *day,
                    currency: currency.to_string(),
                    to_usd: rate,
                });
            }
        }
    }
    out.sort_by(|a, b| (a.date, &a.currency).cmp(&(b.date, &b.currency)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Lot, Rate};
    use crate::raw;
    use serde_json::json;

    fn day(text: &str) -> i64 {
        dates::parse_iso(text).unwrap()
    }

    fn logged(
        date: &str,
        id: &str,
        key: &str,
        quantity: f64,
        price: f64,
        currency: &str,
        source: Source,
    ) -> SnapshotRow {
        SnapshotRow {
            account: String::new(),
            owner: String::new(),
            tax_treatment: String::new(),
            date: day(date),
            holding_id: id.into(),
            key: key.into(),
            asset_type: "Stocks".into(),
            subtype: String::new(),
            theme: String::new(),
            quantity,
            price: Some(price),
            currency: currency.into(),
            fx_to_usd: Some(if currency == "USD" { 1.0 } else { 1.25 }),
            cost_basis: Some(100.0),
            income_rate: None,
            source,
        }
    }

    fn holding(id: &str, key: &str, source: PriceSource, lots: Vec<Lot>) -> Holding {
        Holding {
            notes: String::new(),
            secured_by: String::new(),
            id: id.into(),
            row: 2,
            key: key.into(),
            name: key.into(),
            asset_type: "Stocks".into(),
            subtype: String::new(),
            theme: String::new(),
            debt: false,
            currency: "USD".into(),
            price_source: Some(source),
            price: Some(1.0),
            price_error: None,
            change: None,
            quote_currency: None,
            as_of: None,
            yield_pct: None,
            income_monthly: None,
            dividend: None,
            pay_months: Vec::new(),
            tax_kind: Default::default(),
            not_investable: false,
            counts_as: Vec::new(),
            reviewed: None,
            commitment: None,
            off_plan: None,
            scheduled: Vec::new(),
            bond: None,
            lots,
        }
    }

    fn lot(quantity: f64, date: Option<&str>) -> Lot {
        Lot {
            planned: false,
            fee: false,
            pieces: None,
            note: String::new(),
            account: String::new(),
            owner: String::new(),
            tax_treatment: String::new(),
            id: "l_1".into(),
            row: 2,
            quantity: Some(quantity),
            purchase_date: date.map(str::to_string),
            cost_basis: Some(50.0),
        }
    }

    /// App snapshots on Wed 18 Nov and Mon 23 Nov; today is Fri 27 Nov.
    fn scene() -> (Log, Book) {
        let log = Log {
            rows: vec![
                logged(
                    "2026-11-18",
                    "h_aapl",
                    "AAPL",
                    10.0,
                    340.0,
                    "USD",
                    Source::App,
                ),
                logged(
                    "2026-11-18",
                    "h_vod",
                    "LON:VOD",
                    300.0,
                    1.10,
                    "GBP",
                    Source::App,
                ),
                logged(
                    "2026-11-18",
                    "h_house",
                    "House",
                    1.0,
                    650_000.0,
                    "USD",
                    Source::App,
                ),
                logged(
                    "2026-11-18",
                    "h_sold",
                    "SOLD",
                    5.0,
                    20.0,
                    "USD",
                    Source::App,
                ),
                logged(
                    "2026-11-23",
                    "h_aapl",
                    "AAPL",
                    12.0,
                    349.0,
                    "USD",
                    Source::App,
                ),
                logged(
                    "2026-11-23",
                    "h_vod",
                    "LON:VOD",
                    300.0,
                    1.03,
                    "GBP",
                    Source::App,
                ),
                logged(
                    "2026-11-23",
                    "h_house",
                    "House",
                    1.0,
                    650_000.0,
                    "USD",
                    Source::App,
                ),
            ],
            fx: vec![FxRow {
                date: day("2026-11-23"),
                currency: "GBP".into(),
                to_usd: 1.31,
            }],
        };
        let mut vod = holding(
            "h_vod",
            "LON:VOD",
            PriceSource::Ticker,
            vec![lot(300.0, None)],
        );
        vod.quote_currency = Some("GBX".into());
        vod.currency = "GBP".into();
        let book = Book {
            import_setups: Vec::new(),
            sheet_now: None,
            view_currency: "EUR".into(),
            history_estimated: false,
            tax: Default::default(),
            plans: Vec::new(),
            distributions: Vec::new(),
            closed: Vec::new(),
            holdings: vec![
                // The second lot was bought on the 25th, after the last snapshot.
                holding(
                    "h_aapl",
                    "AAPL",
                    PriceSource::Ticker,
                    vec![lot(12.0, Some("2023-05-01")), lot(3.0, Some("2026-11-25"))],
                ),
                vod,
                holding(
                    "h_house",
                    "House",
                    PriceSource::Manual,
                    vec![lot(1.0, None)],
                ),
                // Bought on the 24th and never in a snapshot.
                holding(
                    "h_msft",
                    "MSFT",
                    PriceSource::Ticker,
                    vec![lot(2.0, Some("2026-11-24"))],
                ),
            ],
            accounts: vec![],
            orphan_lots: vec![],
            rates: vec![Rate {
                currency: "USD".into(),
                to_usd: Some(1.0),
            }],
        };
        (log, book)
    }

    #[test]
    fn plans_the_missing_weekdays_and_the_series_they_need() {
        let (log, book) = scene();
        let plan = plan(&log, &book, day("2026-11-27")).unwrap();
        let names: Vec<String> = plan.dates.iter().map(|d| dates::iso(*d)).collect();
        // The weekend of the 21st and 22nd is skipped; snapshot days are already logged.
        assert_eq!(
            names,
            vec![
                "2026-11-19",
                "2026-11-20",
                "2026-11-24",
                "2026-11-25",
                "2026-11-26"
            ]
        );
        assert!(plan
            .queries
            .iter()
            .all(|q| (q.start, q.end, q.weekly) == (day("2026-11-12"), day("2026-11-27"), false)));
        let symbols: Vec<(&str, f64)> = plan
            .queries
            .iter()
            .map(|q| (q.symbol.as_str(), q.scale))
            .collect();
        // SOLD is no longer in the book and House is manual: no series for them.
        assert_eq!(
            symbols,
            vec![
                ("AAPL", 1.0),
                ("LON:VOD", 0.01),
                ("MSFT", 1.0),
                ("CURRENCY:EURUSD", 1.0),
                ("CURRENCY:GBPUSD", 1.0)
            ]
        );
    }

    #[test]
    fn nothing_to_do_without_gaps_or_without_any_app_snapshot() {
        let (mut log, book) = scene();
        assert!(plan(&log, &book, day("2026-11-24")).is_some());
        log.rows.retain(|r| r.date == day("2026-11-23"));
        assert_eq!(plan(&log, &book, day("2026-11-24")), None);
        assert_eq!(plan(&Log::default(), &book, day("2026-11-27")), None);
        // Estimated rows alone do not start a backfill.
        for row in &mut log.rows {
            row.source = Source::Estimate;
        }
        assert_eq!(plan(&log, &book, day("2026-11-27")), None);
    }

    #[test]
    fn long_gaps_are_filled_most_recent_first() {
        let (mut log, book) = scene();
        log.rows.retain(|r| r.date == day("2026-11-18"));
        for row in &mut log.rows {
            row.date = day("2024-01-02");
        }
        let plan = plan(&log, &book, day("2026-11-27")).unwrap();
        assert_eq!(plan.dates.len(), MAX_DATES);
        assert_eq!(*plan.dates.last().unwrap(), day("2026-11-26"));
    }

    #[test]
    fn formula_requests_price_with_explicit_dates() {
        let mut query = Query {
            symbol: "LON:VOD".into(),
            scale: 0.01,
            start: day("2026-11-12"),
            end: day("2026-11-27"),
            weekly: false,
        };
        assert_eq!(
            formula(&query),
            "=GOOGLEFINANCE(\"LON:VOD\",\"price\",DATE(2026,11,12),DATE(2026,11,27),\"DAILY\")"
        );
        assert_eq!(query.rows(), 18);
        query.weekly = true;
        assert!(formula(&query).ends_with("\"WEEKLY\")"));
        assert_eq!(query.rows(), 5);
    }

    fn scratch(columns: Vec<Vec<serde_json::Value>>) -> Tab {
        let height = columns.iter().map(Vec::len).max().unwrap_or(0);
        let rows: Vec<_> = (0..height)
            .map(|r| json!({"values": columns.iter().map(|c| c.get(r).cloned().unwrap_or(json!({}))).collect::<Vec<_>>()}))
            .collect();
        raw::parse(&json!({"sheets": [{
            "properties": {"sheetId": 9, "title": "_cc_scratch_9", "gridProperties": {"rowCount": 30, "columnCount": 12}},
            "data": [{"rowData": rows}],
        }]}))
        .tabs
        .remove(0)
    }

    fn number(n: f64) -> serde_json::Value {
        json!({"effectiveValue": {"numberValue": n}})
    }

    fn text(s: &str) -> serde_json::Value {
        json!({"effectiveValue": {"stringValue": s}})
    }

    fn error(message: &str) -> serde_json::Value {
        json!({"effectiveValue": {"errorValue": {"message": message}}})
    }

    #[test]
    fn reads_spilled_tables_and_tells_refusals_from_missing_series() {
        let d = day("2026-11-19") as f64;
        let tab = scratch(vec![
            vec![text("Date"), number(d + 0.67), number(d + 1.67)],
            vec![text("Close"), number(350.0), number(352.5)],
            vec![error(
                "Historical GOOGLEFINANCE data is not available outside of the Google Sheets UI.",
            )],
            vec![],
            vec![error("the query for the symbol: 'NOPE' returned no data.")],
            vec![],
            vec![text("Date"), number(d + 0.69)],
            vec![text("Close"), number(104.0)],
        ]);
        let queries: Vec<Query> = [
            ("AAPL", 1.0),
            ("COMEX:GCW00", 1.0),
            ("NOPE", 1.0),
            ("LON:VOD", 0.01),
        ]
        .iter()
        .map(|(s, scale)| Query {
            symbol: s.to_string(),
            scale: *scale,
            start: 0,
            end: 0,
            weekly: false,
        })
        .collect();
        let outcomes = parse_scratch(&tab, &queries);
        assert_eq!(
            outcomes[0],
            Outcome::Prices(BTreeMap::from([(d as i64, 350.0), (d as i64 + 1, 352.5)]))
        );
        assert_eq!(outcomes[1], Outcome::Refused);
        assert_eq!(outcomes[2], Outcome::NoData);
        assert_eq!(
            outcomes[3],
            Outcome::Prices(BTreeMap::from([(d as i64, 1.04)]))
        );
    }

    #[test]
    fn rows_use_base_quantities_new_lots_and_the_last_close() {
        let (log, book) = scene();
        let plan = plan(&log, &book, day("2026-11-27")).unwrap();
        let prices = HashMap::from([
            (
                "AAPL".to_string(),
                BTreeMap::from([
                    (day("2026-11-17"), 338.0),
                    (day("2026-11-19"), 342.0),
                    (day("2026-11-25"), 355.0),
                ]),
            ),
            (
                "CURRENCY:GBPUSD".to_string(),
                BTreeMap::from([(day("2026-11-19"), 1.30), (day("2026-11-24"), 1.32)]),
            ),
            (
                "CURRENCY:EURUSD".to_string(),
                BTreeMap::from([(day("2026-11-19"), 1.09)]),
            ),
        ]);
        let (rows, fx) = rows(&log, &book, &plan, &prices);
        let find = |date: &str, id: &str| {
            rows.iter()
                .find(|r| r.date == day(date) && r.holding_id == id)
        };
        assert!(rows.iter().all(|r| r.source == Source::Backfill));

        // The 19th and 20th start from the snapshot of the 18th, sold holding included.
        let aapl = find("2026-11-19", "h_aapl").unwrap();
        assert_eq!((aapl.quantity, aapl.price), (10.0, Some(342.0)));
        assert_eq!(
            find("2026-11-20", "h_aapl").unwrap().price,
            Some(342.0),
            "no close on the 20th: the last one is carried"
        );
        assert_eq!(
            find("2026-11-19", "h_sold").unwrap().price,
            Some(20.0),
            "no series: the snapshot price stays"
        );
        // Vodafone's series was not returned: price and rate fall back, but the rate series did come.
        let vod = find("2026-11-19", "h_vod").unwrap();
        assert_eq!((vod.price, vod.fx_to_usd), (Some(1.10), Some(1.30)));

        // From the 24th the base is the snapshot of the 23rd: 12 shares, no SOLD.
        assert!(find("2026-11-24", "h_sold").is_none());
        assert_eq!(find("2026-11-24", "h_aapl").unwrap().quantity, 12.0);
        // Microsoft was bought on the 24th. It has no series, so no price yet.
        let msft = find("2026-11-24", "h_msft").unwrap();
        assert_eq!(
            (msft.quantity, msft.price, msft.cost_basis),
            (2.0, None, Some(50.0))
        );
        assert!(find("2026-11-20", "h_msft").is_none());
        // The Apple lot bought on the 25th counts from the 25th.
        let later = find("2026-11-25", "h_aapl").unwrap();
        assert_eq!(
            (later.quantity, later.price, later.cost_basis),
            (15.0, Some(355.0), Some(150.0))
        );
        assert_eq!(find("2026-11-26", "h_vod").unwrap().fx_to_usd, Some(1.32));

        // Rates are logged for each filled date from the series that came back.
        assert_eq!(fx.len(), 10);
        assert_eq!(
            fx[0],
            FxRow {
                date: day("2026-11-19"),
                currency: "EUR".into(),
                to_usd: 1.09
            }
        );
        assert!(fx
            .iter()
            .any(|r| r.date == day("2026-11-26") && r.currency == "GBP" && r.to_usd == 1.32));
    }
}
