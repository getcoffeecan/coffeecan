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

use crate::closed::ClosedLot;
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
    /// The day the period ends, `YYYY-MM-DD`, for one that is over (last
    /// year). What is held is then counted at what it was worth that day,
    /// and nothing bought, paid or sold after it is counted. `None` ends
    /// today.
    #[serde(default)]
    #[cfg_attr(feature = "ffi", uniffi(default = None))]
    pub to: Option<String>,
    pub by: Cut,
    pub hidden: Vec<HiddenLabel>,
    /// Also count what was sold: each sold lot from the day it was bought
    /// to the day it was sold, its proceeds coming back that day.
    #[serde(default)]
    #[cfg_attr(feature = "ffi", uniffi(default = false))]
    pub with_sold: bool,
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
    /// What the lots sold among them fetched. Nothing unless what was sold
    /// is counted.
    #[serde(default)]
    pub proceeds: f64,
    /// What it is worth now, plus what was sold fetched, plus the income,
    /// less the money put in.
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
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
    /// For a lot that was sold: the day, `YYYY-MM-DD`, and what it fetched
    /// in the view currency. Its `value` is nothing.
    #[serde(default)]
    pub sold: Option<String>,
    #[serde(default)]
    pub proceeds: Option<f64>,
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
    /// Nothing of it is held in this group any more: every lot here was
    /// sold. `holding_id` is then the holding's where it is still held
    /// elsewhere, and empty where it is gone.
    #[serde(default)]
    pub sold: bool,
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
    /// The income counted up to each date, added up and not put back in:
    /// `value` plus this is what the holdings have come to with what they paid.
    #[serde(default)]
    pub income: Vec<f64>,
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
    /// Sold lots asked for and not counted, for want of a date or a cost.
    #[serde(default)]
    pub sold_left_out: u32,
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

/// A lot that was sold, with its amounts in the view currency.
struct Sold<'a> {
    lot: &'a ClosedLot,
    /// The holding it was sold from, where some of that is still held.
    holding: Option<&'a HoldingView>,
    bought: i64,
    sold: i64,
    cost: f64,
    proceeds: f64,
    /// What it paid while it was held.
    paid: Vec<Flow>,
    labels: [String; 7],
}

/// The sold lots of the view that can be measured, and how many cannot for
/// want of a date, a cost or an exchange rate.
fn sold_lots<'a>(view: &'a PortfolioView, hidden: &[HiddenLabel]) -> (Vec<Sold<'a>>, u32) {
    let mut measured = Vec::new();
    let mut left = 0;
    for lot in &view.closed {
        let holding = view
            .holdings
            .iter()
            .find(|h| !h.debt && h.key.trim().eq_ignore_ascii_case(lot.holding.trim()));
        let name = match holding {
            Some(holding) => display_name(holding),
            None if lot.name.trim().is_empty() => lot.holding.trim().to_string(),
            None => lot.name.trim().to_string(),
        };
        let labels = [
            lot.asset_type.trim().to_string(),
            lot.subtype.trim().to_string(),
            lot.theme.trim().to_string(),
            lot.account.trim().to_string(),
            lot.owner.trim().to_string(),
            lot.tax_treatment.trim().to_string(),
            name,
        ];
        if is_hidden(&labels, hidden) {
            continue;
        }
        let day = |text: Option<&str>| text.and_then(dates::parse_iso);
        let (Some(rate), Some(cost), Some(bought), Some(sold)) = (
            lot.to_view,
            lot.cost.filter(|c| *c > 0.0),
            day(lot.purchase_date.as_deref()),
            day(Some(&lot.sale_date)),
        ) else {
            left += 1;
            continue;
        };
        let paid = if lot.payments.is_empty() {
            // Only a total is known: it counts on the day of the sale.
            let whole = Flow {
                day: sold,
                amount: lot.income * rate,
            };
            Some(whole)
                .filter(|f| f.amount != 0.0)
                .into_iter()
                .collect()
        } else {
            lot.payments
                .iter()
                .filter_map(|p| {
                    Some(Flow {
                        day: dates::parse_iso(&p.date)?,
                        amount: p.amount * rate,
                    })
                })
                .collect()
        };
        measured.push(Sold {
            lot,
            holding,
            bought,
            sold,
            cost: cost * rate,
            proceeds: lot.proceeds * rate,
            paid,
            labels,
        });
    }
    (measured, left)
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
        sold: None,
        proceeds: None,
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
    until: Option<i64>,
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
            // A fee holds nothing, and is still money that went in.
            if quantity == 0.0 && !(lot.fee && holding.quantity != 0.0) {
                continue;
            }
            // Bought when the period was over: it is no part of it.
            let bought_on = lot.purchase_date.as_deref().and_then(dates::parse_iso);
            if until
                .zip(bought_on)
                .is_some_and(|(end, bought)| bought >= end)
            {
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
    /// The names of the accounts a payment can be recorded for, in lower case.
    accounts: std::collections::HashSet<String>,
}

impl<'a> Prices<'a> {
    fn new(history: Option<&'a History>, view: &PortfolioView) -> Self {
        let accounts = crate::valuation::account_names(view);
        let Some(history) = history else {
            return Prices {
                days: Vec::new(),
                series: HashMap::new(),
                income: HashMap::new(),
                accounts,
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
            accounts,
        }
    }

    /// What a lot was worth on `day`, in the view currency at today's rate:
    /// the last price logged on or before the day. A lot with no price that
    /// far back counts at what it cost.
    fn worth(&self, stake: &Stake, day: i64) -> f64 {
        // A fee holds nothing: once paid, it is behind the holding.
        if stake.quantity == 0.0 {
            return 0.0;
        }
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
    /// What a sold lot was worth on `day`, while it was held: by the price
    /// logged for its holding where that is still held, and otherwise at
    /// what it cost.
    fn worth_sold(&self, lot: &Sold, day: i64) -> f64 {
        let price = lot.holding.and_then(|holding| {
            let values = self.series.get(holding.id.as_str())?;
            let upto = self.days.partition_point(|d| *d <= day);
            let price = values[..upto].iter().rev().find_map(|p| *p)?;
            Some(lot.lot.quantity * price * today_rate(holding)?)
        });
        price.unwrap_or(lot.cost)
    }

    /// Whether a price was logged for the lot's holding on or before `day`.
    fn priced_by(&self, stake: &Stake, day: i64) -> bool {
        self.series
            .get(stake.holding.id.as_str())
            .is_some_and(|values| {
                let upto = self.days.partition_point(|d| *d <= day);
                values[..upto].iter().any(|p| p.is_some())
            })
    }

    /// What a lot earned from `start` to `today`, as money coming back: over
    /// each stretch between two logged days, a year's income at the first
    /// day's rate for the part of a year the stretch is, paid at its end.
    fn income_flows(&self, stake: &Stake, start: i64, today: i64) -> Vec<Flow> {
        // What was recorded as received replaces the estimate altogether.
        if !stake.holding.distributions.is_empty() {
            return recorded_flows(stake, &self.accounts, start, today);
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
    /// holdings measured. Over a period, the first such day in it: income
    /// from before the period began is no part of what is counted.
    fn income_since(&self, stakes: &[Stake], from: Option<i64>) -> Option<i64> {
        stakes
            .iter()
            .filter_map(|s| {
                if s.holding.distributions.is_empty() {
                    let rates = self.income.get(s.holding.id.as_str())?;
                    let index = rates.iter().position(|r| r.is_some())?;
                    let logged = self.days.get(index).copied()?;
                    Some(from.map_or(logged, |start| logged.max(start)))
                } else {
                    s.holding
                        .distributions
                        .iter()
                        .filter_map(|paid| dates::parse_iso(&paid.date))
                        .filter(|day| from.is_none_or(|start| *day > start))
                        .min()
                }
            })
            .min()
    }
}

/// A lot's part of the payments recorded for its holding after `start`, up
/// to `today`. A payment recorded for an account is shared between the lots
/// held in that account on its day, by quantity, and is no part of a lot
/// held elsewhere; one recorded for no account is shared between all the
/// lots held that day. A lot with no purchase date counts as held all along.
fn recorded_flows(
    stake: &Stake,
    accounts: &std::collections::HashSet<String>,
    start: i64,
    today: i64,
) -> Vec<Flow> {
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
        let account = crate::valuation::paid_to(paid, accounts);
        let within = |name: &str| {
            account
                .as_deref()
                .is_none_or(|a| name.trim().to_lowercase() == a)
        };
        if !within(&stake.lot.account) {
            continue;
        }
        // Those held that day: the lots still here, and what has been
        // sold since.
        let day_of = |text: Option<&str>| text.and_then(dates::parse_iso);
        let lots: Vec<(f64, Option<i64>)> = stake
            .holding
            .lots
            .iter()
            .filter(|lot| within(&lot.account))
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
            .filter(|part| within(&part.account))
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

/// `today` is the day the period ends: today, or the last day of a period
/// that is over, when each stake's value is what it was worth that day.
fn measure(
    stakes: &[&Stake],
    sold: &[&Sold],
    prices: &Prices,
    from: Option<i64>,
    today: i64,
) -> Measure {
    let mut flows = Vec::with_capacity(stakes.len() * 2);
    let mut money_in = 0.0;
    let mut value = 0.0;
    // What was sold after the period ended, at what it was worth as it ended.
    let mut held_then = 0.0;
    let mut income = 0.0;
    let mut proceeds = 0.0;
    let mut since: Option<i64> = None;
    // The last day anything among them was held.
    let mut last = (!stakes.is_empty()).then_some(today);
    let mut counted = stakes.len();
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
    for lot in sold {
        // Sold before the period began: it is no part of it.
        if from.is_some_and(|start| lot.sold <= start) {
            continue;
        }
        let (day, amount) = match from {
            Some(start) if lot.bought <= start => (start, prices.worth_sold(lot, start)),
            _ => (lot.bought, lot.cost),
        };
        flows.push(Flow {
            day,
            amount: -amount,
        });
        money_in += amount;
        since = Some(since.map_or(day, |s| s.min(day)));
        for paid in lot
            .paid
            .iter()
            .filter(|p| (p.day > day || from.is_none()) && p.day <= today)
        {
            income += paid.amount;
            flows.push(*paid);
        }
        if lot.sold > today {
            // Still held as the period ended: it stands at its worth then.
            let worth = prices.worth_sold(lot, today);
            flows.push(Flow {
                day: today,
                amount: worth,
            });
            held_then += worth;
            last = Some(today);
        } else {
            // What it fetched comes back on the day it was sold.
            flows.push(Flow {
                day: lot.sold,
                amount: lot.proceeds,
            });
            proceeds += lot.proceeds;
            last = Some(last.map_or(lot.sold, |l| l.max(lot.sold)));
        }
        counted += 1;
    }
    if !stakes.is_empty() {
        flows.push(Flow {
            day: today,
            amount: value,
        });
    }
    let value = value + held_then;
    let days = since
        .zip(last)
        .map_or(0, |(since, last)| (last - since).max(0));
    let rate = if counted == 0 { None } else { xirr(&flows) };
    let gain = value + proceeds + income - money_in;
    Measure {
        money_in,
        value,
        income,
        proceeds,
        gain,
        simple_pct: (money_in > 0.0).then(|| gain / money_in * 100.0),
        annual_pct: rate.map(|r| r * 100.0),
        period_pct: rate.map(|r| ((1.0 + r).powf(days as f64 / 365.0) - 1.0) * 100.0),
        since: since.map(dates::iso),
        days: days as u32,
        lots: counted as u32,
    }
}

/// `sold` are the lots sold that are counted: while held they stand at what
/// they were worth, and from the day of the sale at what they fetched, so
/// that a sale is no fall in the line.
fn chart(
    stakes: &[Stake],
    sold: &[Sold],
    prices: &Prices,
    from: Option<i64>,
    today: i64,
) -> PerformanceChart {
    let Some(first) = stakes
        .iter()
        .map(|s| s.bought)
        .chain(sold.iter().map(|s| s.bought))
        .min()
    else {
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
    // What each lot paid over the stretch it is measured, as `measure` counts it.
    let paid: Vec<Flow> = stakes
        .iter()
        .flat_map(|stake| {
            let begins = match from {
                Some(start) if stake.bought <= start => start,
                _ => stake.bought,
            };
            prices.income_flows(stake, begins, today)
        })
        .chain(sold.iter().flat_map(|lot| {
            let begins = match from {
                Some(start) if lot.bought <= start => start,
                _ => lot.bought,
            };
            lot.paid
                .iter()
                .filter(move |p| (p.day > begins || from.is_none()) && p.day <= today)
                .copied()
        }))
        .collect();
    let income_by =
        |day: i64| -> f64 { paid.iter().filter(|f| f.day <= day).map(|f| f.amount).sum() };
    // What a lot counts as put in: its worth as the period began, or its cost.
    let put_in = |stake: &Stake| match from {
        Some(start) if stake.bought <= start => prices.worth(stake, start),
        _ => stake.cost,
    };
    let sold_put_in = |lot: &Sold| match from {
        Some(start) if lot.bought <= start => prices.worth_sold(lot, start),
        _ => lot.cost,
    };
    let mut chart = PerformanceChart::default();
    for day in days {
        let (mut value, mut money_in) = (0.0, 0.0);
        for stake in stakes.iter().filter(|s| s.bought <= day) {
            value += prices.worth(stake, day);
            money_in += put_in(stake);
        }
        for lot in sold.iter().filter(|s| s.bought <= day) {
            value += if day < lot.sold {
                prices.worth_sold(lot, day)
            } else {
                lot.proceeds
            };
            money_in += sold_put_in(lot);
        }
        chart.dates.push(dates::iso(day));
        chart.value.push(value);
        chart.money_in.push(money_in);
        chart.income.push(income_by(day));
    }
    // Today, at today's prices.
    chart.income.push(income_by(today));
    chart.dates.push(dates::iso(today));
    chart.value.push(
        stakes.iter().map(|s| s.value).sum::<f64>()
            + sold
                .iter()
                .map(|s| {
                    if s.sold > today {
                        prices.worth_sold(s, today)
                    } else {
                        s.proceeds
                    }
                })
                .sum::<f64>(),
    );
    chart
        .money_in
        .push(stakes.iter().map(put_in).sum::<f64>() + sold.iter().map(sold_put_in).sum::<f64>());
    chart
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
    // A period that is over ends on `until`; every other ends today.
    let now = today;
    let until = query
        .to
        .as_deref()
        .and_then(dates::parse_iso)
        .filter(|day| *day < now);
    let today = until.unwrap_or(now);
    let (mut stakes, skipped, mut left_out, assets) = stakes(view, &query.hidden, until);
    let prices = Prices::new(history, view);
    let from = query
        .from
        .as_deref()
        .and_then(dates::parse_iso)
        .filter(|day| *day < today);
    if let Some(end) = until {
        // Each lot at what it was worth as the period ended. One with no
        // price logged by then cannot be placed, and is left out.
        let mut kept = Vec::with_capacity(stakes.len());
        for mut stake in stakes {
            if stake.quantity != 0.0 && !prices.priced_by(&stake, end) {
                match left_out
                    .iter_mut()
                    .find(|l| l.holding_id == stake.holding.id && l.reason == "no_history")
                {
                    Some(entry) => entry.value = entry.value.map(|v| v + stake.value),
                    None => left_out.push(LeftOut {
                        holding_id: stake.holding.id.clone(),
                        name: display_name(stake.holding),
                        value: Some(stake.value),
                        reason: "no_history".to_string(),
                    }),
                }
                continue;
            }
            stake.value = prices.worth(&stake, end);
            kept.push(stake);
        }
        stakes = kept;
    }

    // What was sold, when it is asked for: not what was sold before the
    // period began, which is no part of it.
    let (sold, sold_left_out) = if query.with_sold {
        let (mut lots, left) = sold_lots(view, &query.hidden);
        lots.retain(|lot| from.is_none_or(|start| lot.sold > start));
        lots.retain(|lot| until.is_none_or(|end| lot.bought < end));
        (lots, left)
    } else {
        (Vec::new(), 0)
    };

    type Members<'a, 'b> = (Vec<&'b Stake<'a>>, Vec<&'b Sold<'a>>);
    let mut by_label: BTreeMap<&str, Members> = BTreeMap::new();
    for stake in &stakes {
        by_label
            .entry(stake.label(query.by))
            .or_default()
            .0
            .push(stake);
    }
    for lot in &sold {
        by_label
            .entry(lot.labels[query.by as usize].as_str())
            .or_default()
            .1
            .push(lot);
    }
    let mut groups: Vec<PerformanceGroup> = by_label
        .into_iter()
        .map(|(label, (members, gone))| {
            // A row for each holding: what is held of it, and what was sold
            // of it. What was sold of a holding that is gone has a row of
            // its own, by its symbol.
            let mut by_holding: BTreeMap<String, Members> = BTreeMap::new();
            for stake in &members {
                by_holding
                    .entry(stake.holding.id.clone())
                    .or_default()
                    .0
                    .push(stake);
            }
            for lot in &gone {
                let key = match lot.holding {
                    Some(holding) => holding.id.clone(),
                    None => format!("sold:{}", lot.lot.holding.trim().to_lowercase()),
                };
                by_holding.entry(key).or_default().1.push(lot);
            }
            let mut holdings: Vec<PerformanceRow> = by_holding
                .into_values()
                .map(|(lots, gone)| {
                    let holding = lots
                        .first()
                        .map(|s| s.holding)
                        .or(gone.first().and_then(|s| s.holding));
                    let mut rows: Vec<PerformanceLot> = lots
                        .iter()
                        .map(|stake| {
                            let one = measure(&[stake], &[], &prices, from, today);
                            lot_row(stake.holding, stake.lot, stake.value, Some(one), None)
                        })
                        .chain(
                            skipped
                                .iter()
                                .filter(|s| {
                                    lots.first().is_some_and(|l| l.holding.id == s.holding.id)
                                        && s.labels[query.by as usize] == label
                                })
                                .map(|s| lot_row(s.holding, s.lot, s.value, None, Some(s.reason))),
                        )
                        .chain(gone.iter().map(|lot| PerformanceLot {
                            bought: Some(dates::iso(lot.bought)),
                            quantity: lot.lot.quantity,
                            currency: lot.lot.currency.clone(),
                            note: lot.lot.note.trim().to_string(),
                            account: lot.lot.account.trim().to_string(),
                            owner: lot.lot.owner.trim().to_string(),
                            measure: Some(measure(&[], &[lot], &prices, from, today)),
                            // Sold after the period ended: held, as far as it goes.
                            value: if lot.sold > today {
                                prices.worth_sold(lot, today)
                            } else {
                                0.0
                            },
                            sold: (lot.sold <= today).then(|| dates::iso(lot.sold)),
                            proceeds: (lot.sold <= today).then_some(lot.proceeds),
                            ..Default::default()
                        }))
                        .collect();
                    // Oldest first; a lot with no date goes last.
                    rows.sort_by(|a, b| {
                        (a.bought.is_none(), &a.bought).cmp(&(b.bought.is_none(), &b.bought))
                    });
                    let measured = measure(&lots, &gone, &prices, from, today);
                    let name = match (lots.first(), gone.first()) {
                        (Some(stake), _) => stake.label(Cut::Holding),
                        (None, Some(lot)) => lot.labels[Cut::Holding as usize].as_str(),
                        (None, None) => "",
                    };
                    PerformanceRow {
                        holding_id: holding.map(|h| h.id.clone()).unwrap_or_default(),
                        name: name.to_string(),
                        income_likely: !lots.is_empty()
                            && holding.is_some_and(income_likely)
                            && measured.income == 0.0,
                        measure: measured,
                        lots: rows,
                        sold: lots.is_empty() && gone.iter().all(|lot| lot.sold <= today),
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
                measure: measure(&members, &gone, &prices, from, today),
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
    let all_sold: Vec<&Sold> = sold.iter().collect();
    let total = measure(&all, &all_sold, &prices, from, today);
    Performance {
        covered_pct: match until {
            // Of what was held as the period ended, as far as it is known:
            // what is measured, and what is left out at its value today.
            Some(_) => {
                let rest: f64 = left_out.iter().filter_map(|l| l.value).sum();
                (total.value + rest > 0.0).then(|| total.value / (total.value + rest) * 100.0)
            }
            None => (assets > 0.0).then(|| total.value / assets * 100.0),
        },
        income_likely: groups
            .iter()
            .any(|g| g.holdings.iter().any(|h| h.income_likely)),
        income_since: prices
            .income_since(&stakes, from)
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
        chart: chart(&stakes, &sold, &prices, from, today),
        total,
        groups,
        left_out,
        sold_left_out,
    }
}

/// The gain over the week, the month, this year and the year to `today`,
/// for the Overview: what the assets in `view` gained, not how much net
/// worth changed. Money put in during a period is no gain: a lot bought in
/// it counts from what was paid, and one held when it began from what it was
/// worth then. The figures are those of [`performance`] over the same days.
///
/// A period is `None` when something held as it began has no price that far
/// back: its gain since it was bought would be counted as the period's.
pub fn gains(view: &PortfolioView, history: Option<&History>, today: i64) -> crate::history::Recap {
    let (stakes, _, _, _) = stakes(view, &[], None);
    let prices = Prices::new(history, view);
    let all: Vec<&Stake> = stakes.iter().collect();
    let over = |start: i64| -> Option<crate::history::Change> {
        if all.is_empty() || start >= today {
            return None;
        }
        let known = all
            .iter()
            .filter(|stake| stake.bought <= start && stake.quantity != 0.0)
            .all(|stake| prices.priced_by(stake, start));
        if !known {
            return None;
        }
        let found = measure(&all, &[], &prices, Some(start), today);
        Some(crate::history::Change {
            since: dates::iso(start),
            amount: found.gain,
            pct: found.period_pct.or(found.simple_pct),
        })
    };
    crate::history::Recap {
        week: over(today - 7),
        month: over(dates::months_before(today, 1)),
        year_to_date: over(dates::start_of_year(today)),
        year: over(dates::months_before(today, 12)),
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
            planned: false,
            fee: false,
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
            notes: String::new(),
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
            off_plan: None,
            scheduled: Vec::new(),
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
            to: None,
            by: Cut::AssetType,
            hidden: Vec::new(),
            with_sold: false,
        }
    }

    fn sold(
        key: &str,
        bought: Option<&str>,
        cost: Option<f64>,
        on: &str,
        proceeds: f64,
    ) -> ClosedLot {
        ClosedLot {
            holding: key.into(),
            name: key.into(),
            asset_type: "Stocks".into(),
            theme: "Basket".into(),
            quantity: 10.0,
            purchase_date: bought.map(str::to_string),
            cost,
            sale_date: on.into(),
            proceeds,
            currency: "USD".into(),
            to_view: Some(1.0),
            ..Default::default()
        }
    }

    #[test]
    fn what_was_sold_counts_only_when_asked_for_from_purchase_to_sale() {
        let today = day("2026-01-01");
        let mut stock = holding(
            "AAA",
            "Stocks",
            "ticker",
            15.0,
            vec![lot("l1", 10.0, Some("2024-01-01"), Some(100.0))],
        );
        stock.theme = "Basket".into();
        let mut portfolio = view(vec![stock]);
        // Another stock of the basket, bought the same day and sold a year
        // later for twice what it cost, with 20 of income on the way.
        let mut gone = sold("BBB", Some("2024-01-01"), Some(100.0), "2025-01-01", 200.0);
        gone.income = 20.0;
        gone.payments = vec![crate::closed::ClosedPayment {
            date: "2024-07-01".into(),
            amount: 20.0,
        }];
        // And one that cannot be measured.
        portfolio.closed = vec![gone, sold("CCC", None, Some(50.0), "2025-03-01", 60.0)];

        let without = performance(&portfolio, None, &query(None), today);
        assert!(close(without.total.money_in, 100.0));
        assert!(close(without.total.gain, 50.0));
        assert_eq!(without.sold_left_out, 0);

        let with = PerformanceQuery {
            by: Cut::Theme,
            with_sold: true,
            ..query(None)
        };
        let result = performance(&portfolio, None, &with, today);
        assert!(close(result.total.money_in, 200.0));
        assert!(close(result.total.value, 150.0));
        assert!(close(result.total.proceeds, 200.0));
        assert!(close(result.total.income, 20.0));
        assert!(close(result.total.gain, 170.0));
        assert!(close(result.total.simple_pct.unwrap(), 85.0));
        assert_eq!(result.total.lots, 2);
        assert_eq!(result.sold_left_out, 1);
        // One group, the basket, with the stock held and the one sold.
        assert_eq!(result.groups.len(), 1);
        let rows = &result.groups[0].holdings;
        assert_eq!(rows.len(), 2);
        assert!(!rows[0].sold);
        assert_eq!(rows[1].name, "BBB");
        assert!(rows[1].sold);
        assert_eq!(rows[1].holding_id, "");
        assert_eq!(rows[1].lots[0].sold.as_deref(), Some("2025-01-01"));
        // The sold one is measured to the day of its sale: twice the money
        // and the income in 366 days is a little over 120% a year.
        let one = &rows[1].measure;
        assert_eq!(one.days, 366);
        assert!(close(one.gain, 120.0));
        assert!((one.annual_pct.unwrap() - 125.0).abs() < 8.0);
        // The chart ends on what is held and what the sale fetched.
        assert!(close(*result.chart.value.last().unwrap(), 350.0));
        assert!(close(*result.chart.money_in.last().unwrap(), 200.0));
    }

    #[test]
    fn what_was_sold_before_a_period_began_is_no_part_of_it() {
        let today = day("2026-01-01");
        let stock = holding(
            "AAA",
            "Stocks",
            "ticker",
            15.0,
            vec![lot("l1", 10.0, Some("2025-09-01"), Some(100.0))],
        );
        let mut portfolio = view(vec![stock]);
        portfolio.closed = vec![
            sold("BBB", Some("2024-01-01"), Some(100.0), "2025-01-01", 200.0),
            // Sold from the holding still held, within the period.
            sold("AAA", Some("2025-09-01"), Some(100.0), "2025-12-01", 130.0),
        ];
        let with = PerformanceQuery {
            with_sold: true,
            ..query(Some("2025-06-01"))
        };
        let result = performance(&portfolio, None, &with, today);
        assert!(close(result.total.money_in, 200.0));
        assert!(close(result.total.proceeds, 130.0));
        assert!(close(result.total.gain, 80.0));
        // What was sold of a holding still held is on that holding's row.
        let rows = &result.groups[0].holdings;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].holding_id, "AAA");
        assert!(!rows[0].sold);
        assert_eq!(rows[0].lots.len(), 2);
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
    fn a_fee_on_top_of_the_price_is_money_in_that_holds_nothing() {
        let today = day("2026-01-01");
        let mut fee = lot("l2", 0.0, Some("2025-01-01"), Some(40_000.0));
        fee.fee = true;
        // A fifth of the flat is paid for, and it is worth 250,000.
        let flat = holding(
            "Flat",
            "Real estate",
            "manual",
            1_250_000.0,
            vec![lot("l1", 0.2, Some("2025-01-01"), Some(200_000.0)), fee],
        );
        let result = performance(&view(vec![flat.clone()]), None, &query(None), today);
        assert!(close(result.total.money_in, 240_000.0));
        assert!(close(result.total.value, 250_000.0));
        assert!(close(result.total.gain, 10_000.0));
        // 240,000 in, 250,000 a year later.
        assert!((result.total.annual_pct.unwrap() - 100.0 / 24.0).abs() < 0.05);

        // Over a period that starts after it was paid, the fee is behind it.
        let later = performance(&view(vec![flat]), None, &query(Some("2025-07-01")), today);
        assert!(close(later.total.value, 250_000.0));
        assert!(later.total.money_in < 240_000.0 - 39_999.0);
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
    fn money_put_in_during_a_period_is_not_a_gain() {
        let today = day("2026-07-01");
        let stock = holding(
            "AAA",
            "Stocks",
            "ticker",
            15.0,
            vec![
                lot("l1", 10.0, Some("2020-01-01"), Some(50.0)),
                // Bought this year for 140: net worth rose by it, the gain did not.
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
        let found = gains(&view(vec![stock.clone()]), Some(&history), today);
        // This year: 30 on what was held (120 to 150), 10 on what was bought.
        let year_to_date = found.year_to_date.unwrap();
        assert_eq!(year_to_date.since, "2026-01-01");
        assert!(close(year_to_date.amount, 40.0));
        let pct = year_to_date.pct.unwrap();
        assert!(pct > 15.0 && pct < 25.0, "{pct}");
        // The week and the month: both lots from 14 each to 15.
        assert!(close(found.week.unwrap().amount, 20.0));
        assert!(close(found.month.unwrap().amount, 20.0));
        // A year back there is no price for what was held then.
        assert_eq!(found.year, None);
        // Nor any at all without a history.
        assert_eq!(gains(&view(vec![stock]), None, today).week, None);

        // Everything bought within the period: it is all measured from cost.
        let new = holding(
            "BBB",
            "Stocks",
            "ticker",
            15.0,
            vec![lot("l3", 10.0, Some("2026-04-01"), Some(140.0))],
        );
        let found = gains(&view(vec![new]), None, today);
        assert!(close(found.year.unwrap().amount, 10.0));
        assert_eq!(found.week, None);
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
    fn a_period_that_is_over_ends_at_what_was_held_and_worth_then() {
        let today = day("2026-07-01");
        let stock = holding(
            "AAA",
            "Stocks",
            "ticker",
            15.0,
            vec![
                // Held all of last year: 100 as it began, 120 as it ended.
                lot("l1", 10.0, Some("2020-01-01"), Some(50.0)),
                // Bought during it: in at its cost, 120 as it ended.
                lot("l2", 10.0, Some("2025-04-01"), Some(110.0)),
                // Bought since: no part of it.
                lot("l3", 10.0, Some("2026-02-01"), Some(140.0)),
            ],
        );
        // Nothing was logged for this one until this year: it cannot be placed.
        let late = holding(
            "BBB",
            "Stocks",
            "ticker",
            20.0,
            vec![lot("b1", 5.0, Some("2024-01-01"), Some(60.0))],
        );
        let history = History {
            dates: vec![
                "2024-12-31".into(),
                "2025-06-30".into(),
                "2025-12-31".into(),
                "2026-03-31".into(),
            ],
            unit_prices: vec![
                PriceSeries {
                    holding_id: "AAA".into(),
                    values: vec![Some(10.0), Some(11.0), Some(12.0), Some(14.0)],
                },
                PriceSeries {
                    holding_id: "BBB".into(),
                    values: vec![None, None, None, Some(19.0)],
                },
            ],
            ..Default::default()
        };
        let last_year = PerformanceQuery {
            to: Some("2026-01-01".into()),
            ..query(Some("2025-01-01"))
        };
        let mut portfolio = view(vec![stock, late]);
        let result = performance(&portfolio, Some(&history), &last_year, today);
        assert!(close(result.total.money_in, 100.0 + 110.0));
        assert!(close(result.total.value, 240.0));
        assert!(close(result.total.gain, 30.0));
        assert_eq!(result.total.since.as_deref(), Some("2025-01-01"));
        assert_eq!(result.total.days, 365);
        assert_eq!(result.total.lots, 2);
        // The line stops where the period does.
        assert_eq!(
            result.chart.dates,
            vec!["2025-01-01", "2025-06-30", "2025-12-31", "2026-01-01"]
        );
        assert!(close(result.chart.value[0], 100.0));
        assert!(close(result.chart.value[1], 220.0));
        assert!(close(result.chart.value[3], 240.0));
        // What had no price by then is named, and the cover says so.
        assert_eq!(result.left_out.len(), 1);
        assert_eq!(
            (
                result.left_out[0].name.as_str(),
                result.left_out[0].reason.as_str()
            ),
            ("BBB", "no_history")
        );
        assert!(close(result.covered_pct.unwrap(), 240.0 / 340.0 * 100.0));
        // The same days ending today are another matter: all three lots, at today's price.
        let open = performance(
            &portfolio,
            Some(&history),
            &query(Some("2025-01-01")),
            today,
        );
        assert_eq!(open.total.lots, 4);
        assert!(close(open.total.value, 450.0 + 100.0));

        // Sold since the period ended: it was held all through it, and ended it at its worth.
        // Sold during it: what it fetched came back that day.
        portfolio.closed = vec![
            sold("AAA", Some("2024-06-01"), Some(80.0), "2026-03-01", 135.0),
            sold("AAA", Some("2023-06-01"), Some(70.0), "2025-09-01", 115.0),
        ];
        let with_sold = PerformanceQuery {
            with_sold: true,
            ..last_year.clone()
        };
        let result = performance(&portfolio, Some(&history), &with_sold, today);
        assert!(close(result.total.money_in, 210.0 + 100.0 + 100.0));
        assert!(close(result.total.value, 240.0 + 120.0));
        assert!(close(result.total.proceeds, 115.0));
        assert!(close(result.total.gain, 30.0 + 20.0 + 15.0));
        let row = &result.groups[0].holdings[0];
        assert!(!row.sold);
        let held_then = row
            .lots
            .iter()
            .find(|l| l.bought.as_deref() == Some("2024-06-01"))
            .unwrap();
        assert_eq!(
            (held_then.sold.as_deref(), held_then.proceeds),
            (None, None)
        );
        assert!(close(held_then.value, 120.0));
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
        // Over a period that begins later, income is counted from its start.
        let later = performance(
            &view(vec![stock.clone()]),
            Some(&history),
            &query(Some("2026-10-01")),
            today,
        );
        assert_eq!(later.income_since.as_deref(), Some("2026-10-01"));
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
        // The chart adds it up as it came: none by the logged day in January
        // 2026 (after the first purchase), all of it by today.
        assert_eq!(result.chart.income.len(), result.chart.dates.len());
        assert!(close(result.chart.income[1], 0.0));
        assert!(close(*result.chart.income.last().unwrap(), 140.0));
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
    fn what_a_fund_paid_goes_with_the_part_since_sold() {
        let today = day("2027-01-01");
        // 10,000 shares bought a year ago; all but 62 sold in December.
        let mut fund = holding(
            "SNSXX",
            "Cash",
            "manual",
            1.0,
            vec![lot("l1", 62.0, Some("2026-01-01"), Some(62.0))],
        );
        fund.sold = vec![crate::valuation::SoldPart {
            account: String::new(),
            quantity: 9_938.0,
            bought: Some("2026-01-01".into()),
            sold: "2026-12-01".into(),
        }];
        fund.distributions = vec![crate::valuation::Distribution {
            date: "2026-06-30".into(),
            amount: 400.0,
            kind: "interest".into(),
            note: String::new(),
        }];
        let result = performance(&view(vec![fund]), None, &query(None), today);
        // What is left gets its 62 parts in 10,000 of the payment.
        assert!(close(result.total.income, 400.0 * 62.0 / 10_000.0));
        assert!(result.total.simple_pct.unwrap() < 5.0);
    }

    #[test]
    fn a_payment_recorded_for_an_account_goes_to_that_account_only() {
        let today = day("2027-01-01");
        // A little of a fund in one account all year; a lot of it in
        // another, bought in September and since sold. Before September
        // the second account held more that is no longer written down.
        let mut small = lot("l1", 60.0, Some("2026-01-01"), Some(60.0));
        small.account = "Pension".into();
        let mut fund = holding("SNSXX", "Cash", "manual", 1.0, vec![small]);
        fund.sold = vec![crate::valuation::SoldPart {
            account: "Brokerage".into(),
            quantity: 100_000.0,
            bought: Some("2026-09-01".into()),
            sold: "2026-12-01".into(),
        }];
        let paid = |date: &str, amount: f64, account: &str| crate::valuation::Distribution {
            date: date.into(),
            amount,
            kind: "interest".into(),
            note: account.into(),
        };
        fund.distributions = vec![
            // The brokerage's, from before anything written down was held
            // there: it is no lot's.
            paid("2026-06-30", 300.0, "brokerage"),
            // The brokerage's, while the part since sold was held.
            paid("2026-10-31", 350.0, "Brokerage"),
            paid("2026-10-31", 0.2, "Pension"),
            // For no account, and for words that name none: shared by all
            // held that day.
            paid("2026-11-30", 1000.6, ""),
            paid("2026-11-30", 1000.6, "paid late"),
        ];
        let result = performance(&view(vec![fund.clone()]), None, &query(None), today);
        let shared = 2.0 * 1000.6 * 60.0 / 100_060.0;
        assert!(close(result.total.income, 0.2 + shared));
        assert!(result.total.simple_pct.unwrap() < 5.0);

        // With what was sold counted, the sold part brings what its row says
        // it was paid, and the payment from before it is still nobody's.
        let mut portfolio = view(vec![fund]);
        let mut gone = sold(
            "SNSXX",
            Some("2026-09-01"),
            Some(100_000.0),
            "2026-12-01",
            100_000.0,
        );
        gone.quantity = 100_000.0;
        gone.account = "Brokerage".into();
        gone.income = 350.0;
        gone.payments = vec![crate::closed::ClosedPayment {
            date: "2026-10-31".into(),
            amount: 350.0,
        }];
        portfolio.closed = vec![gone];
        let with_sold = PerformanceQuery {
            with_sold: true,
            ..query(None)
        };
        let result = performance(&portfolio, None, &with_sold, today);
        assert!(close(result.total.income, 0.2 + shared + 350.0));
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
