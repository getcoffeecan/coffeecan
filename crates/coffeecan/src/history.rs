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
    /// The account this part of the holding is in; empty for none.
    pub account: String,
    pub owner: String,
    pub tax_treatment: String,
}

impl SnapshotRow {
    /// What makes a row unique on a date: a holding is logged once per
    /// account and owner it is spread over.
    pub fn slot(&self) -> (&str, &str, &str) {
        (
            self.holding_id.as_str(),
            self.account.as_str(),
            self.owner.as_str(),
        )
    }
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
                .retain(|r| (r.date, r.slot()) != (row.date, row.slot()));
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

/// One row of the Snapshots tab as it stands. `None` without a date or a
/// holding id.
fn parse_row(cells: &[Value], tab: &TabLayout) -> Option<SnapshotRow> {
    let column = |key: &str| tab.column(key);
    let day = date_at(cells, column("date"))?;
    let holding_id = text_at(cells, column("holding_id"));
    if holding_id.is_empty() {
        return None;
    }
    Some(SnapshotRow {
        date: day,
        holding_id,
        key: text_at(cells, column("key")),
        asset_type: text_at(cells, column("type")),
        subtype: text_at(cells, column("subtype")),
        theme: text_at(cells, column("theme")),
        quantity: number_at(cells, column("quantity")).unwrap_or(0.0),
        price: number_at(cells, column("price")),
        currency: text_at(cells, column("currency")).to_uppercase(),
        fx_to_usd: number_at(cells, column("fx_to_usd")),
        cost_basis: number_at(cells, column("cost_basis")),
        income_rate: number_at(cells, column("income_rate")),
        source: Source::parse(&text_at(cells, column("source"))),
        account: text_at(cells, column("account")),
        owner: text_at(cells, column("owner")),
        tax_treatment: text_at(cells, column("tax_treatment")),
    })
}

/// Every row of the Snapshots tab that can be read, in the sheet's order,
/// with its row number there: nothing folded away. For looking into a day
/// that reads wrong; the app itself goes by [`parse_log`].
pub fn every_row(snapshots: &Value, snapshot_tab: &TabLayout) -> Vec<(usize, SnapshotRow)> {
    rows_of(snapshots)
        .iter()
        .enumerate()
        .filter_map(|(order, row)| Some((order + 2, parse_row(row.as_array()?, snapshot_tab)?)))
        .collect()
}

/// Reads the values of the Snapshots and FX history tabs. Rows without a
/// date or a holding id are skipped.
pub fn parse_log(
    snapshots: &Value,
    snapshot_tab: &TabLayout,
    fx: &Value,
    fx_tab: &TabLayout,
) -> Log {
    type Slot = (i64, String, String, String);
    let mut latest: BTreeMap<Slot, (usize, SnapshotRow)> = BTreeMap::new();
    for (order, row) in rows_of(snapshots).iter().enumerate() {
        let Some(parsed) = row
            .as_array()
            .and_then(|cells| parse_row(cells, snapshot_tab))
        else {
            continue;
        };
        let slot = (
            parsed.date,
            parsed.holding_id.clone(),
            parsed.account.clone(),
            parsed.owner.clone(),
        );
        latest.insert(slot, (order, parsed));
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

/// Today's rows for one holding: one per account and owner it is spread over.
fn snapshot_rows(book: &Book, holding: &Holding, date: i64) -> Vec<SnapshotRow> {
    let quote = valuation::quote(book, holding);
    let sign = if holding.debt { -1.0 } else { 1.0 };
    let total = holding.quantity();
    // Cost and income are kept in the row's currency, which is the one the
    // price is in. It almost always equals the holding's own currency.
    let to_row = valuation::convert(book, &holding.currency, &quote.currency);

    struct Part {
        account: String,
        owner: String,
        tax_treatment: String,
        quantity: f64,
        cost: f64,
        has_cost: bool,
    }
    let mut parts: Vec<Part> = Vec::new();
    for lot in &holding.lots {
        let index = parts
            .iter()
            .position(|p| (&p.account, &p.owner) == (&lot.account, &lot.owner))
            .unwrap_or_else(|| {
                parts.push(Part {
                    account: lot.account.clone(),
                    owner: lot.owner.clone(),
                    tax_treatment: lot.tax_treatment.clone(),
                    quantity: 0.0,
                    cost: 0.0,
                    has_cost: false,
                });
                parts.len() - 1
            });
        let part = &mut parts[index];
        part.quantity += lot.quantity.unwrap_or(0.0);
        part.cost += lot.cost_basis.unwrap_or(0.0);
        part.has_cost |= lot.cost_basis.is_some();
    }
    if parts.is_empty() {
        // A holding with no lots is still logged, with nothing in it.
        parts.push(Part {
            account: String::new(),
            owner: String::new(),
            tax_treatment: String::new(),
            quantity: 0.0,
            cost: 0.0,
            has_cost: false,
        });
    }
    let count = parts.len() as f64;

    parts
        .into_iter()
        .map(|part| {
            // A fixed monthly income is shared out by quantity; the rest
            // scales with what each part holds.
            let share = if total != 0.0 {
                part.quantity / total
            } else {
                1.0 / count
            };
            // The income of a year at today's rate, by the first that
            // applies, as the income forecast reads it: a bond pays its
            // coupon (the rest of what it earns is in its price), then a
            // monthly income, a dividend per unit, a yield.
            let income = if let Some(bond) = &holding.bond {
                bond.coupon_pct
                    .filter(|c| *c > 0.0)
                    .zip(to_row)
                    .map(|(coupon, fx)| coupon / 100.0 * part.quantity * fx)
            } else if let Some(monthly) = holding.income_monthly.filter(|m| *m != 0.0) {
                to_row.map(|fx| monthly * 12.0 * fx * share)
            } else if let Some(each) = holding.dividend.filter(|d| *d > 0.0) {
                to_row.map(|fx| each * part.quantity * fx)
            } else {
                holding
                    .yield_pct
                    .zip(quote.price)
                    .map(|(pct, price)| pct / 100.0 * part.quantity * price)
            };
            SnapshotRow {
                date,
                holding_id: holding.id.clone(),
                key: holding.key.clone(),
                asset_type: holding.asset_type.clone(),
                subtype: holding.subtype.clone(),
                theme: holding.theme.clone(),
                quantity: sign * part.quantity,
                price: quote.price,
                currency: quote.currency.clone(),
                fx_to_usd: quote.to_usd,
                cost_basis: part
                    .has_cost
                    .then(|| to_row.map(|fx| part.cost * fx))
                    .flatten(),
                income_rate: income,
                source: Source::App,
                account: part.account,
                owner: part.owner,
                tax_treatment: part.tax_treatment,
            }
        })
        .collect()
}

/// Today's picture of the book: a row for every holding in every account it
/// is held in.
pub fn today_rows(book: &Book, today: i64) -> Vec<SnapshotRow> {
    book.holdings
        .iter()
        .flat_map(|h| snapshot_rows(book, h, today))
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
    let logged: HashMap<(&str, &str, &str), &SnapshotRow> = log
        .rows
        .iter()
        .filter(|r| r.date == today)
        .map(|r| (r.slot(), r))
        .collect();
    let labels = |r: &SnapshotRow| {
        [
            r.key.clone(),
            r.asset_type.clone(),
            r.subtype.clone(),
            r.theme.clone(),
            r.tax_treatment.clone(),
        ]
    };
    let mut out: Vec<SnapshotRow> = current
        .iter()
        .filter(|now| match logged.get(&now.slot()) {
            None => true,
            Some(before) => {
                differs(before.quantity, now.quantity)
                    || before.cost_basis.is_some() != now.cost_basis.is_some()
                    || differs(
                        before.cost_basis.unwrap_or(0.0),
                        now.cost_basis.unwrap_or(0.0),
                    )
                    || labels(before) != labels(now)
                    || before.currency != now.currency
                    || (before.price.is_none() && now.price.is_some())
            }
        })
        .cloned()
        .collect();
    // Anything logged today that the book no longer has (a deleted holding, a
    // lot moved to another account) is zeroed.
    let mut gone: Vec<&SnapshotRow> = logged
        .values()
        .filter(|before| {
            before.quantity != 0.0 && !current.iter().any(|now| now.slot() == before.slot())
        })
        .copied()
        .collect();
    gone.sort_by_key(|r| (r.holding_id.clone(), r.account.clone(), r.owner.clone()));
    out.extend(gone.into_iter().map(|before| SnapshotRow {
        quantity: 0.0,
        source: Source::App,
        ..before.clone()
    }));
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
            ("account", Cell::Text(&row.account)),
            ("owner", Cell::Text(&row.owner)),
            ("tax_treatment", Cell::Text(&row.tax_treatment)),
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

/// One holding's price per unit on each logged date, in the holding's price
/// currency. `None` where no price is known yet. A day logged without a
/// price carries the last one seen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct PriceSeries {
    pub holding_id: String,
    pub values: Vec<Option<f64>>,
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
    pub by_account: Vec<Series>,
    pub by_owner: Vec<Series>,
    pub by_tax: Vec<Series>,
    pub recap: Recap,
    /// Change in net worth since the previous logged date.
    pub since_last: Option<Change>,
    /// The same per holding. This is what a holding without a day change
    /// from Google (crypto, manual assets) shows instead.
    pub holdings_since_last: Vec<HoldingChange>,
    /// Each holding's price over the logged dates, for working out returns.
    #[serde(default)]
    pub unit_prices: Vec<PriceSeries>,
    /// Each holding's income per unit per year at the rate logged on each
    /// date, in the currency of its price. `None` where none was logged.
    #[serde(default)]
    pub unit_income: Vec<PriceSeries>,
    /// For each holding, the first date the app logged it itself (not an
    /// estimate of the time before). A holding first logged on the last date
    /// was entered today: deleted today, it has no past worth keeping.
    #[serde(default)]
    pub first_logged: Vec<FirstLogged>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct FirstLogged {
    pub holding_id: String,
    /// `YYYY-MM-DD`.
    pub date: String,
}

fn change(since: i64, now: f64, before: f64) -> Change {
    let amount = now - before;
    Change {
        since: dates::iso(since),
        amount,
        pct: (before.abs() > 1e-9).then(|| amount / before.abs() * 100.0),
    }
}

/// Where one holding's rows are in the Snapshots tab, as stretches of rows
/// (zero-based, the end not included), lowest in the sheet first: deleted in
/// that order, no stretch moves one still to go.
pub fn stretches_of(every: &[(usize, SnapshotRow)], holding_id: &str) -> Vec<(usize, usize)> {
    let mut rows: Vec<usize> = every
        .iter()
        .filter(|(_, row)| row.holding_id == holding_id)
        .map(|(number, _)| number - 1)
        .collect();
    rows.sort_unstable();
    let mut out: Vec<(usize, usize)> = Vec::new();
    for row in rows {
        match out.last_mut() {
            Some((_, end)) if *end == row => *end = row + 1,
            _ => out.push((row, row + 1)),
        }
    }
    out.reverse();
    out
}

/// The holdings that are gone because they were sold, each with the day of
/// the sale: no longer one of `held`, with a sale of the same thing in the
/// Closed tab, already in the log by that day (bought again later, it is
/// another holding), and the sale took all there was of it then. Never what
/// was only deleted. `rows` in the order of the sheet.
pub fn sold_until<'a>(
    rows: impl Iterator<Item = &'a SnapshotRow>,
    held: &std::collections::HashSet<String>,
    closed: &[crate::closed::ClosedLot],
) -> HashMap<String, i64> {
    // For each thing sold: what went on each day of sale, by account and owner.
    type Parts<'p> = Vec<(&'p str, &'p str, f64)>;
    let mut sales: HashMap<String, BTreeMap<i64, Parts<'_>>> = HashMap::new();
    for lot in closed {
        let Some(day) = dates::parse_iso(&lot.sale_date) else {
            continue;
        };
        sales
            .entry(crate::model::normalize_key(&lot.holding))
            .or_default()
            .entry(day)
            .or_default()
            .push((lot.account.trim(), lot.owner.trim(), lot.quantity.abs()));
    }
    let mut out = HashMap::new();
    if sales.is_empty() {
        return out;
    }
    let mut by_holding: BTreeMap<&str, Vec<&SnapshotRow>> = BTreeMap::new();
    for row in rows {
        if !held.contains(&row.holding_id) {
            by_holding
                .entry(row.holding_id.as_str())
                .or_default()
                .push(row);
        }
    }
    for (id, rows) in by_holding {
        let Some(days) = rows
            .last()
            .and_then(|row| sales.get(&crate::model::normalize_key(&row.key)))
        else {
            continue;
        };
        // Rows of nothing are the estimate taken back, not a day it was held.
        let Some(first) = rows
            .iter()
            .filter(|r| r.quantity != 0.0)
            .map(|r| r.date)
            .min()
        else {
            continue;
        };
        // The same thing may have been sold more than once: from another
        // account, or bought again and sold again. This holding's sale is the
        // first, from the day it is in the log, that took all there was of it
        // then: account by account where the sale's accounts are the log's,
        // and else in all.
        let mut in_all: Option<i64> = None;
        let mut by_account: Option<i64> = None;
        for (&day, sold) in days.range(first..) {
            // What there was of it on the last day it is logged as held up
            // to the sale: the latest row of each account and owner.
            let there_was = || rows.iter().filter(|r| r.date <= day && r.quantity != 0.0);
            let Some(last_day) = there_was().map(|r| r.date).max() else {
                continue;
            };
            let mut parts: BTreeMap<(&str, &str), f64> = BTreeMap::new();
            for row in there_was().filter(|r| r.date == last_day) {
                parts.insert((row.account.trim(), row.owner.trim()), row.quantity.abs());
            }
            let enough = |sold: f64, there: f64| sold >= there * (1.0 - 1e-6);
            if parts.iter().all(|((account, owner), there)| {
                let went: f64 = sold
                    .iter()
                    .filter(|(a, o, _)| a == account && o == owner)
                    .map(|(_, _, quantity)| quantity)
                    .sum();
                enough(went, *there)
            }) {
                by_account = Some(day);
                break;
            }
            let went: f64 = sold.iter().map(|(_, _, quantity)| quantity).sum();
            if in_all.is_none() && enough(went, parts.values().sum()) {
                in_all = Some(day);
            }
        }
        if let Some(day) = by_account.or(in_all) {
            out.insert(id.to_string(), day);
        }
    }
    out
}

/// The rows of the Snapshots tab that are wrong about something that was
/// sold, as stretches to delete (zero-based, the end not included, lowest in
/// the sheet first, as [`stretches_of`]). Something entered with its day of
/// purchase and then recorded as sold on a day long past was estimated, and
/// perhaps logged, as held up to the day the sale was recorded: from the
/// day after the sale those rows are wrong. And where the estimate of the
/// days it was held has since been taken back (rows of nothing, written
/// last, as is done for a holding that is gone), those rows go too, so that
/// the days it was held count again.
///
/// Only what was sold ([`sold_until`]), never what was deleted.
pub fn rows_after_sale(
    every: &[(usize, SnapshotRow)],
    held: &std::collections::HashSet<String>,
    closed: &[crate::closed::ClosedLot],
) -> Vec<(usize, usize)> {
    let sold = sold_until(every.iter().map(|(_, row)| row), held, closed);
    if sold.is_empty() {
        return Vec::new();
    }
    // The day each was bought, where the sale says: nothing is put back
    // before it.
    let bought = |key: &str, sold_on: i64| -> Option<i64> {
        closed
            .iter()
            .filter(|lot| crate::model::normalize_key(&lot.holding) == key)
            .filter(|lot| dates::parse_iso(&lot.sale_date) == Some(sold_on))
            .filter_map(|lot| lot.purchase_date.as_deref().and_then(dates::parse_iso))
            .min()
    };
    let mut rows: Vec<usize> = Vec::new();
    for (id, sold_on) in &sold {
        let own: Vec<&(usize, SnapshotRow)> = every
            .iter()
            .filter(|(_, row)| row.holding_id == *id)
            .collect();
        rows.extend(
            own.iter()
                .filter(|(_, row)| row.date > *sold_on)
                .map(|(number, _)| number - 1),
        );
        // The estimate taken back: the rows of nothing that come last.
        let from = own
            .last()
            .and_then(|(_, row)| bought(&crate::model::normalize_key(&row.key), *sold_on));
        rows.extend(
            own.iter()
                .rev()
                .filter(|(_, row)| row.date <= *sold_on)
                .take_while(|(_, row)| row.source == Source::Estimate && row.quantity == 0.0)
                .filter(|(_, row)| from.is_none_or(|from| row.date >= from))
                .map(|(number, _)| number - 1),
        );
    }
    rows.sort_unstable();
    rows.dedup();
    let mut out: Vec<(usize, usize)> = Vec::new();
    for row in rows {
        match out.last_mut() {
            Some((_, end)) if *end == row => *end = row + 1,
            _ => out.push((row, row + 1)),
        }
    }
    out.reverse();
    out
}

/// A row as the chart counts it on its date.
#[derive(Debug, Clone, PartialEq)]
pub struct Counted {
    pub row: SnapshotRow,
    /// In USD. `None` when no price is known for the holding by that date:
    /// the row adds nothing.
    pub value: Option<f64>,
    /// The row has no price of its own and goes by the last one seen.
    pub carried: bool,
}

/// Every row [`build`] counts, date by date, with what it adds in USD. For
/// looking into a day that reads wrong: it follows `build` and changes
/// nothing.
pub fn counted(log: &Log) -> BTreeMap<i64, Vec<Counted>> {
    let mut out: BTreeMap<i64, Vec<Counted>> = BTreeMap::new();
    let mut last: HashMap<&str, (f64, f64)> = HashMap::new();
    let mut rows: Vec<&SnapshotRow> = log
        .rows
        .iter()
        .filter(|r| r.source != Source::Estimate || r.quantity != 0.0)
        .collect();
    rows.sort_by_key(|r| r.date);
    for row in rows {
        let fx = row.fx_to_usd.or((row.currency == "USD").then_some(1.0));
        let (priced, carried) = match (row.price, fx) {
            (Some(price), Some(fx)) => {
                last.insert(row.holding_id.as_str(), (price, fx));
                (Some((price, fx)), false)
            }
            _ => (last.get(row.holding_id.as_str()).copied(), true),
        };
        out.entry(row.date).or_default().push(Counted {
            row: row.clone(),
            value: priced.map(|(price, fx)| row.quantity * price * fx),
            carried,
        });
    }
    out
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

/// The recap and the change since the previous date, for one series.
fn recap_of(days: &[i64], values: &[f64]) -> (Recap, Option<Change>) {
    let (Some(&last_day), Some(&now)) = (days.last(), values.last()) else {
        return (Recap::default(), None);
    };
    // The latest logged date on or before `target`, if it is not the last one.
    let back_to = |target: i64| {
        let index = days.iter().rposition(|day| *day <= target)?;
        (index + 1 < days.len()).then(|| change(days[index], now, values[index]))
    };
    let recap = Recap {
        week: back_to(last_day - 7),
        month: back_to(dates::months_before(last_day, 1)),
        year_to_date: back_to(dates::start_of_year(last_day) - 1),
        year: back_to(dates::months_before(last_day, 12)),
    };
    let since_last = (days.len() >= 2).then(|| {
        let previous = days.len() - 2;
        change(days[previous], now, values[previous])
    });
    (recap, since_last)
}

/// The same history seen as one owner's: net worth, recap and change since
/// the last date come from that owner's series. The breakdowns by type and
/// the like are not kept per owner and come back empty, as does the
/// per-holding change.
pub fn for_owner(history: &History, owner: &str) -> History {
    // Dates logged before any owner was recorded say nothing about who owned
    // what. Showing them as zero would draw a cliff, so they are left out.
    let known_from = (0..history.dates.len())
        .find(|i| {
            history
                .by_owner
                .iter()
                .any(|s| !s.label.trim().is_empty() && s.values[*i] != 0.0)
        })
        .unwrap_or(history.dates.len());
    let dates = history.dates[known_from..].to_vec();
    let days: Vec<i64> = dates.iter().filter_map(|d| dates::parse_iso(d)).collect();
    let net_worth = history
        .by_owner
        .iter()
        .find(|s| s.label.trim() == owner.trim())
        .map(|s| s.values[known_from..].to_vec())
        .unwrap_or_else(|| vec![0.0; dates.len()]);
    let (recap, since_last) = recap_of(&days, &net_worth);
    History {
        view_currency: history.view_currency.clone(),
        dates,
        net_worth,
        estimated: history.estimated[known_from..].to_vec(),
        recap,
        since_last,
        ..History::default()
    }
}

/// Computes the chart series, the recap and the changes since the previous
/// logged date. `view_to_usd_today` is today's rate for the view currency,
/// used for dates that have no logged rate.
pub fn build(log: &Log, view_currency: &str, view_to_usd_today: Option<f64>) -> History {
    let mut by_date: BTreeMap<i64, Vec<&SnapshotRow>> = BTreeMap::new();
    // A zeroed estimate row only takes an older estimate back out. It must
    // not put a date on the chart by itself.
    for row in log
        .rows
        .iter()
        .filter(|r| r.source != Source::Estimate || r.quantity != 0.0)
    {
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
    let (mut accounts, mut owners, mut taxes): (Groups, Groups, Groups) = Default::default();
    // The last price and rate seen for a holding, for days it was logged without one.
    let mut carried: HashMap<&str, (f64, f64)> = HashMap::new();
    let mut unit_prices: BTreeMap<&str, Vec<Option<f64>>> = BTreeMap::new();
    // A holding's logged income and quantity on each date, over its rows.
    let mut income_logged: BTreeMap<&str, Vec<Option<(f64, f64)>>> = BTreeMap::new();

    for (index, (day, rows)) in by_date.iter().enumerate() {
        let to_view = if is_usd {
            Some(1.0)
        } else {
            view_rate(&view_fx, *day, view_to_usd_today).map(|r| 1.0 / r)
        };
        let mut values: HashMap<&str, f64> = HashMap::new();
        let mut total = 0.0;
        for row in rows {
            if let Some(income) = row.income_rate.filter(|_| row.source == Source::App) {
                let slot = &mut income_logged
                    .entry(row.holding_id.as_str())
                    .or_insert_with(|| vec![None; days.len()])[index];
                let (sum, quantity) = slot.unwrap_or((0.0, 0.0));
                *slot = Some((sum + income, quantity + row.quantity.abs()));
            }
            let fx = row.fx_to_usd.or((row.currency == "USD").then_some(1.0));
            let priced = match (row.price, fx) {
                (Some(price), Some(fx)) => {
                    carried.insert(row.holding_id.as_str(), (price, fx));
                    Some((price, fx))
                }
                _ => carried.get(row.holding_id.as_str()).copied(),
            };
            if let Some((price, _)) = priced {
                unit_prices
                    .entry(row.holding_id.as_str())
                    .or_insert_with(|| vec![None; days.len()])[index] = Some(price);
            }
            let (Some((price, fx)), Some(to_view)) = (priced, to_view) else {
                continue;
            };
            let value = row.quantity * price * fx * to_view;
            total += value;
            // A holding in several accounts has several rows on a date.
            *values.entry(row.holding_id.as_str()).or_default() += value;
            for (groups, label) in [
                (&mut types, row.asset_type.as_str()),
                (&mut subtypes, row.subtype.as_str()),
                (&mut themes, row.theme.as_str()),
                (&mut accounts, row.account.as_str()),
                (&mut owners, row.owner.as_str()),
                (&mut taxes, row.tax_treatment.as_str()),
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

    let (recap, since_last) = recap_of(&days, &net_worth);
    let mut holdings_since_last = Vec::new();
    if days.len() >= 2 {
        let (last, previous) = (days.len() - 1, days.len() - 2);
        let mut changes: Vec<HoldingChange> = holding_values[last]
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

    let mut first_logged: BTreeMap<&str, i64> = BTreeMap::new();
    for row in log.rows.iter().filter(|r| r.source != Source::Estimate) {
        let first = first_logged
            .entry(row.holding_id.as_str())
            .or_insert(row.date);
        *first = (*first).min(row.date);
    }

    History {
        first_logged: first_logged
            .into_iter()
            .map(|(id, day)| FirstLogged {
                holding_id: id.to_string(),
                date: dates::iso(day),
            })
            .collect(),
        view_currency: view_currency.to_string(),
        dates: days.iter().map(|d| dates::iso(*d)).collect(),
        net_worth,
        estimated,
        by_type: series(types),
        by_subtype: series(subtypes),
        by_theme: series(themes),
        by_account: series(accounts),
        by_owner: series(owners),
        by_tax: series(taxes),
        recap,
        since_last,
        holdings_since_last,
        unit_prices: unit_prices
            .into_iter()
            .map(|(id, values)| PriceSeries {
                holding_id: id.to_string(),
                values,
            })
            .collect(),
        unit_income: income_logged
            .into_iter()
            .map(|(id, logged)| PriceSeries {
                holding_id: id.to_string(),
                values: logged
                    .into_iter()
                    .map(|slot| {
                        slot.filter(|(_, quantity)| *quantity > 0.0)
                            .map(|(income, quantity)| income / quantity)
                    })
                    .collect(),
            })
            .collect(),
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
            account: String::new(),
            owner: String::new(),
            tax_treatment: String::new(),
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
        assert_eq!(
            cells.len(),
            17,
            "the gap left where `source` used to be stays blank"
        );
    }

    fn book() -> Book {
        let holding =
            |id: &str, debt: bool, currency: &str, price: f64, quantity: f64, cost: Option<f64>| {
                Holding {
                    notes: String::new(),
                    secured_by: String::new(),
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
                    lots: vec![Lot {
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
            import_setups: Vec::new(),
            sheet_now: Some(46355.4),
            view_currency: "EUR".into(),
            history_estimated: false,
            tax: Default::default(),
            plans: Vec::new(),
            distributions: Vec::new(),
            closed: Vec::new(),
            holdings: vec![
                vod,
                house,
                holding("h_loan", true, "USD", 300_000.0, 1.0, Some(400_000.0)),
                broken,
            ],
            accounts: vec![],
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
    fn a_dividend_or_a_coupon_is_logged_as_the_years_income() {
        // A written dividend is used before the yield: 0.09 on 300 shares.
        let mut with_dividend = book();
        with_dividend.holdings[0].dividend = Some(0.09);
        let rows = today_rows(&with_dividend, 46355);
        assert!((rows[0].income_rate.unwrap() - 27.0).abs() < 1e-9);

        // A bond pays its coupon on its face; its yield is in its price
        // and is not logged as income.
        let mut with_bond = book();
        let note = &mut with_bond.holdings[1];
        note.income_monthly = None;
        note.yield_pct = Some(5.0);
        note.lots[0].quantity = Some(10_000.0);
        note.bond = Some(crate::model::Bond {
            maturity_date: Some("2030-01-01".into()),
            coupon_pct: Some(4.0),
            coupon_frequency: Some(2.0),
            identifier: String::new(),
        });
        let rows = today_rows(&with_bond, 46355);
        assert_eq!(rows[1].income_rate, Some(400.0));
        // A bill has no coupon, so nothing is logged for it.
        with_bond.holdings[1].bond.as_mut().unwrap().coupon_pct = None;
        assert_eq!(today_rows(&with_bond, 46355)[1].income_rate, None);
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
    fn a_holding_in_two_accounts_is_logged_once_per_account() {
        let mut b = book();
        let in_account = |quantity: f64, cost: f64, account: &str, owner: &str, tax: &str| Lot {
            planned: false,
            fee: false,
            pieces: None,
            note: String::new(),
            id: "l_x".into(),
            row: 2,
            quantity: Some(quantity),
            purchase_date: None,
            cost_basis: Some(cost),
            account: account.into(),
            owner: owner.into(),
            tax_treatment: tax.into(),
        };
        // The house: half in the trust's name, half held directly by Isaac.
        b.holdings[1].lots = vec![
            in_account(0.5, 250_000.0, "", "Trust", ""),
            in_account(0.25, 125_000.0, "", "Isaac", ""),
            in_account(0.25, 125_000.0, "", "Isaac", ""),
        ];
        let rows = today_rows(&b, 46355);
        let house: Vec<&SnapshotRow> = rows.iter().filter(|r| r.holding_id == "h_house").collect();
        assert_eq!(house.len(), 2);
        assert_eq!(
            (
                house[0].owner.as_str(),
                house[0].quantity,
                house[0].cost_basis
            ),
            ("Trust", 0.5, Some(250_000.0))
        );
        assert_eq!(
            (
                house[1].owner.as_str(),
                house[1].quantity,
                house[1].cost_basis
            ),
            ("Isaac", 0.5, Some(250_000.0))
        );
        // The monthly income is shared out by quantity.
        assert_eq!(
            (house[0].income_rate, house[1].income_rate),
            (Some(12_000.0), Some(12_000.0))
        );

        // Later the same day Isaac's half moves into the trust: his row is
        // zeroed and the trust's row is logged again with the new quantity.
        let logged = log(rows);
        b.holdings[1].lots = vec![in_account(1.0, 500_000.0, "", "Trust", "")];
        let appended = rows_to_append(&logged, 46355, &today_rows(&b, 46355));
        let changes: Vec<(&str, f64)> = appended
            .iter()
            .map(|r| (r.owner.as_str(), r.quantity))
            .collect();
        assert_eq!(changes, vec![("Trust", 1.0), ("Isaac", 0.0)]);
    }

    #[test]
    fn history_splits_by_owner_and_can_be_seen_as_one_owners() {
        let owned =
            |date: &str, id: &str, owner: &str, account: &str, tax: &str, value: f64| SnapshotRow {
                owner: owner.into(),
                account: account.into(),
                tax_treatment: tax.into(),
                ..row(date, id, "Stocks", 1.0, Some(value))
            };
        let history = build(
            &log(vec![
                owned("2026-11-20", "h_a", "Isaac", "Schwab", "Taxable", 100.0),
                owned(
                    "2026-11-20",
                    "h_a",
                    "Trust",
                    "Fidelity",
                    "Tax-deferred",
                    300.0,
                ),
                owned("2026-11-27", "h_a", "Isaac", "Schwab", "Taxable", 150.0),
                owned(
                    "2026-11-27",
                    "h_a",
                    "Trust",
                    "Fidelity",
                    "Tax-deferred",
                    330.0,
                ),
                owned("2026-11-29", "h_a", "Isaac", "Schwab", "Taxable", 160.0),
                owned(
                    "2026-11-29",
                    "h_a",
                    "Trust",
                    "Fidelity",
                    "Tax-deferred",
                    300.0,
                ),
            ]),
            "USD",
            None,
        );
        assert_eq!(history.net_worth, vec![400.0, 480.0, 460.0]);
        assert_eq!(
            history.by_owner[0],
            Series {
                label: "Trust".into(),
                values: vec![300.0, 330.0, 300.0]
            }
        );
        assert_eq!(
            history.by_owner[1],
            Series {
                label: "Isaac".into(),
                values: vec![100.0, 150.0, 160.0]
            }
        );
        assert_eq!(history.by_account[0].label, "Fidelity");
        assert_eq!(
            history.by_tax[1],
            Series {
                label: "Taxable".into(),
                values: vec![100.0, 150.0, 160.0]
            }
        );
        // One holding, two rows a day: its change is the sum of both.
        assert_eq!(history.holdings_since_last[0].change.amount, -20.0);

        let isaac = for_owner(&history, "Isaac");
        assert_eq!(isaac.net_worth, vec![100.0, 150.0, 160.0]);
        assert_eq!(isaac.since_last.as_ref().map(|c| c.amount), Some(10.0));
        assert_eq!(
            isaac
                .recap
                .week
                .as_ref()
                .map(|c| (c.since.as_str(), c.amount)),
            Some(("2026-11-20", 60.0))
        );
        assert_eq!(isaac.dates, history.dates);
        // Dates from before owners were recorded are left out, not shown as zero.
        let mut older = owned("2026-11-10", "h_a", "", "", "", 380.0);
        older.source = Source::Backfill;
        let mut rows = vec![older];
        rows.extend(
            [("2026-11-20", 100.0), ("2026-11-29", 160.0)]
                .map(|(d, v)| owned(d, "h_a", "Isaac", "Schwab", "Taxable", v)),
        );
        let later = build(&log(rows), "USD", None);
        assert_eq!(later.net_worth, vec![380.0, 100.0, 160.0]);
        let scoped = for_owner(&later, "Isaac");
        assert_eq!(
            (
                scoped.dates.len(),
                scoped.net_worth.clone(),
                scoped.estimated.len()
            ),
            (2, vec![100.0, 160.0], 2)
        );
        assert_eq!(scoped.recap.month, None);
        // An owner with nothing has a flat zero line.
        assert_eq!(for_owner(&history, "Nobody").net_worth, vec![0.0, 0.0, 0.0]);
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
    fn a_holdings_rows_are_found_as_stretches_from_the_bottom_up() {
        let at = |number: usize, id: &str| (number, row("2026-11-27", id, "Stocks", 1.0, None));
        // Sheet rows 2 to 8; the header is row 1.
        let every = vec![
            at(2, "h_a"),
            at(3, "h_b"),
            at(4, "h_b"),
            at(5, "h_a"),
            at(6, "h_b"),
            at(7, "h_a"),
            at(8, "h_a"),
        ];
        assert_eq!(stretches_of(&every, "h_b"), vec![(5, 6), (2, 4)]);
        assert_eq!(stretches_of(&every, "h_a"), vec![(6, 8), (4, 5), (1, 2)]);
        assert_eq!(stretches_of(&every, "h_none"), vec![]);
    }

    #[test]
    fn what_was_sold_is_not_held_after_its_sale() {
        let sold = |key: &str, date: &str, quantity: f64| crate::closed::ClosedLot {
            holding: key.into(),
            sale_date: date.into(),
            quantity,
            ..Default::default()
        };
        let number = |rows: Vec<SnapshotRow>| -> Vec<(usize, SnapshotRow)> {
            rows.into_iter()
                .enumerate()
                .map(|(at, row)| (at + 2, row))
                .collect()
        };
        // A flat bought in 2022 and recorded as sold in June 2023: estimated
        // as held to this day. Beside it, something deleted and something held.
        let every = number(vec![
            row("2022-03-01", "h_flat", "Real estate", 1.0, Some(200.0)),
            row("2022-03-01", "h_gone", "Stocks", 5.0, Some(10.0)),
            row("2023-05-31", "h_flat", "Real estate", 1.0, Some(240.0)),
            row("2023-07-01", "h_flat", "Real estate", 1.0, Some(250.0)),
            row("2023-07-01", "h_gone", "Stocks", 5.0, Some(12.0)),
            row("2024-01-01", "h_flat", "Real estate", 1.0, Some(260.0)),
            row("2024-01-01", "h_kept", "Stocks", 3.0, Some(9.0)),
            row("2025-01-01", "h_flat", "Real estate", 1.0, Some(270.0)),
        ]);
        let held: std::collections::HashSet<String> = ["h_kept".to_string()].into();
        let closed = vec![
            sold("H_FLAT", "2023-06-01", 1.0),
            sold("H_KEPT", "2023-06-01", 3.0),
        ];
        // The flat's rows after the sale (sheet rows 5, 7 and 9), and nothing
        // of what was deleted or is still held.
        assert_eq!(
            rows_after_sale(&every, &held, &closed),
            vec![(8, 9), (6, 7), (4, 5)]
        );
        // Nothing sold, nothing taken out.
        assert_eq!(rows_after_sale(&every, &held, &[]), vec![]);

        // Sold in part: what was left was really held afterwards.
        let part = vec![sold("H_FLAT", "2023-06-01", 0.5)];
        assert_eq!(rows_after_sale(&every, &held, &part), vec![]);

        // Sold, and bought again later under a new holding since deleted:
        // the second stretch was never sold.
        let again = number(vec![
            row("2022-03-01", "h_flat", "Real estate", 1.0, Some(200.0)),
            SnapshotRow {
                key: "H_FLAT".into(),
                ..row("2025-01-01", "h_second", "Real estate", 1.0, Some(300.0))
            },
        ]);
        assert_eq!(
            rows_after_sale(&again, &held, &[sold("H_FLAT", "2023-06-01", 1.0)]),
            vec![]
        );

        // The estimate of the days it was held, taken back since: those rows
        // of nothing go, and the days count again. Not what was deleted.
        let estimate = |date: &str, id: &str, quantity: f64| SnapshotRow {
            source: Source::Estimate,
            ..row(date, id, "Real estate", quantity, Some(200.0))
        };
        let back = number(vec![
            estimate("2022-03-01", "h_flat", 1.0),
            estimate("2023-05-31", "h_flat", 1.0),
            estimate("2022-03-01", "h_gone", 5.0),
            estimate("2022-03-01", "h_flat", 0.0),
            estimate("2023-05-31", "h_flat", 0.0),
            estimate("2022-03-01", "h_gone", 0.0),
        ]);
        assert_eq!(
            rows_after_sale(&back, &held, &[sold("H_FLAT", "2023-06-01", 1.0)]),
            vec![(4, 6)]
        );
        // Nothing is put back before the day the sale says it was bought.
        let mut dated = sold("H_FLAT", "2023-06-01", 1.0);
        dated.purchase_date = Some("2023-01-01".into());
        assert_eq!(rows_after_sale(&back, &held, &[dated]), vec![(5, 6)]);

        // Two accounts on the day before the sale, both sold on it.
        let mut first = row("2023-05-31", "h_two", "Stocks", 4.0, Some(1.0));
        first.account = "First".into();
        let mut second = row("2023-05-31", "h_two", "Stocks", 6.0, Some(1.0));
        second.account = "Second".into();
        let mut after = row("2023-08-01", "h_two", "Stocks", 4.0, Some(1.0));
        after.account = "First".into();
        let two = number(vec![first, second, after]);
        assert_eq!(
            rows_after_sale(&two, &held, &[sold("H_TWO", "2023-06-01", 4.0)]),
            vec![]
        );
        assert_eq!(
            rows_after_sale(
                &two,
                &held,
                &[
                    sold("H_TWO", "2023-06-01", 4.0),
                    sold("h_two", "2023-06-01", 6.0)
                ]
            ),
            vec![(3, 4)]
        );
    }

    #[test]
    fn the_same_thing_sold_twice_is_each_holding_its_own_sale() {
        let sold = |date: &str, account: &str, quantity: f64| crate::closed::ClosedLot {
            holding: "FUND".into(),
            sale_date: date.into(),
            account: account.into(),
            quantity,
            ..Default::default()
        };
        let at = |date: &str, id: &str, account: &str, quantity: f64| SnapshotRow {
            key: "FUND".into(),
            account: account.into(),
            ..row(date, id, "Funds", quantity, Some(10.0))
        };
        // Ten in one account sold in 2023; four in another, entered later,
        // held over the same years and sold in 2024. Both drawn to 2025.
        let every: Vec<(usize, SnapshotRow)> = vec![
            at("2022-01-01", "h_one", "First", 10.0),
            at("2022-01-01", "h_two", "Second", 4.0),
            at("2023-09-01", "h_one", "First", 10.0),
            at("2023-09-01", "h_two", "Second", 4.0),
            at("2025-01-01", "h_one", "First", 10.0),
            at("2025-01-01", "h_two", "Second", 4.0),
        ]
        .into_iter()
        .enumerate()
        .map(|(at, row)| (at + 2, row))
        .collect();
        let held = std::collections::HashSet::new();
        let closed = vec![
            sold("2023-06-01", "First", 10.0),
            sold("2024-06-01", "Second", 4.0),
        ];
        let until = sold_until(every.iter().map(|(_, row)| row), &held, &closed);
        assert_eq!(until.get("h_one"), Some(&day("2023-06-01")));
        assert_eq!(until.get("h_two"), Some(&day("2024-06-01")));
        // The first loses its rows after 2023, the second only after 2024.
        assert_eq!(
            rows_after_sale(&every, &held, &closed),
            vec![(5, 7), (3, 4)]
        );
        // The later sale the smaller one, the other way round, and with the
        // sales' accounts changed since: each still finds its own.
        let closed = vec![sold("2023-06-01", "", 10.0), sold("2024-06-01", "", 4.0)];
        let until = sold_until(every.iter().map(|(_, row)| row), &held, &closed);
        assert_eq!(until.get("h_one"), Some(&day("2023-06-01")));
        // Four went in 2024, but ten in 2023 was already more than its four:
        // without the accounts it cannot be told apart, and goes by the first.
        assert_eq!(until.get("h_two"), Some(&day("2023-06-01")));
    }

    #[test]
    fn what_is_counted_on_a_day_adds_up_to_the_chart() {
        let mut second = row("2026-11-28", "h_a", "Stocks", 2.0, Some(10.0));
        second.account = "Other".into();
        let rows = vec![
            row("2026-11-27", "h_a", "Stocks", 2.0, Some(10.0)),
            // The same holding under two accounts on a date: both count.
            row("2026-11-28", "h_a", "Stocks", 2.0, Some(10.0)),
            second,
            // No price of its own: the last one seen.
            row("2026-11-29", "h_a", "Stocks", 2.0, None),
        ];
        let log = log(rows);
        let days = counted(&log);
        let history = build(&log, "USD", None);
        let totals: Vec<f64> = days
            .values()
            .map(|rows| rows.iter().filter_map(|c| c.value).sum())
            .collect();
        assert_eq!(totals, vec![20.0, 40.0, 20.0]);
        assert_eq!(totals, history.net_worth);
        // The holding was first logged by the app on the first of the dates.
        assert_eq!(history.first_logged.len(), 1);
        assert_eq!(history.first_logged[0].date, "2026-11-27");
        assert!(days[&day("2026-11-29")][0].carried);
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
