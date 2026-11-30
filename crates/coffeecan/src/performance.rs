//! How the holdings have done: gain, simple return and the money-weighted
//! return (the rate that makes the money put in grow to what it is worth).
//!
//! Everything is worked out from dated amounts of money. A lot is money out
//! on the day it was bought and money back, at today's value, today. Income
//! and sales, when they are recorded, are more dated amounts in the same sum.
//!
//! Income is counted as far as it is known. The daily log keeps each
//! holding's income rate (from its yield, dividend, rent or coupon); between
//! two logged dates a holding is taken to have earned at the earlier date's
//! rate, and that money comes back on the later date. Before the first
//! logged rate nothing is known and nothing is counted.
//! Amounts are in the view currency at today's rates, so a return is the
//! asset's own and leaves out what the currencies did in between.

use crate::dates;
use crate::history::History;
use crate::valuation::{HoldingView, LotView, PortfolioView};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// A way to group the lots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum Cut {
    AssetType,
    Subtype,
    Theme,
    Account,
    Owner,
    Tax,
    Holding,
}

/// A label left out of the figures, such as one account.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct HiddenLabel {
    pub cut: Cut,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct PerformanceQuery {
    /// The first day of the period, `YYYY-MM-DD`. `None` measures each lot
    /// from the day it was bought.
    pub from: Option<String>,
    pub by: Cut,
    pub hidden: Vec<HiddenLabel>,
}

/// The figures for a set of lots, in the view currency.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Measure {
    /// What was paid. Over a period: what it was worth when the period
    /// began, plus what was bought since.
    pub money_in: f64,
    pub value: f64,
    /// Income counted over the days measured: the payments recorded for a
    /// holding when there are any, otherwise an estimate from the rates
    /// logged day by day.
    pub income: f64,
    /// What it is worth now, plus the income, less the money put in.
    pub gain: f64,
    /// Gain over money in, as a percent.
    pub simple_pct: Option<f64>,
    /// The money-weighted return as a percent a year. `None` when there is
    /// nothing to solve: no time has passed, or no rate fits.
    pub annual_pct: Option<f64>,
    /// The same return over the days measured, not stretched to a year.
    pub period_pct: Option<f64>,
    /// The first day measured, `YYYY-MM-DD`.
    pub since: Option<String>,
    /// Days from `since` to today.
    pub days: u32,
    pub lots: u32,
}

/// One lot of a holding. A lot that cannot be measured is listed too, with
/// the reason in place of the figures.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct PerformanceLot {
    pub lot_id: String,
    /// The day it was bought, `YYYY-MM-DD`.
    pub bought: Option<String>,
    pub quantity: f64,
    /// What one unit cost, in `currency`. Only for holdings priced by a
    /// symbol and counted in units, where a price paid means something.
    pub unit_cost: Option<f64>,
    pub currency: String,
    pub note: String,
    /// Where it is held and whose it is; empty for none.
    pub account: String,
    pub owner: String,
    /// What the lot is worth today, in the view currency.
    pub value: f64,
    pub measure: Option<Measure>,
    /// Why there is no measure: `no_date` or `no_cost`.
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct PerformanceRow {
    pub holding_id: String,
    pub name: String,
    pub measure: Measure,
    /// The holding probably pays income, and none is counted here.
    pub income_likely: bool,
    /// The holding's lots in this group, oldest first, then those with no
    /// date. Those that cannot be measured are not in `measure`.
    pub lots: Vec<PerformanceLot>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct PerformanceGroup {
    /// Empty for lots that have no label.
    pub label: String,
    pub measure: Measure,
    pub holdings: Vec<PerformanceRow>,
}

/// A holding, or part of one, that the figures do not cover.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct LeftOut {
    pub holding_id: String,
    pub name: String,
    /// What is left out is worth, when it has a value.
    pub value: Option<f64>,
    /// `cash`, `no_date`, `no_cost` or `no_value`.
    pub reason: String,
}

/// Value against money put in, over the logged dates and today.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct PerformanceChart {
    pub dates: Vec<String>,
    pub value: Vec<f64>,
    pub money_in: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Performance {
    pub total: Measure,
    /// Largest value first.
    pub groups: Vec<PerformanceGroup>,
    pub left_out: Vec<LeftOut>,
    pub chart: PerformanceChart,
    /// How much of the assets on screen the figures cover, as a percent.
    pub covered_pct: Option<f64>,
    /// Some holding measured probably pays income, and none is counted for it.
    pub income_likely: bool,
    /// The first day income is counted from, `YYYY-MM-DD`: the first day a
    /// rate was logged or a payment recorded. `None` when no income is
    /// counted at all.
    pub income_since: Option<String>,
    /// Some of the income counted is recorded payments.
    pub income_recorded: bool,
    /// Some of the income counted is an estimate from logged rates.
    pub income_estimated: bool,
}

/// A dated amount of money: negative going in, positive coming back.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Flow {
    pub day: i64,
    pub amount: f64,
}

/// The yearly rate at which the flows balance, as a fraction: what a
/// spreadsheet calls XIRR. `None` when the flows are all on one day, all of
/// one sign, or no rate between a total loss and a hundredfold a year fits.
pub fn xirr(flows: &[Flow]) -> Option<f64> {
    let first = flows.iter().map(|f| f.day).min()?;
    let last = flows.iter().map(|f| f.day).max()?;
    if first == last
        || !flows.iter().any(|f| f.amount > 0.0)
        || !flows.iter().any(|f| f.amount < 0.0)
    {
        return None;
    }
    let worth = |rate: f64| -> f64 {
        flows
            .iter()
            .map(|f| f.amount / (1.0 + rate).powf((f.day - first) as f64 / 365.0))
            .sum()
    };
    let (mut low, mut high) = (-0.999_999, 100.0);
    let (at_low, at_high) = (worth(low), worth(high));
    if !at_low.is_finite() || !at_high.is_finite() || at_low.signum() == at_high.signum() {
        return None;
    }
    for _ in 0..200 {
        let middle = (low + high) / 2.0;
        if worth(middle).signum() == at_low.signum() {
            low = middle;
        } else {
            high = middle;
        }
        if high - low < 1e-10 {
            break;
        }
    }
    Some((low + high) / 2.0)
}

/// One lot, with its amounts in the view currency.
struct Stake<'a> {
    holding: &'a HoldingView,
    lot: &'a LotView,
    bought: i64,
    quantity: f64,
    cost: f64,
    value: f64,
    labels: [String; 7],
}

impl Stake<'_> {
    fn label(&self, cut: Cut) -> &str {
        &self.labels[cut as usize]
    }
}

/// A lot with a value that cannot be measured, for want of a date or a cost.
struct Skipped<'a> {
    holding: &'a HoldingView,
    lot: &'a LotView,
    value: f64,
    reason: &'static str,
    labels: [String; 7],
}

/// The lot as a row: what was bought, when, and for how much each.
fn lot_row(
    holding: &HoldingView,
    lot: &LotView,
    value: f64,
    measure: Option<Measure>,
    reason: Option<&str>,
) -> PerformanceLot {
    let quantity = lot.quantity.unwrap_or(0.0);
    let in_units = holding.price_source.as_deref() == Some("ticker")
        && holding.bond.is_none()
        && lot.pieces.is_none();
    PerformanceLot {
        lot_id: lot.id.clone(),
        bought: lot
            .purchase_date
            .as_deref()
            .and_then(dates::parse_iso)
            .map(dates::iso),
        quantity,
        unit_cost: lot
            .cost_basis
            .filter(|c| in_units && *c > 0.0 && quantity > 0.0)
            .map(|c| c / quantity),
        currency: holding.currency.clone(),
        note: lot.note.trim().to_string(),
        account: lot.account.trim().to_string(),
        owner: lot.owner.trim().to_string(),
        value,
        measure,
        reason: reason.map(str::to_string),
    }
}

/// Money kept as a balance. Its price does not move, so without a date and
/// an amount put in there is nothing to measure.
fn is_cash(holding: &HoldingView) -> bool {
    holding.asset_type.trim().eq_ignore_ascii_case("cash")
        && holding.price_source.as_deref() == Some("manual")
        && holding.bond.is_none()
}

/// Whether the holding probably pays income that the price does not show.
pub(crate) fn income_likely(holding: &HoldingView) -> bool {
    let kind = holding.asset_type.trim().to_ascii_lowercase();
    match holding.price_source.as_deref() {
        // A bill or a deposit earns through its price; a coupon is paid out.
        _ if holding.bond.is_some() => holding
            .bond
            .as_ref()
            .and_then(|b| b.coupon_pct)
            .is_some_and(|c| c > 0.0),
        Some("ticker") => !matches!(kind.as_str(), "crypto" | "gold"),
        _ => kind == "real estate" || holding.income_monthly.is_some(),
    }
}

/// The holding's name, or its key when it has none.
pub(crate) fn display_name(holding: &HoldingView) -> String {
    if holding.name.trim().is_empty() {
        holding.key.clone()
    } else {
        holding.name.clone()
    }
}

/// A lot's label under each cut, indexed by the cut.
pub(crate) fn lot_labels(holding: &HoldingView, lot: &LotView) -> [String; 7] {
    [
        holding.asset_type.trim().to_string(),
        holding.subtype.trim().to_string(),
        holding.theme.trim().to_string(),
        lot.account.trim().to_string(),
        lot.owner.trim().to_string(),
        lot.tax_treatment.trim().to_string(),
        display_name(holding),
    ]
}

pub(crate) fn is_hidden(labels: &[String; 7], hidden: &[HiddenLabel]) -> bool {
    hidden
        .iter()
        .any(|h| labels[h.cut as usize].eq_ignore_ascii_case(h.label.trim()))
}

/// View currency per unit of the holding's price currency, at today's rate.
fn today_rate(holding: &HoldingView) -> Option<f64> {
    let (value, price) = (holding.value?, holding.price?);
    let own = holding.quantity * price;
    (own.abs() > 1e-12).then(|| value / own)
}

/// Splits the assets in the view into lots that can be measured and what
/// has to be left out. Debts are neither.
fn stakes<'a>(
    view: &'a PortfolioView,
    hidden: &[HiddenLabel],
) -> (Vec<Stake<'a>>, Vec<Skipped<'a>>, Vec<LeftOut>, f64) {
    let mut measured = Vec::new();
    let mut skipped = Vec::new();
    let mut left: Vec<LeftOut> = Vec::new();
    let mut assets = 0.0;
    for holding in view.holdings.iter().filter(|h| !h.debt) {
        let name = display_name(holding);
        let leave = |reason: &str, value: Option<f64>, left: &mut Vec<LeftOut>| match left
            .iter_mut()
            .find(|l| l.holding_id == holding.id && l.reason == reason)
        {
            Some(entry) => entry.value = entry.value.zip(value).map(|(a, b)| a + b),
            None => left.push(LeftOut {
                holding_id: holding.id.clone(),
                name: name.clone(),
                value,
                reason: reason.to_string(),
            }),
        };
        // The rate that turns a cost in the holding's currency into the
        // view currency: the one the holding's own total was converted at.
        let own_cost: f64 = holding.lots.iter().filter_map(|l| l.cost_basis).sum();
        let cost_rate = match holding.cost {
            Some(cost) if own_cost.abs() > 1e-12 => Some(cost / own_cost),
            _ if holding.currency == holding.price_currency => today_rate(holding),
            _ => None,
        };
        for lot in &holding.lots {
            let quantity = lot.quantity.unwrap_or(0.0);
            if quantity == 0.0 {
                continue;
            }
            let labels = lot_labels(holding, lot);
            if is_hidden(&labels, hidden) {
                continue;
            }
            let value = holding
                .value
                .filter(|_| holding.quantity != 0.0)
                .map(|v| v * quantity / holding.quantity);
            assets += value.unwrap_or(0.0);
            let Some(value) = value else {
                leave("no_value", None, &mut left);
                continue;
            };
            // A cash balance is measured only when it says when the money
            // went in and how much: then the interest it earns is a return.
            let dated = lot
                .purchase_date
                .as_deref()
                .and_then(dates::parse_iso)
                .is_some()
                && lot.cost_basis.is_some_and(|c| c > 0.0);
            if is_cash(holding) && !dated {
                leave("cash", Some(value), &mut left);
                continue;
            }
            let Some(bought) = lot.purchase_date.as_deref().and_then(dates::parse_iso) else {
                leave("no_date", Some(value), &mut left);
                skipped.push(Skipped {
                    holding,
                    lot,
                    value,
                    reason: "no_date",
                    labels,
                });
                continue;
            };
            let cost = lot
                .cost_basis
                .filter(|c| *c > 0.0)
                .zip(cost_rate)
                .map(|(c, r)| c * r);
            let Some(cost) = cost else {
                leave("no_cost", Some(value), &mut left);
                skipped.push(Skipped {
                    holding,
                    lot,
                    value,
                    reason: "no_cost",
                    labels,
                });
                continue;
            };
            measured.push(Stake {
                holding,
                lot,
                bought,
                quantity,
                cost,
                value,
                labels,
            });
        }
    }
    (measured, skipped, left, assets)
}

/// Prices over the logged dates, looked up by holding.
struct Prices<'a> {
    days: Vec<i64>,
    series: HashMap<&'a str, &'a [Option<f64>]>,
    /// Income per unit per year at the rate logged on each day.
    income: HashMap<&'a str, &'a [Option<f64>]>,
}

impl<'a> Prices<'a> {
    fn new(history: Option<&'a History>) -> Self {
        let Some(history) = history else {
            return Prices {
                days: Vec::new(),
                series: HashMap::new(),
                income: HashMap::new(),
            };
        };
        Prices {
            days: history
                .dates
                .iter()
                .filter_map(|d| dates::parse_iso(d))
                .collect(),
            series: history
                .unit_prices
                .iter()
                .filter(|s| s.values.len() == history.dates.len())
                .map(|s| (s.holding_id.as_str(), s.values.as_slice()))
                .collect(),
            income: history
                .unit_income
                .iter()
                .filter(|s| s.values.len() == history.dates.len())
                .map(|s| (s.holding_id.as_str(), s.values.as_slice()))
                .collect(),
        }
    }

    /// What a lot was worth on `day`, in the view currency at today's rate:
    /// the last price logged on or before the day. A lot with no price that
    /// far back counts at what it cost.
    fn worth(&self, stake: &Stake, day: i64) -> f64 {
        let price = self
            .series
            .get(stake.holding.id.as_str())
            .and_then(|values| {
                let upto = self.days.partition_point(|d| *d <= day);
                values[..upto].iter().rev().find_map(|p| *p)
            });
        match price.zip(today_rate(stake.holding)) {
            Some((price, rate)) => stake.quantity * price * rate,
            None => stake.cost,
        }
    }
}

impl Prices<'_> {
    /// What a lot earned from `start` to `today`, as money coming back: over
    /// each stretch between two logged days, a year's income at the first
    /// day's rate for the part of a year the stretch is, paid at its end.
    fn income_flows(&self, stake: &Stake, start: i64, today: i64) -> Vec<Flow> {
        // What was recorded as received replaces the estimate altogether.
        if !stake.holding.distributions.is_empty() {
            return recorded_flows(stake, start, today);
        }
        let Some(rates) = self.income.get(stake.holding.id.as_str()) else {
            return Vec::new();
        };
        // A bill or a deposit earns through its price. Older log rows
        // carry its yield as income; counting it would count it twice.
        let no_coupon = |b: &crate::valuation::BondView| !b.coupon_pct.is_some_and(|c| c > 0.0);
        if stake.holding.bond.as_ref().is_some_and(no_coupon) {
            return Vec::new();
        }
        let Some(to_view) = today_rate(stake.holding) else {
            return Vec::new();
        };
        let mut flows = Vec::new();
        for (index, day) in self.days.iter().enumerate() {
            let Some(rate) = rates.get(index).copied().flatten() else {
                continue;
            };
            let next = self.days.get(index + 1).copied().unwrap_or(today);
            let (from, to) = ((*day).max(start), next.min(today));
            if to <= from {
                continue;
            }
            flows.push(Flow {
                day: to,
                amount: rate * stake.quantity * to_view * (to - from) as f64 / 365.0,
            });
        }
        flows
    }

    /// The first day a rate was logged or a payment recorded for any of the
    /// holdings measured.
    fn income_since(&self, stakes: &[Stake]) -> Option<i64> {
        stakes
            .iter()
            .filter_map(|s| {
                if s.holding.distributions.is_empty() {
                    let rates = self.income.get(s.holding.id.as_str())?;
                    let index = rates.iter().position(|r| r.is_some())?;
                    self.days.get(index).copied()
                } else {
                    s.holding
                        .distributions
                        .iter()
                        .filter_map(|paid| dates::parse_iso(&paid.date))
                        .min()
                }
            })
            .min()
    }
}

/// A lot's part of the payments recorded for its holding after `start`, up
/// to `today`: each payment is shared between the lots held on its day, by
/// quantity. A lot with no purchase date counts as held all along.
fn recorded_flows(stake: &Stake, start: i64, today: i64) -> Vec<Flow> {
    let Some(rate) = stake.holding.currency_rate else {
        return Vec::new();
    };
    let mut flows = Vec::new();
    for paid in &stake.holding.distributions {
        let Some(day) = dates::parse_iso(&paid.date) else {
            continue;
        };
        if day <= start || day > today || day < stake.bought {
            continue;
        }
        // Those held that day: the lots still here, and what has been
        // sold since.
        let day_of = |text: Option<&str>| text.and_then(dates::parse_iso);
        let lots: Vec<(f64, Option<i64>)> = stake
            .holding
            .lots
            .iter()
            .map(|lot| {
                (
                    lot.quantity.unwrap_or(0.0),
                    day_of(lot.purchase_date.as_deref()),
                )
            })
            .collect();
        let sold: Vec<(f64, Option<i64>, i64)> = stake
            .holding
            .sold
            .iter()
            .filter_map(|part| {
                Some((
                    part.quantity,
                    day_of(part.bought.as_deref()),
                    dates::parse_iso(&part.sold)?,
                ))
            })
            .collect();
        let held = crate::closed::held_on(&lots, &sold, day);
        if held <= 0.0 {
            continue;
        }
        flows.push(Flow {
            day,
            amount: paid.amount * rate * stake.quantity / held,
        });
    }
    flows
}

fn measure(stakes: &[&Stake], prices: &Prices, from: Option<i64>, today: i64) -> Measure {
    let mut flows = Vec::with_capacity(stakes.len() * 2);
    let mut money_in = 0.0;
    let mut value = 0.0;
    let mut income = 0.0;
    let mut since: Option<i64> = None;
    for stake in stakes {
        // Held when the period began: it starts at what it was worth then.
        let (day, amount) = match from {
            Some(start) if stake.bought <= start => (start, prices.worth(stake, start)),
            _ => (stake.bought, stake.cost),
        };
        flows.push(Flow {
            day,
            amount: -amount,
        });
        money_in += amount;
        value += stake.value;
        since = Some(since.map_or(day, |s| s.min(day)));
        for paid in prices.income_flows(stake, day, today) {
            income += paid.amount;
            flows.push(paid);
        }
    }
    flows.push(Flow {
        day: today,
        amount: value,
    });
    let days = since.map_or(0, |s| (today - s).max(0));
    let rate = if stakes.is_empty() {
        None
    } else {
        xirr(&flows)
    };
    let gain = value + income - money_in;
    Measure {
        money_in,
        value,
        income,
        gain,
        simple_pct: (money_in > 0.0).then(|| gain / money_in * 100.0),
        annual_pct: rate.map(|r| r * 100.0),
        period_pct: rate.map(|r| ((1.0 + r).powf(days as f64 / 365.0) - 1.0) * 100.0),
        since: since.map(dates::iso),
        days: days as u32,
        lots: stakes.len() as u32,
    }
}

fn chart(stakes: &[Stake], prices: &Prices, from: Option<i64>, today: i64) -> PerformanceChart {
    let Some(first) = stakes.iter().map(|s| s.bought).min() else {
        return PerformanceChart::default();
    };
    let start = from.map_or(first, |f| f.max(first));
    let mut days: Vec<i64> = prices
        .days
        .iter()
        .copied()
        .filter(|d| *d >= start && *d < today)
        .collect();
    if days.first() != Some(&start) {
        days.insert(0, start);
    }
    let mut chart = PerformanceChart::default();
    for day in days {
        let (mut value, mut money_in) = (0.0, 0.0);
        for stake in stakes.iter().filter(|s| s.bought <= day) {
            value += prices.worth(stake, day);
            money_in += match from {
                Some(start) if stake.bought <= start => prices.worth(stake, start),
                _ => stake.cost,
            };
        }
        chart.dates.push(dates::iso(day));
        chart.value.push(value);
        chart.money_in.push(money_in);
    }
    // Today, at today's prices.
    chart.dates.push(dates::iso(today));
    chart.value.push(stakes.iter().map(|s| s.value).sum());
    chart.money_in.push(
        stakes
            .iter()
            .map(|stake| match from {
                Some(start) if stake.bought <= start => prices.worth(stake, start),
                _ => stake.cost,
            })
            .sum(),
    );
    chart
}

/// Where a change in net worth came from: what the market did, what was
/// paid out to the owner, and what the owner added or took out.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ChangeSources {
    /// The day the change is counted from, `YYYY-MM-DD`: the last logged
    /// day on or before the one asked for, or the first logged day when the
    /// log starts later. `None` counts from nothing: the whole of it.
    pub since: Option<String>,
    /// Net worth on that day; zero when counting from nothing.
    pub start: f64,
    /// Net worth today.
    pub end: f64,
    /// `end` less `start`.
    pub change: f64,
    /// What prices did: for what was held all along, its value now against
    /// its value at the start; for what was bought since, its value now
    /// against what it cost.
    pub growth: f64,
    /// Income recorded as received since the start.
    pub income: f64,
    /// The rest: money added, less money taken out. Buying with new money,
    /// a bank balance that grew, a debt paid down.
    pub saved: f64,
    /// Purchases since the start with no cost, whose value therefore
    /// counts as saved and not as growth.
    pub unknown_cost: u32,
}

/// Splits the change in net worth since `from` into growth, income and
/// what was saved. `history` gives net worth and prices on the starting
/// day. Without `from`, or without a history, everything is counted from
/// nothing: growth is value over cost.
///
/// Cash kept as a balance and debts are not growth: when they move, money
/// was added or taken out. Income counts as received whether or not it was
/// kept. What was sold since the start and had been held before it is not
/// in the growth figure, so its gain shows up as saved.
pub fn change_sources(
    view: &PortfolioView,
    history: Option<&History>,
    from: Option<&str>,
    today: i64,
) -> ChangeSources {
    let prices = Prices::new(history);
    let worths = history.map(|h| h.net_worth.as_slice()).unwrap_or(&[]);
    // The starting day: one the log has, so there is a net worth for it.
    let start = from.and_then(dates::parse_iso).and_then(|wanted| {
        let upto = prices.days.partition_point(|d| *d <= wanted);
        let index = if upto > 0 { upto - 1 } else { 0 };
        let day = *prices.days.get(index)?;
        let worth = *worths.get(index)?;
        (day < today).then_some((day, worth))
    });
    let start_day = start.map(|(day, _)| day);
    let mut result = ChangeSources {
        since: start_day.map(dates::iso),
        start: start.map_or(0.0, |(_, worth)| worth),
        end: view.total.value,
        ..Default::default()
    };
    result.change = result.end - result.start;

    for holding in view.holdings.iter().filter(|h| !h.debt) {
        let rate = holding.currency_rate.unwrap_or(0.0);
        // What it was recorded as paying, whatever it is.
        result.income += holding
            .distributions
            .iter()
            .filter(|paid| {
                dates::parse_iso(&paid.date)
                    .is_some_and(|day| day <= today && start_day.is_none_or(|s| day > s))
            })
            .map(|paid| paid.amount * rate)
            .sum::<f64>();
        if is_cash(holding) || holding.quantity == 0.0 {
            continue;
        }
        let (Some(value), Some(price), Some(to_view)) =
            (holding.value, holding.price, today_rate(holding))
        else {
            continue;
        };
        // Its price on the starting day: the last one logged by then.
        let before = start_day.and_then(|day| {
            let values = prices.series.get(holding.id.as_str())?;
            let upto = prices.days.partition_point(|d| *d <= day);
            values[..upto].iter().rev().find_map(|p| *p)
        });
        for lot in &holding.lots {
            let quantity = lot.quantity.unwrap_or(0.0);
            if quantity == 0.0 {
                continue;
            }
            let bought = lot.purchase_date.as_deref().and_then(dates::parse_iso);
            let held_at_start = match (start_day, bought) {
                (None, _) => false,
                (Some(day), Some(bought)) => bought <= day,
                // No date: taken as held all along.
                (Some(_), None) => true,
            };
            if held_at_start {
                if let Some(before) = before {
                    result.growth += quantity * (price - before) * to_view;
                }
            } else {
                let now = value * quantity / holding.quantity;
                match lot.cost_basis.filter(|c| *c > 0.0) {
                    Some(cost) => result.growth += now - cost * rate,
                    None => result.unknown_cost += 1,
                }
            }
        }
    }
    // What was sold since the start, if it was also bought since: its gain.
    // Its payments count as income either way.
    for lot in &view.closed {
        let rate = lot.to_view.unwrap_or(0.0);
        let Some(sold) = dates::parse_iso(&lot.sale_date) else {
            continue;
        };
        if sold > today || start_day.is_some_and(|s| sold <= s) {
            continue;
        }
        let bought = lot.purchase_date.as_deref().and_then(dates::parse_iso);
        let since_start = start_day.is_none_or(|s| bought.is_some_and(|b| b > s));
        if let Some(cost) = lot.cost.filter(|c| *c > 0.0 && since_start) {
            result.growth += (lot.proceeds - cost) * rate;
        }
    }
    result.saved = result.change - result.growth - result.income;
    result
}

/// The performance of the assets in `view`. `history` gives past prices,
/// which a period that starts after a purchase needs; without it such a lot
/// starts the period at what it cost.
pub fn performance(
    view: &PortfolioView,
    history: Option<&History>,
    query: &PerformanceQuery,
    today: i64,
) -> Performance {
    let (stakes, skipped, left_out, assets) = stakes(view, &query.hidden);
    let prices = Prices::new(history);
    let from = query
        .from
        .as_deref()
        .and_then(dates::parse_iso)
        .filter(|day| *day < today);

    let mut by_label: BTreeMap<&str, Vec<&Stake>> = BTreeMap::new();
    for stake in &stakes {
        by_label
            .entry(stake.label(query.by))
            .or_default()
            .push(stake);
    }
    let mut groups: Vec<PerformanceGroup> = by_label
        .into_iter()
        .map(|(label, members)| {
            let mut by_holding: BTreeMap<&str, Vec<&Stake>> = BTreeMap::new();
            for stake in &members {
                by_holding
                    .entry(stake.holding.id.as_str())
                    .or_default()
                    .push(stake);
            }
            let mut holdings: Vec<PerformanceRow> = by_holding
                .into_values()
                .map(|lots| {
                    let holding = lots[0].holding;
                    let mut rows: Vec<PerformanceLot> = lots
                        .iter()
                        .map(|stake| {
                            let one = measure(&[stake], &prices, from, today);
                            lot_row(holding, stake.lot, stake.value, Some(one), None)
                        })
                        .chain(
                            skipped
                                .iter()
                                .filter(|s| {
                                    s.holding.id == holding.id
                                        && s.labels[query.by as usize] == label
                                })
                                .map(|s| lot_row(holding, s.lot, s.value, None, Some(s.reason))),
                        )
                        .collect();
                    // Oldest first; a lot with no date goes last.
                    rows.sort_by(|a, b| {
                        (a.bought.is_none(), &a.bought).cmp(&(b.bought.is_none(), &b.bought))
                    });
                    let measured = measure(&lots, &prices, from, today);
                    PerformanceRow {
                        holding_id: holding.id.clone(),
                        name: lots[0].label(Cut::Holding).to_string(),
                        income_likely: income_likely(holding) && measured.income == 0.0,
                        measure: measured,
                        lots: rows,
                    }
                })
                .collect();
            holdings.sort_by(|a, b| {
                b.measure
                    .value
                    .total_cmp(&a.measure.value)
                    .then_with(|| a.name.cmp(&b.name))
            });
            PerformanceGroup {
                label: label.to_string(),
                measure: measure(&members, &prices, from, today),
                holdings,
            }
        })
        .collect();
    groups.sort_by(|a, b| {
        b.measure
            .value
            .total_cmp(&a.measure.value)
            .then_with(|| a.label.cmp(&b.label))
    });

    let all: Vec<&Stake> = stakes.iter().collect();
    let total = measure(&all, &prices, from, today);
    Performance {
        covered_pct: (assets > 0.0).then(|| total.value / assets * 100.0),
        income_likely: groups
            .iter()
            .any(|g| g.holdings.iter().any(|h| h.income_likely)),
        income_since: prices
            .income_since(&stakes)
            .filter(|_| total.income != 0.0)
            .map(dates::iso),
        income_recorded: groups.iter().any(|g| {
            g.holdings.iter().any(|h| {
                h.measure.income != 0.0
                    && stakes.iter().any(|s| {
                        s.holding.id == h.holding_id && !s.holding.distributions.is_empty()
                    })
            })
        }),
        income_estimated: groups.iter().any(|g| {
            g.holdings.iter().any(|h| {
                h.measure.income != 0.0
                    && stakes
                        .iter()
                        .any(|s| s.holding.id == h.holding_id && s.holding.distributions.is_empty())
            })
        }),
        chart: chart(&stakes, &prices, from, today),
        total,
        groups,
        left_out,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::PriceSeries;
    use crate::valuation::LotView;

    fn day(text: &str) -> i64 {
        dates::parse_iso(text).unwrap()
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn xirr_matches_known_answers() {
        // 100 becomes 110 in a year: 10%.
        let one = [
            Flow {
                day: day("2025-01-01"),
                amount: -100.0,
            },
            Flow {
                day: day("2026-01-01"),
                amount: 110.0,
            },
        ];
        assert!(close(xirr(&one).unwrap(), 0.10));
        // The example in the spreadsheet documentation for XIRR.
        let sheet = [
            ("2008-01-01", -10_000.0),
            ("2008-03-01", 2_750.0),
            ("2008-10-30", 4_250.0),
            ("2009-02-15", 3_250.0),
            ("2009-04-01", 2_750.0),
        ]
        .map(|(d, amount)| Flow {
            day: day(d),
            amount,
        });
        assert!((xirr(&sheet).unwrap() - 0.373_362_535).abs() < 1e-6);
        // A loss.
        let loss = [
            Flow {
                day: day("2025-01-01"),
                amount: -100.0,
            },
            Flow {
                day: day("2027-01-01"),
                amount: 81.0,
            },
        ];
        assert!((xirr(&loss).unwrap() + 0.1).abs() < 1e-3);
    }

    #[test]
    fn xirr_has_no_answer_without_time_or_two_sides() {
        let same_day = [
            Flow {
                day: 100,
                amount: -100.0,
            },
            Flow {
                day: 100,
                amount: 110.0,
            },
        ];
        assert_eq!(xirr(&same_day), None);
        let one_sided = [
            Flow {
                day: 100,
                amount: -100.0,
            },
            Flow {
                day: 200,
                amount: -10.0,
            },
        ];
        assert_eq!(xirr(&one_sided), None);
        assert_eq!(xirr(&[]), None);
    }

    fn lot(id: &str, quantity: f64, bought: Option<&str>, cost: Option<f64>) -> LotView {
        LotView {
            id: id.into(),
            quantity: Some(quantity),
            purchase_date: bought.map(str::to_string),
            cost_basis: cost,
            account: String::new(),
            owner: String::new(),
            tax_treatment: String::new(),
            pieces: None,
            note: String::new(),
        }
    }

    fn holding(id: &str, kind: &str, source: &str, price: f64, lots: Vec<LotView>) -> HoldingView {
        let quantity: f64 = lots.iter().filter_map(|l| l.quantity).sum();
        let costs: Option<f64> = lots.iter().map(|l| l.cost_basis).sum();
        HoldingView {
            id: id.into(),
            key: id.into(),
            name: id.into(),
            asset_type: kind.into(),
            subtype: String::new(),
            theme: String::new(),
            debt: false,
            currency: "USD".into(),
            price_source: Some(source.into()),
            quantity,
            price: Some(price),
            price_currency: "USD".into(),
            value: Some(quantity * price),
            cost: costs,
            gain: None,
            gain_pct: None,
            day_change: None,
            day_change_pct: None,
            as_of: None,
            price_date: None,
            problem: None,
            yield_pct: None,
            income_monthly: None,
            dividend: None,
            pay_months: Vec::new(),
            currency_rate: Some(1.0),
            tax_kind: String::new(),
            not_investable: false,
            counts_as: Vec::new(),
            reviewed: None,
            commitment: None,
            distributions: Vec::new(),
            sold: Vec::new(),
            bond: None,
            secured_by: None,
            lots,
        }
    }

    fn view(holdings: Vec<HoldingView>) -> PortfolioView {
        PortfolioView {
            view_currency: "USD".into(),
            holdings,
            ..Default::default()
        }
    }

    fn query(from: Option<&str>) -> PerformanceQuery {
        PerformanceQuery {
            from: from.map(str::to_string),
            by: Cut::AssetType,
            hidden: Vec::new(),
        }
    }

    #[test]
    fn a_lot_is_measured_from_the_day_it_was_bought() {
        let today = day("2026-01-01");
        let stock = holding(
            "AAA",
            "Stocks",
            "ticker",
            121.0,
            vec![lot("l1", 10.0, Some("2024-01-01"), Some(1000.0))],
        );
        let result = performance(&view(vec![stock]), None, &query(None), today);
        assert!(close(result.total.money_in, 1000.0));
        assert!(close(result.total.value, 1210.0));
        assert!(close(result.total.gain, 210.0));
        assert!(close(result.total.simple_pct.unwrap(), 21.0));
        // 21% over two years (731 days) is very nearly 10% a year.
        assert!((result.total.annual_pct.unwrap() - 10.0).abs() < 0.05);
        assert!((result.total.period_pct.unwrap() - 21.0).abs() < 1e-6);
        assert_eq!(result.total.since.as_deref(), Some("2024-01-01"));
        assert_eq!(result.groups.len(), 1);
        assert_eq!(result.groups[0].label, "Stocks");
        assert!(result.groups[0].holdings[0].income_likely);
        assert!(close(result.covered_pct.unwrap(), 100.0));
    }

    #[test]
    fn what_cannot_be_measured_is_left_out_with_a_reason() {
        let today = day("2026-01-01");
        let stock = holding(
            "AAA",
            "Stocks",
            "ticker",
            10.0,
            vec![
                lot("l1", 10.0, Some("2025-01-01"), Some(80.0)),
                lot("l2", 10.0, None, Some(80.0)),
                lot("l3", 20.0, Some("2025-01-01"), None),
            ],
        );
        let bank = holding(
            "Checking",
            "Cash",
            "manual",
            500.0,
            vec![lot("l4", 1.0, None, None)],
        );
        let mut loan = holding(
            "Loan",
            "Debt",
            "manual",
            900.0,
            vec![lot("l5", 1.0, None, None)],
        );
        loan.debt = true;
        let result = performance(&view(vec![stock, bank, loan]), None, &query(None), today);
        assert!(close(result.total.value, 100.0));
        assert_eq!(result.total.lots, 1);
        let reasons: Vec<(&str, &str, Option<f64>)> = result
            .left_out
            .iter()
            .map(|l| (l.name.as_str(), l.reason.as_str(), l.value))
            .collect();
        assert_eq!(
            reasons,
            vec![
                ("AAA", "no_date", Some(100.0)),
                ("AAA", "no_cost", Some(200.0)),
                ("Checking", "cash", Some(500.0)),
            ]
        );
        // The lots that cannot be measured stay listed under the holding,
        // after the dated ones, with the reason.
        let lots: Vec<(&str, Option<&str>, f64)> = result.groups[0].holdings[0]
            .lots
            .iter()
            .map(|l| (l.lot_id.as_str(), l.reason.as_deref(), l.value))
            .collect();
        assert_eq!(
            lots,
            vec![
                ("l1", None, 100.0),
                ("l3", Some("no_cost"), 200.0),
                ("l2", Some("no_date"), 100.0),
            ]
        );
        // 100 measured out of 900 of assets; the debt is not an asset.
        assert!(close(result.covered_pct.unwrap(), 100.0 / 900.0 * 100.0));
    }

    #[test]
    fn a_period_starts_from_what_a_lot_was_worth_then() {
        let today = day("2026-07-01");
        let stock = holding(
            "AAA",
            "Stocks",
            "ticker",
            15.0,
            vec![
                // Held all year: worth 10 x 12 = 120 when the year began.
                lot("l1", 10.0, Some("2020-01-01"), Some(50.0)),
                // Bought during the year, so it comes in at its cost.
                lot("l2", 10.0, Some("2026-04-01"), Some(140.0)),
            ],
        );
        let history = History {
            dates: vec!["2025-12-31".into(), "2026-03-31".into()],
            unit_prices: vec![PriceSeries {
                holding_id: "AAA".into(),
                values: vec![Some(12.0), Some(14.0)],
            }],
            ..Default::default()
        };
        let result = performance(
            &view(vec![stock]),
            Some(&history),
            &query(Some("2026-01-01")),
            today,
        );
        assert!(close(result.total.money_in, 120.0 + 140.0));
        assert!(close(result.total.value, 300.0));
        assert!(close(result.total.gain, 40.0));
        assert_eq!(result.total.since.as_deref(), Some("2026-01-01"));

        // The chart: the start of the period, the logged date in it, today.
        assert_eq!(
            result.chart.dates,
            vec!["2026-01-01", "2026-03-31", "2026-07-01"]
        );
        assert!(close(result.chart.value[0], 120.0));
        assert!(close(result.chart.value[1], 140.0));
        assert!(close(result.chart.value[2], 300.0));
        assert!(close(result.chart.money_in[1], 120.0));
        assert!(close(result.chart.money_in[2], 260.0));

        // Lot by lot: the older one runs from the start of the period, the
        // newer one from the day it was bought.
        let lots = &result.groups[0].holdings[0].lots;
        assert_eq!(lots.len(), 2);
        assert_eq!(lots[0].lot_id, "l1");
        assert_eq!(lots[0].bought.as_deref(), Some("2020-01-01"));
        assert!(close(lots[0].unit_cost.unwrap(), 5.0));
        let older = lots[0].measure.as_ref().unwrap();
        assert_eq!(older.since.as_deref(), Some("2026-01-01"));
        assert!(close(older.money_in, 120.0));
        assert!(close(older.gain, 30.0));
        let newer = lots[1].measure.as_ref().unwrap();
        assert_eq!(newer.since.as_deref(), Some("2026-04-01"));
        assert!(close(newer.money_in, 140.0));
        assert!(close(newer.gain, 10.0));

        // Without a history, the older lot starts the period at its cost.
        let bare = holding(
            "AAA",
            "Stocks",
            "ticker",
            15.0,
            vec![lot("l1", 10.0, Some("2020-01-01"), Some(50.0))],
        );
        let result = performance(&view(vec![bare]), None, &query(Some("2026-01-01")), today);
        assert!(close(result.total.money_in, 50.0));
    }

    #[test]
    fn logged_income_comes_back_between_the_logged_days() {
        let today = day("2027-01-01");
        // 10 units bought for 1,000 two years ago, still worth 1,000.
        let stock = holding(
            "AAA",
            "Stocks",
            "ticker",
            100.0,
            vec![lot("l1", 10.0, Some("2025-01-01"), Some(1000.0))],
        );
        // Logged twice in the last year: 5 a unit a year, then 6.
        let history = History {
            dates: vec!["2026-01-01".into(), "2026-07-02".into()],
            unit_prices: vec![PriceSeries {
                holding_id: "AAA".into(),
                values: vec![Some(100.0), Some(100.0)],
            }],
            unit_income: vec![PriceSeries {
                holding_id: "AAA".into(),
                values: vec![Some(5.0), Some(6.0)],
            }],
            ..Default::default()
        };
        let result = performance(
            &view(vec![stock.clone()]),
            Some(&history),
            &query(None),
            today,
        );
        // 182 days at 50 a year, then 183 days at 60 a year.
        let expected = 50.0 * 182.0 / 365.0 + 60.0 * 183.0 / 365.0;
        assert!(close(result.total.income, expected));
        assert!(close(result.total.gain, expected));
        assert!(close(result.total.simple_pct.unwrap(), expected / 10.0));
        // About 5.5% in the second of two years: a little under 2.8% a year.
        let yearly = result.total.annual_pct.unwrap();
        assert!(yearly > 2.6 && yearly < 2.8, "{yearly}");
        assert_eq!(result.income_since.as_deref(), Some("2026-01-01"));
        // Income is counted, so the holding is no longer marked.
        assert!(!result.groups[0].holdings[0].income_likely);
        assert!(!result.income_likely);
        // Each lot has its own.
        let one = result.groups[0].holdings[0].lots[0]
            .measure
            .as_ref()
            .unwrap();
        assert!(close(one.income, expected));

        // A period that starts between two logged days takes the part of
        // the stretch that falls in it.
        let result = performance(
            &view(vec![stock.clone()]),
            Some(&history),
            &query(Some("2026-10-01")),
            today,
        );
        assert!(close(result.total.income, 60.0 * 92.0 / 365.0));

        // With no rate logged nothing is counted and the mark stays.
        let result = performance(&view(vec![stock]), None, &query(None), today);
        assert!(close(result.total.income, 0.0));
        assert!(result.income_likely);
        assert_eq!(result.income_since, None);
    }

    #[test]
    fn recorded_payments_replace_the_estimate_and_are_shared_between_lots() {
        let today = day("2027-01-01");
        let mut stock = holding(
            "AAA",
            "Stocks",
            "ticker",
            100.0,
            vec![
                lot("l1", 30.0, Some("2025-01-01"), Some(3000.0)),
                // Bought after the first payment, so it gets none of it.
                lot("l2", 10.0, Some("2026-06-01"), Some(1000.0)),
            ],
        );
        stock.distributions = vec![
            crate::valuation::Distribution {
                date: "2026-03-01".into(),
                amount: 60.0,
                kind: String::new(),
                note: String::new(),
            },
            crate::valuation::Distribution {
                date: "2026-09-01".into(),
                amount: 80.0,
                kind: String::new(),
                note: String::new(),
            },
        ];
        // A rate is logged too, and is ignored for this holding.
        let history = History {
            dates: vec!["2026-01-01".into()],
            unit_prices: vec![PriceSeries {
                holding_id: "AAA".into(),
                values: vec![Some(100.0)],
            }],
            unit_income: vec![PriceSeries {
                holding_id: "AAA".into(),
                values: vec![Some(50.0)],
            }],
            ..Default::default()
        };
        let result = performance(&view(vec![stock]), Some(&history), &query(None), today);
        assert!(close(result.total.income, 140.0));
        assert!(result.income_recorded && !result.income_estimated);
        assert_eq!(result.income_since.as_deref(), Some("2026-03-01"));
        let lots = &result.groups[0].holdings[0].lots;
        // The first lot: all of 60, then three quarters of 80.
        assert!(close(lots[0].measure.as_ref().unwrap().income, 120.0));
        assert!(close(lots[1].measure.as_ref().unwrap().income, 20.0));
        // No price change, so the gain is the income.
        assert!(close(result.total.gain, 140.0));
        assert!(result.total.annual_pct.unwrap() > 0.0);
    }

    #[test]
    fn dated_cash_is_measured_by_the_interest_it_pays() {
        let today = day("2027-01-01");
        // 10,000 shares of a money market fund, bought a year ago at 1 each.
        let mut fund = holding(
            "SNSXX",
            "Cash",
            "manual",
            1.0,
            vec![lot("l1", 10_000.0, Some("2026-01-01"), Some(10_000.0))],
        );
        fund.distributions = vec![crate::valuation::Distribution {
            date: "2026-12-31".into(),
            amount: 400.0,
            kind: "interest".into(),
            note: String::new(),
        }];
        let result = performance(&view(vec![fund]), None, &query(None), today);
        assert!(result.left_out.is_empty());
        assert!(close(result.total.income, 400.0));
        assert!(close(result.total.gain, 400.0));
        assert!((result.total.annual_pct.unwrap() - 4.0).abs() < 0.05);
    }

    #[test]
    fn a_change_in_net_worth_is_split_into_growth_income_and_saving() {
        let today = day("2027-01-01");
        // Held all year: 10 units that went from 100 to 130.
        let mut old = holding(
            "AAA",
            "Stocks",
            "ticker",
            130.0,
            vec![lot("l1", 10.0, Some("2024-01-01"), Some(800.0))],
        );
        old.distributions = vec![crate::valuation::Distribution {
            date: "2026-06-01".into(),
            amount: 40.0,
            kind: String::new(),
            note: String::new(),
        }];
        // Bought during the year for 500, now worth 450.
        let new = holding(
            "BBB",
            "Stocks",
            "ticker",
            45.0,
            vec![lot("l2", 10.0, Some("2026-07-01"), Some(500.0))],
        );
        // A bank balance that went from 2,000 to 2,600.
        let bank = holding(
            "Bank",
            "Cash",
            "manual",
            2600.0,
            vec![lot("l3", 1.0, None, None)],
        );
        let mut portfolio = view(vec![old, new, bank]);
        portfolio.total.value = 1300.0 + 450.0 + 2600.0;
        let history = History {
            dates: vec!["2026-01-01".into(), "2026-09-01".into()],
            net_worth: vec![3000.0, 4000.0],
            unit_prices: vec![
                PriceSeries {
                    holding_id: "AAA".into(),
                    values: vec![Some(100.0), Some(120.0)],
                },
                PriceSeries {
                    holding_id: "Bank".into(),
                    values: vec![Some(2000.0), Some(2500.0)],
                },
            ],
            ..Default::default()
        };
        let year = change_sources(&portfolio, Some(&history), Some("2026-01-01"), today);
        assert_eq!(year.since.as_deref(), Some("2026-01-01"));
        assert!(close(year.start, 3000.0) && close(year.end, 4350.0));
        assert!(close(year.change, 1350.0));
        // +300 on what was held, -50 on what was bought.
        assert!(close(year.growth, 250.0));
        assert!(close(year.income, 40.0));
        // The rest: 500 of new money into BBB, 600 more in the bank, less
        // the 40 of income that is counted on its own.
        assert!(close(year.saved, 1060.0));

        // A day between two logged ones starts from the earlier one.
        let part = change_sources(&portfolio, Some(&history), Some("2026-10-15"), today);
        assert_eq!(part.since.as_deref(), Some("2026-09-01"));
        assert!(close(part.growth, 100.0));
        assert!(close(part.income, 0.0));
        assert!(close(part.saved, 350.0 - 100.0));

        // From nothing: value over cost, and all the income.
        let all = change_sources(&portfolio, Some(&history), None, today);
        assert_eq!(all.since, None);
        assert!(close(all.change, 4350.0));
        assert!(close(all.growth, 500.0 - 50.0));
        assert!(close(all.income, 40.0));
        assert!(close(all.saved, 4350.0 - 450.0 - 40.0));
    }

    #[test]
    fn groups_follow_the_cut_and_hidden_labels_are_dropped() {
        let today = day("2026-01-01");
        let mut first = lot("l1", 10.0, Some("2025-01-01"), Some(100.0));
        first.account = "Broker A".into();
        let mut second = lot("l2", 30.0, Some("2025-01-01"), Some(300.0));
        second.account = "Broker B".into();
        let stock = holding("AAA", "Stocks", "ticker", 11.0, vec![first, second]);
        let coin = holding(
            "BTC",
            "Crypto",
            "ticker",
            200.0,
            vec![lot("l3", 1.0, Some("2025-01-01"), Some(100.0))],
        );
        let portfolio = view(vec![stock, coin]);

        let by_account = PerformanceQuery {
            by: Cut::Account,
            ..query(None)
        };
        let result = performance(&portfolio, None, &by_account, today);
        let labels: Vec<(&str, f64)> = result
            .groups
            .iter()
            .map(|g| (g.label.as_str(), g.measure.value))
            .collect();
        assert_eq!(
            labels,
            vec![("Broker B", 330.0), ("", 200.0), ("Broker A", 110.0)]
        );
        assert!(!result.groups[1].holdings[0].income_likely);

        let without = PerformanceQuery {
            hidden: vec![HiddenLabel {
                cut: Cut::AssetType,
                label: "crypto".into(),
            }],
            ..query(None)
        };
        let result = performance(&portfolio, None, &without, today);
        assert!(close(result.total.value, 440.0));
        assert!(close(result.covered_pct.unwrap(), 100.0));
    }
}
