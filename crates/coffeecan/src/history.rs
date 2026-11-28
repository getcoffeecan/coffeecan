//! The history log: what gets appended to the Snapshots tab, how the tab is
//! read back, and the series and recap computed from it.
//!
//! Every logged date is a complete picture: one row per holding held that
//! day. Rows are plain values. If a (date, holding) pair appears twice, the
//! later row wins, which is how a day is corrected without rewriting anything.
//! A debt is logged with a negative quantity, so summing quantity x price x
//! FX over a date gives net worth, in the app and in a pivot table alike.

use crate::dates;
use crate::layout::{Cell, TabLayout};
use crate::model::{Book, Holding};
use crate::valuation;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Taken when the app was opened, with the prices of that moment.
    App,
    /// Filled in later from historical closing prices.
    Backfill,
    /// Reconstructed from purchase dates for the time before first use.
    Estimate,
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Source::App => "app",
            Source::Backfill => "backfill",
            Source::Estimate => "estimate",
        }
    }

    fn parse(text: &str) -> Source {
        match text.trim().to_lowercase().as_str() {
            "backfill" => Source::Backfill,
            "estimate" => Source::Estimate,
            _ => Source::App,
        }
    }
}

/// One row of the Snapshots tab.
#[derive(Debug, Clone, PartialEq)]
pub struct SnapshotRow {
    /// Date serial.
    pub date: i64,
    pub holding_id: String,
    pub key: String,
    pub asset_type: String,
    pub subtype: String,
    pub theme: String,
    /// Negative for debts. Zero marks a holding removed later the same day.
    pub quantity: f64,
    /// Per unit, in `currency`. `None` when there was no price that day.
    pub price: Option<f64>,
    pub currency: String,
    pub fx_to_usd: Option<f64>,
    /// Total, in `currency`.
    pub cost_basis: Option<f64>,
    /// Income per year at that day's rate, in `currency`.
    pub income_rate: Option<f64>,
    pub source: Source,
}

/// One row of the FX history tab.
#[derive(Debug, Clone, PartialEq)]
pub struct FxRow {
    pub date: i64,
    pub currency: String,
    pub to_usd: f64,
}

/// The two history tabs, read and de-duplicated.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Log {
    /// Sorted by date; within a date, in the order last written.
    pub rows: Vec<SnapshotRow>,
    pub fx: Vec<FxRow>,
}

impl Log {
    /// Folds rows that were just appended to the sheet into the log, so the
    /// history can be built without reading the tabs again. Later rows win.
    pub fn merge(&mut self, rows: Vec<SnapshotRow>, fx: Vec<FxRow>) {
        for row in rows {
            self.rows
                .retain(|r| (r.date, r.holding_id.as_str()) != (row.date, row.holding_id.as_str()));
            self.rows.push(row);
        }
        self.rows.sort_by_key(|r| r.date);
        for rate in fx {
            self.fx
                .retain(|r| (r.date, r.currency.as_str()) != (rate.date, rate.currency.as_str()));
            self.fx.push(rate);
        }
        self.fx
            .sort_by(|a, b| (a.date, &a.currency).cmp(&(b.date, &b.currency)));
    }
}

fn text_at(row: &[Value], column: Option<usize>) -> String {
    match column.and_then(|c| row.get(c)) {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

fn number_at(row: &[Value], column: Option<usize>) -> Option<f64> {
    match column.and_then(|c| row.get(c)) {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) => s.trim().parse().ok(),
        _ => None,
    }
}

/// A date cell: a serial number, or `YYYY-MM-DD` text if someone retyped it.
fn date_at(row: &[Value], column: Option<usize>) -> Option<i64> {
    match column.and_then(|c| row.get(c)) {
        Some(Value::Number(n)) => n.as_f64().filter(|n| *n >= 1.0).map(|n| n.floor() as i64),
        Some(Value::String(s)) => dates::parse_iso(s.trim()),
        _ => None,
    }
}

fn rows_of(values: &Value) -> &[Value] {
    // The first row is the header.
    values
        .as_array()
        .map(|rows| rows.get(1..).unwrap_or_default())
        .unwrap_or_default()
}

/// Reads the values of the Snapshots and FX history tabs. Rows without a
/// date or a holding id are skipped.
pub fn parse_log(
    snapshots: &Value,
    snapshot_tab: &TabLayout,
    fx: &Value,
    fx_tab: &TabLayout,
) -> Log {
    let column = |key: &str| snapshot_tab.column(key);
    let (date, id, quantity) = (column("date"), column("holding_id"), column("quantity"));
    let mut latest: BTreeMap<(i64, String), (usize, SnapshotRow)> = BTreeMap::new();
    for (order, row) in rows_of(snapshots).iter().enumerate() {
        let Some(cells) = row.as_array() else {
            continue;
        };
        let (Some(day), holding_id) = (date_at(cells, date), text_at(cells, id)) else {
            continue;
        };
        if holding_id.is_empty() {
            continue;
        }
        let parsed = SnapshotRow {
            date: day,
            holding_id: holding_id.clone(),
            key: text_at(cells, column("key")),
            asset_type: text_at(cells, column("type")),
            subtype: text_at(cells, column("subtype")),
            theme: text_at(cells, column("theme")),
            quantity: number_at(cells, quantity).unwrap_or(0.0),
            price: number_at(cells, column("price")),
            currency: text_at(cells, column("currency")).to_uppercase(),
            fx_to_usd: number_at(cells, column("fx_to_usd")),
            cost_basis: number_at(cells, column("cost_basis")),
            income_rate: number_at(cells, column("income_rate")),
            source: Source::parse(&text_at(cells, column("source"))),
        };
        latest.insert((day, holding_id), (order, parsed));
    }
    let mut rows: Vec<(usize, SnapshotRow)> = latest.into_values().collect();
    rows.sort_by_key(|(order, row)| (row.date, *order));

    let fx_column = |key: &str| fx_tab.column(key);
    let mut rates: BTreeMap<(i64, String), f64> = BTreeMap::new();
    for row in rows_of(fx) {
        let Some(cells) = row.as_array() else {
            continue;
        };
        let currency = text_at(cells, fx_column("currency")).to_uppercase();
        if let (Some(day), Some(rate)) = (
            date_at(cells, fx_column("date")),
            number_at(cells, fx_column("to_usd")),
        ) {
            if !currency.is_empty() && rate > 0.0 {
                rates.insert((day, currency), rate);
            }
        }
    }
    Log {
        rows: rows.into_iter().map(|(_, row)| row).collect(),
        fx: rates
            .into_iter()
            .map(|((date, currency), to_usd)| FxRow {
                date,
                currency,
                to_usd,
            })
            .collect(),
    }
}

fn snapshot_row(book: &Book, holding: &Holding, date: i64) -> SnapshotRow {
    let quote = valuation::quote(book, holding);
    let sign = if holding.debt { -1.0 } else { 1.0 };
    let quantity = holding.quantity();
    // Cost and income are kept in the row's currency, which is the one the
    // price is in. It almost always equals the holding's own currency.
    let to_row = valuation::convert(book, &holding.currency, &quote.currency);
    let has_cost = holding.lots.iter().any(|l| l.cost_basis.is_some());
    let from_yield = holding
        .yield_pct
        .zip(quote.price)
        .map(|(pct, price)| pct / 100.0 * quantity * price);
    let from_amount = holding
        .income_monthly
        .zip(to_row)
        .map(|(monthly, fx)| monthly * 12.0 * fx);
    let income = match (from_yield, from_amount) {
        (None, None) => None,
        (a, b) => Some(a.unwrap_or(0.0) + b.unwrap_or(0.0)),
    };
    SnapshotRow {
        date,
        holding_id: holding.id.clone(),
        key: holding.key.clone(),
        asset_type: holding.asset_type.clone(),
        subtype: holding.subtype.clone(),
        theme: holding.theme.clone(),
        quantity: sign * quantity,
        price: quote.price,
        currency: quote.currency,
        fx_to_usd: quote.to_usd,
        cost_basis: has_cost
            .then(|| to_row.map(|fx| holding.cost_basis() * fx))
            .flatten(),
        income_rate: income,
        source: Source::App,
    }
}

/// Today's picture of the book: one row per holding.
pub fn today_rows(book: &Book, today: i64) -> Vec<SnapshotRow> {
    book.holdings
        .iter()
        .map(|h| snapshot_row(book, h, today))
        .collect()
}

fn differs(a: f64, b: f64) -> bool {
    (a - b).abs() > 1e-9 * a.abs().max(b.abs()).max(1.0)
}

/// What has to be appended so the log shows today as the book has it.
///
/// Nothing is logged for today yet: every row. Otherwise only what changed
/// since: holdings that are new or whose quantity, labels or cost differ,
/// and a zero-quantity row for each holding that was logged today and has
/// since been deleted. Prices moving during the day do not cause a re-log.
pub fn rows_to_append(log: &Log, today: i64, current: &[SnapshotRow]) -> Vec<SnapshotRow> {
    let logged: HashMap<&str, &SnapshotRow> = log
        .rows
        .iter()
        .filter(|r| r.date == today)
        .map(|r| (r.holding_id.as_str(), r))
        .collect();
    let mut out: Vec<SnapshotRow> = current
        .iter()
        .filter(|now| match logged.get(now.holding_id.as_str()) {
            None => true,
            Some(before) => {
                differs(before.quantity, now.quantity)
                    || before.cost_basis.is_some() != now.cost_basis.is_some()
                    || differs(
                        before.cost_basis.unwrap_or(0.0),
                        now.cost_basis.unwrap_or(0.0),
                    )
                    || (
                        before.key.as_str(),
                        before.asset_type.as_str(),
                        before.subtype.as_str(),
                        before.theme.as_str(),
                    ) != (
                        now.key.as_str(),
                        now.asset_type.as_str(),
                        now.subtype.as_str(),
                        now.theme.as_str(),
                    )
                    || before.currency != now.currency
                    || (before.price.is_none() && now.price.is_some())
            }
        })
        .cloned()
        .collect();
    for (id, before) in &logged {
        if before.quantity != 0.0 && !current.iter().any(|now| now.holding_id == *id) {
            out.push(SnapshotRow {
                quantity: 0.0,
                source: Source::App,
                ..(*before).clone()
            });
        }
    }
    out
}

/// Exchange rates to log for a date: every currency the book has a rate for
/// and that is not logged for that date yet. USD is never logged; it is 1.
pub fn fx_to_append(log: &Log, today: i64, book: &Book) -> Vec<FxRow> {
    book.rates
        .iter()
        .filter(|rate| rate.currency != "USD")
        .filter(|rate| {
            !log.fx
                .iter()
                .any(|logged| logged.date == today && logged.currency == rate.currency)
        })
        .filter_map(|rate| {
            Some(FxRow {
                date: today,
                currency: rate.currency.clone(),
                to_usd: rate.to_usd.filter(|r| *r > 0.0)?,
            })
        })
        .collect()
}

fn optional(value: Option<f64>) -> Cell<'static> {
    value.map_or(Cell::Blank, Cell::Number)
}

fn place<'a>(cells: Vec<(&str, Cell<'a>)>, tab: &TabLayout) -> Vec<Cell<'a>> {
    let width = tab.columns.iter().map(|c| c.index + 1).max().unwrap_or(0);
    let mut out = vec![Cell::Blank; width];
    for (key, cell) in cells {
        if let Some(column) = tab.column(key) {
            out[column] = cell;
        }
    }
    out
}

/// A snapshot row as cells, laid out for the tab's current column order.
pub fn snapshot_cells<'a>(row: &'a SnapshotRow, tab: &TabLayout) -> Vec<Cell<'a>> {
    place(
        vec![
            ("date", Cell::Date(row.date)),
            ("holding_id", Cell::Text(&row.holding_id)),
            ("key", Cell::Text(&row.key)),
            ("type", Cell::Text(&row.asset_type)),
            ("subtype", Cell::Text(&row.subtype)),
            ("theme", Cell::Text(&row.theme)),
            ("quantity", Cell::Number(row.quantity)),
            ("price", optional(row.price)),
            ("currency", Cell::Text(&row.currency)),
            ("fx_to_usd", optional(row.fx_to_usd)),
            ("cost_basis", optional(row.cost_basis)),
            ("income_rate", optional(row.income_rate)),
            ("source", Cell::Text(row.source.as_str())),
        ],
        tab,
    )
}

pub fn fx_cells<'a>(row: &'a FxRow, tab: &TabLayout) -> Vec<Cell<'a>> {
    place(
        vec![
            ("date", Cell::Date(row.date)),
            ("currency", Cell::Text(&row.currency)),
            ("to_usd", Cell::Number(row.to_usd)),
        ],
        tab,
    )
}

/// One line on the history chart, aligned with [`History::dates`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Series {
    pub label: String,
    pub values: Vec<f64>,
}

/// A change in value since an earlier logged date, in the view currency.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Change {
    /// The earlier date, `YYYY-MM-DD`.
    pub since: String,
    pub amount: f64,
    pub pct: Option<f64>,
}

/// Change in net worth over fixed periods. A period is `None` when the log
/// does not reach back that far.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Recap {
    pub week: Option<Change>,
    pub month: Option<Change>,
    pub year_to_date: Option<Change>,
    pub year: Option<Change>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct HoldingChange {
    pub holding_id: String,
    pub change: Change,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct History {
    pub view_currency: String,
    /// Logged dates, oldest first, `YYYY-MM-DD`.
    pub dates: Vec<String>,
    /// Net worth on each date, in the view currency.
    pub net_worth: Vec<f64>,
    /// True where the date was reconstructed from purchase dates.
    pub estimated: Vec<bool>,
    pub by_type: Vec<Series>,
    pub by_subtype: Vec<Series>,
    pub by_theme: Vec<Series>,
    pub recap: Recap,
    /// Change in net worth since the previous logged date.
    pub since_last: Option<Change>,
    /// The same per holding. This is what a holding without a day change
    /// from Google (crypto, manual assets) shows instead.
    pub holdings_since_last: Vec<HoldingChange>,
}

fn change(since: i64, now: f64, before: f64) -> Change {
    let amount = now - before;
    Change {
        since: dates::iso(since),
        amount,
        pct: (before.abs() > 1e-9).then(|| amount / before.abs() * 100.0),
    }
}

/// The view currency's USD rate on a date: the latest logged on or before
/// it, else the earliest logged after it, else today's.
fn view_rate(fx: &[&FxRow], date: i64, today: Option<f64>) -> Option<f64> {
    if fx.is_empty() {
        return today;
    }
    let before = fx.iter().rev().find(|r| r.date <= date);
    before.or(fx.first()).map(|r| r.to_usd)
}

/// Computes the chart series, the recap and the changes since the previous
/// logged date. `view_to_usd_today` is today's rate for the view currency,
/// used for dates that have no logged rate.
pub fn build(log: &Log, view_currency: &str, view_to_usd_today: Option<f64>) -> History {
    let mut by_date: BTreeMap<i64, Vec<&SnapshotRow>> = BTreeMap::new();
    for row in &log.rows {
        by_date.entry(row.date).or_default().push(row);
    }
    let is_usd = view_currency == "USD";
    let view_fx: Vec<&FxRow> = log
        .fx
        .iter()
        .filter(|r| r.currency == view_currency)
        .collect();

    let days: Vec<i64> = by_date.keys().copied().collect();
    let mut net_worth = Vec::with_capacity(days.len());
    let mut estimated = Vec::with_capacity(days.len());
    // Per date, each holding's value in the view currency.
    let mut holding_values: Vec<HashMap<&str, f64>> = Vec::with_capacity(days.len());
    type Groups<'a> = BTreeMap<&'a str, Vec<f64>>;
    let (mut types, mut subtypes, mut themes): (Groups, Groups, Groups) = Default::default();
    // The last price and rate seen for a holding, for days it was logged without one.
    let mut carried: HashMap<&str, (f64, f64)> = HashMap::new();

    for (index, (day, rows)) in by_date.iter().enumerate() {
        let to_view = if is_usd {
            Some(1.0)
        } else {
            view_rate(&view_fx, *day, view_to_usd_today).map(|r| 1.0 / r)
        };
        let mut values: HashMap<&str, f64> = HashMap::new();
        let mut total = 0.0;
        for row in rows {
            let fx = row.fx_to_usd.or((row.currency == "USD").then_some(1.0));
            let priced = match (row.price, fx) {
                (Some(price), Some(fx)) => {
                    carried.insert(row.holding_id.as_str(), (price, fx));
                    Some((price, fx))
                }
                _ => carried.get(row.holding_id.as_str()).copied(),
            };
            let (Some((price, fx)), Some(to_view)) = (priced, to_view) else {
                continue;
            };
            let value = row.quantity * price * fx * to_view;
            total += value;
            values.insert(row.holding_id.as_str(), value);
            for (groups, label) in [
                (&mut types, row.asset_type.as_str()),
                (&mut subtypes, row.subtype.as_str()),
                (&mut themes, row.theme.as_str()),
            ] {
                groups.entry(label).or_insert_with(|| vec![0.0; days.len()])[index] += value;
            }
        }
        net_worth.push(total);
        estimated.push(!rows.is_empty() && rows.iter().all(|r| r.source == Source::Estimate));
        holding_values.push(values);
    }

    let series = |groups: Groups| {
        let mut out: Vec<Series> = groups
            .into_iter()
            .map(|(label, values)| Series {
                label: label.to_string(),
                values,
            })
            .collect();
        // Largest group today first.
        out.sort_by(|a, b| {
            let last = |s: &Series| s.values.last().copied().unwrap_or(0.0).abs();
            last(b)
                .total_cmp(&last(a))
                .then_with(|| a.label.cmp(&b.label))
        });
        out
    };

    let mut recap = Recap::default();
    let mut since_last = None;
    let mut holdings_since_last = Vec::new();
    if let (Some(&last_day), Some(&now)) = (days.last(), net_worth.last()) {
        // The latest logged date on or before `target`, if it is not the last one.
        let back_to = |target: i64| {
            let index = days.iter().rposition(|day| *day <= target)?;
            (index + 1 < days.len()).then(|| change(days[index], now, net_worth[index]))
        };
        recap = Recap {
            week: back_to(last_day - 7),
            month: back_to(dates::months_before(last_day, 1)),
            year_to_date: back_to(dates::start_of_year(last_day) - 1),
            year: back_to(dates::months_before(last_day, 12)),
        };
        if days.len() >= 2 {
            let previous = days.len() - 2;
            since_last = Some(change(days[previous], now, net_worth[previous]));
            let mut changes: Vec<HoldingChange> = holding_values[days.len() - 1]
                .iter()
                .filter_map(|(id, value)| {
                    let before = holding_values[previous].get(id)?;
                    Some(HoldingChange {
                        holding_id: id.to_string(),
                        change: change(days[previous], *value, *before),
                    })
                })
                .collect();
            changes.sort_by(|a, b| a.holding_id.cmp(&b.holding_id));
            holdings_since_last = changes;
        }
    }

    History {
        view_currency: view_currency.to_string(),
        dates: days.iter().map(|d| dates::iso(*d)).collect(),
        net_worth,
        estimated,
        by_type: series(types),
        by_subtype: series(subtypes),
        by_theme: series(themes),
        recap,
        since_last,
        holdings_since_last,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{self, ColumnLayout};
    use crate::model::{Lot, PriceSource, Rate};
    use serde_json::json;

    fn tab_layout(key: &str) -> TabLayout {
        let spec = layout::tab_spec(key).unwrap();
        TabLayout {
            key: Some(key.into()),
            sheet_id: 5,
            title: spec.title.into(),
            row_count: 1000,
            column_count: spec.columns.len() as u32,
            columns: spec
                .columns
                .iter()
                .enumerate()
                .map(|(index, c)| ColumnLayout {
                    key: c.key.into(),
                    index,
                })
                .collect(),
        }
    }

    fn day(text: &str) -> i64 {
        dates::parse_iso(text).unwrap()
    }

    fn row(
        date: &str,
        id: &str,
        asset_type: &str,
        quantity: f64,
        price: Option<f64>,
    ) -> SnapshotRow {
        SnapshotRow {
            date: day(date),
            holding_id: id.into(),
            key: id.to_uppercase(),
            asset_type: asset_type.into(),
            subtype: String::new(),
            theme: String::new(),
            quantity,
            price,
            currency: "USD".into(),
            fx_to_usd: Some(1.0),
            cost_basis: None,
            income_rate: None,
            source: Source::App,
        }
    }

    fn log(rows: Vec<SnapshotRow>) -> Log {
        Log { rows, fx: vec![] }
    }

    #[test]
    fn parses_values_and_lets_the_later_row_win() {
        let d = day("2026-11-27");
        let snapshots = json!([
            [
                "Date",
                "Holding ID",
                "Symbol or name",
                "Asset type",
                "Subtype",
                "Theme",
                "Quantity",
                "Price",
                "Currency",
                "FX to USD",
                "Cost basis",
                "Income rate",
                "Source"
            ],
            [
                d,
                "h_a",
                "AAPL",
                "Stocks",
                "US stocks",
                "AI",
                10,
                100.5,
                "usd",
                1,
                900,
                "",
                "app"
            ],
            [
                d,
                "h_b",
                "House",
                "Real estate",
                "",
                "",
                1,
                650000,
                "USD",
                1,
                500000,
                24000,
                "app"
            ],
            ["", "", "", "", "", "", "", "", "", "", "", "", ""],
            [
                "2026-11-27",
                "h_a",
                "AAPL",
                "Stocks",
                "US stocks",
                "AI",
                12,
                101,
                "USD",
                1,
                1100,
                "",
                "backfill"
            ],
            [
                d - 1,
                "h_a",
                "AAPL",
                "Stocks",
                "US stocks",
                "AI",
                10,
                "",
                "USD",
                1
            ],
            ["not a date", "h_c"],
        ]);
        let fx = json!([
            ["Date", "Currency", "To USD"],
            [d, "eur", 1.1],
            [d, "EUR", 1.09],
            [d, "GBP", 0]
        ]);
        let parsed = parse_log(
            &snapshots,
            &tab_layout("snapshots"),
            &fx,
            &tab_layout("fx_history"),
        );
        assert_eq!(parsed.rows.len(), 3);
        assert_eq!(parsed.rows[0].date, d - 1);
        assert_eq!(parsed.rows[0].price, None);
        // Within the date, order follows the last write: h_b, then the corrected h_a.
        assert_eq!(parsed.rows[1].holding_id, "h_b");
        assert_eq!(parsed.rows[1].income_rate, Some(24000.0));
        assert_eq!(
            (
                parsed.rows[2].quantity,
                parsed.rows[2].price,
                parsed.rows[2].source
            ),
            (12.0, Some(101.0), Source::Backfill)
        );
        assert_eq!(parsed.rows[2].currency, "USD");
        assert_eq!(
            parsed.fx,
            vec![FxRow {
                date: d,
                currency: "EUR".into(),
                to_usd: 1.09
            }]
        );
    }

    #[test]
    fn rows_follow_the_tabs_current_column_order() {
        let mut tab = tab_layout("snapshots");
        // The user moved `source` to the front.
        for column in &mut tab.columns {
            column.index = if column.key == "source" {
                0
            } else {
                column.index + 1
            };
        }
        let r = row("2026-11-27", "h_a", "Stocks", 10.0, None);
        let cells = snapshot_cells(&r, &tab);
        assert_eq!(cells[0], Cell::Text("app"));
        assert_eq!(cells[1], Cell::Date(day("2026-11-27")));
        assert_eq!(cells[8], Cell::Blank, "no price that day");
        assert_eq!(cells.len(), 13);
    }

    fn book() -> Book {
        let holding =
            |id: &str, debt: bool, currency: &str, price: f64, quantity: f64, cost: Option<f64>| {
                Holding {
                    id: id.into(),
                    row: 2,
                    key: id.to_uppercase(),
                    name: id.into(),
                    asset_type: if debt { "Debt".into() } else { "Stocks".into() },
                    subtype: String::new(),
                    theme: String::new(),
                    debt,
                    currency: currency.into(),
                    price_source: Some(PriceSource::Ticker),
                    price: Some(price),
                    price_error: None,
                    change: None,
                    quote_currency: None,
                    as_of: None,
                    yield_pct: None,
                    income_monthly: None,
                    lots: vec![Lot {
                        id: "l_1".into(),
                        row: 2,
                        quantity: Some(quantity),
                        purchase_date: None,
                        cost_basis: cost,
                    }],
                }
            };
        let mut vod = holding("h_vod", false, "GBP", 104.0, 300.0, Some(250.0));
        vod.quote_currency = Some("GBX".into());
        vod.yield_pct = Some(5.0);
        let mut house = holding("h_house", false, "USD", 650_000.0, 1.0, Some(500_000.0));
        house.income_monthly = Some(2000.0);
        let mut broken = holding("h_gold", false, "USD", 0.0, 3.0, None);
        broken.price = None;
        broken.price_error = Some("refused".into());
        Book {
            sheet_now: Some(46355.4),
            view_currency: "EUR".into(),
            history_estimated: false,
            holdings: vec![
                vod,
                house,
                holding("h_loan", true, "USD", 300_000.0, 1.0, Some(400_000.0)),
                broken,
            ],
            orphan_lots: vec![],
            rates: vec![
                Rate {
                    currency: "USD".into(),
                    to_usd: Some(1.0),
                },
                Rate {
                    currency: "GBP".into(),
                    to_usd: Some(1.25),
                },
                Rate {
                    currency: "EUR".into(),
                    to_usd: Some(1.10),
                },
                Rate {
                    currency: "JPY".into(),
                    to_usd: None,
                },
            ],
        }
    }

    #[test]
    fn todays_rows_record_debts_negative_and_prices_in_major_units() {
        let rows = today_rows(&book(), 46355);
        let vod = &rows[0];
        assert_eq!(
            (
                vod.quantity,
                vod.price,
                vod.currency.as_str(),
                vod.fx_to_usd
            ),
            (300.0, Some(1.04), "GBP", Some(1.25))
        );
        assert_eq!(vod.cost_basis, Some(250.0));
        assert!((vod.income_rate.unwrap() - 0.05 * 300.0 * 1.04).abs() < 1e-9);
        assert_eq!(rows[1].income_rate, Some(24_000.0));
        assert_eq!((rows[2].quantity, rows[2].price), (-1.0, Some(300_000.0)));
        assert_eq!((rows[3].price, rows[3].cost_basis), (None, None));
    }

    #[test]
    fn a_new_day_logs_everything_and_the_same_day_logs_only_changes() {
        let today = 46355;
        let current = today_rows(&book(), today);
        let empty = Log::default();
        assert_eq!(rows_to_append(&empty, today, &current).len(), 4);

        let logged = log(current.clone());
        assert!(rows_to_append(&logged, today, &current).is_empty());

        // Later the same day: a price moves (ignored), a quantity changes, gold
        // gets a price, the loan is deleted, and a holding is added.
        let mut later = current.clone();
        later[0].price = Some(1.10);
        later[1].quantity = 2.0;
        later[3].price = Some(3600.0);
        later.remove(2);
        later.push(row("2026-11-29", "h_new", "Stocks", 5.0, Some(10.0)));
        let appended = rows_to_append(&logged, today, &later);
        let ids: Vec<(&str, f64)> = appended
            .iter()
            .map(|r| (r.holding_id.as_str(), r.quantity))
            .collect();
        assert_eq!(
            ids,
            vec![
                ("h_house", 2.0),
                ("h_gold", 3.0),
                ("h_new", 5.0),
                ("h_loan", 0.0)
            ]
        );
    }

    #[test]
    fn rates_are_logged_once_per_day_and_never_for_usd() {
        let mut logged = Log::default();
        let first = fx_to_append(&logged, 46355, &book());
        assert_eq!(
            first
                .iter()
                .map(|r| r.currency.as_str())
                .collect::<Vec<_>>(),
            vec!["GBP", "EUR"]
        );
        logged.fx = first;
        assert!(fx_to_append(&logged, 46355, &book()).is_empty());
        assert_eq!(fx_to_append(&logged, 46356, &book()).len(), 2);
    }

    #[test]
    fn net_worth_series_groups_and_carried_prices() {
        let history = build(
            &log(vec![
                row("2026-11-25", "h_a", "Stocks", 10.0, Some(100.0)),
                row("2026-11-25", "h_loan", "Debt", -1.0, Some(400.0)),
                // No price for h_a on the 26th: the last one is carried.
                row("2026-11-26", "h_a", "Stocks", 12.0, None),
                row("2026-11-26", "h_loan", "Debt", -1.0, Some(300.0)),
                row("2026-11-27", "h_a", "Stocks", 12.0, Some(110.0)),
                row("2026-11-27", "h_loan", "Debt", 0.0, Some(300.0)),
                row("2026-11-27", "h_b", "Crypto", 1.0, Some(50.0)),
            ]),
            "USD",
            None,
        );
        assert_eq!(
            history.dates,
            vec!["2026-11-25", "2026-11-26", "2026-11-27"]
        );
        assert_eq!(history.net_worth, vec![600.0, 900.0, 1370.0]);
        assert_eq!(
            history.by_type[0],
            Series {
                label: "Stocks".into(),
                values: vec![1000.0, 1200.0, 1320.0]
            }
        );
        assert_eq!(
            history.by_type[1],
            Series {
                label: "Crypto".into(),
                values: vec![0.0, 0.0, 50.0]
            }
        );
        assert_eq!(
            history.by_type[2],
            Series {
                label: "Debt".into(),
                values: vec![-400.0, -300.0, 0.0]
            }
        );
        let since = history.since_last.unwrap();
        assert_eq!((since.since.as_str(), since.amount), ("2026-11-26", 470.0));
        // h_b is new today, so it has no change since the previous date.
        let ids: Vec<&str> = history
            .holdings_since_last
            .iter()
            .map(|h| h.holding_id.as_str())
            .collect();
        assert_eq!(ids, vec!["h_a", "h_loan"]);
        assert_eq!(history.holdings_since_last[0].change.amount, 120.0);
        assert!((history.holdings_since_last[0].change.pct.unwrap() - 10.0).abs() < 1e-9);
    }

    #[test]
    fn view_currency_uses_the_rate_logged_for_each_date() {
        let mut l = log(vec![
            row("2026-11-20", "h_a", "Stocks", 1.0, Some(110.0)),
            row("2026-11-25", "h_a", "Stocks", 1.0, Some(110.0)),
            row("2026-11-27", "h_a", "Stocks", 1.0, Some(110.0)),
        ]);
        l.fx = vec![
            FxRow {
                date: day("2026-11-25"),
                currency: "EUR".into(),
                to_usd: 1.10,
            },
            FxRow {
                date: day("2026-11-27"),
                currency: "EUR".into(),
                to_usd: 1.00,
            },
            FxRow {
                date: day("2026-11-27"),
                currency: "GBP".into(),
                to_usd: 1.25,
            },
        ];
        // The 20th has no rate of its own: the earliest logged one is used.
        let history = build(&l, "EUR", Some(2.0));
        assert_eq!(
            history
                .net_worth
                .iter()
                .map(|v| v.round())
                .collect::<Vec<_>>(),
            vec![100.0, 100.0, 110.0]
        );
        // A currency with no logged rates at all falls back to today's.
        assert_eq!(
            build(&l, "CHF", Some(2.0)).net_worth,
            vec![55.0, 55.0, 55.0]
        );
        // And without even that, there is nothing to show.
        assert_eq!(build(&l, "CHF", None).net_worth, vec![0.0, 0.0, 0.0]);
    }

    #[test]
    fn recap_reaches_back_only_as_far_as_the_log() {
        let points = [
            ("2025-11-28", 100.0),
            ("2025-12-31", 120.0),
            ("2026-10-29", 150.0),
            ("2026-11-20", 160.0),
            ("2026-11-28", 170.0),
            ("2026-11-29", 200.0),
        ];
        let history = build(
            &log(points
                .iter()
                .map(|(d, v)| row(d, "h_a", "Stocks", 1.0, Some(*v)))
                .collect()),
            "USD",
            None,
        );
        let recap = &history.recap;
        let pair = |c: &Option<Change>| c.as_ref().map(|c| (c.since.clone(), c.amount));
        assert_eq!(pair(&recap.week), Some(("2026-11-20".into(), 40.0)));
        assert_eq!(pair(&recap.month), Some(("2026-10-29".into(), 50.0)));
        assert_eq!(pair(&recap.year_to_date), Some(("2025-12-31".into(), 80.0)));
        assert_eq!(pair(&recap.year), Some(("2025-11-28".into(), 100.0)));
        assert_eq!(recap.year.as_ref().unwrap().pct, Some(100.0));

        // A log that started last week has no month or year to compare with.
        let short = build(
            &log(points[3..]
                .iter()
                .map(|(d, v)| row(d, "h_a", "Stocks", 1.0, Some(*v)))
                .collect()),
            "USD",
            None,
        );
        assert_eq!(pair(&short.recap.week), Some(("2026-11-20".into(), 40.0)));
        assert_eq!(
            (short.recap.month.is_none(), short.recap.year.is_none()),
            (true, true)
        );
        // One point: nothing to compare at all.
        let single = build(
            &log(vec![row("2026-11-29", "h_a", "Stocks", 1.0, Some(1.0))]),
            "USD",
            None,
        );
        assert_eq!((single.since_last, single.recap), (None, Recap::default()));
    }

    #[test]
    fn dates_reconstructed_from_purchases_are_flagged() {
        let mut old = row("2024-01-05", "h_a", "Stocks", 1.0, Some(50.0));
        old.source = Source::Estimate;
        let history = build(
            &log(vec![
                old,
                row("2026-11-29", "h_a", "Stocks", 1.0, Some(100.0)),
            ]),
            "USD",
            None,
        );
        assert_eq!(history.estimated, vec![true, false]);
    }
}
