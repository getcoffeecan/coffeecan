//! What the holdings are expected to pay, month by month.
//!
//! A forecast from what the sheet says today: balances, rates, dividends and
//! exchange rates as they are now, before tax, with nothing reinvested.
//! Each holding pays by the first of these that applies:
//!
//! 1. A bond: its coupons, in the months counted back from the day it
//!    matures, and in that month what it pays over its cost.
//! 2. A monthly income, such as rent: that amount every month.
//! 3. A dividend per share: the year's amount on every share, split
//!    between the months paid.
//! 4. A yield: that percent of today's value over a year, split the same
//!    way.
//!
//! Payments recorded as received come before what was entered (Isaac,
//! 2026-12-23). A month with one shows it, this month included. And for a
//! dividend or a yield the last twelve months of them are the forecast,
//! month for month and share for share, in place of an even split: with a
//! year of them the amount entered is not used at all; with less, the months
//! with nothing recorded share what is left of the amount entered.
//!
//! Any other holding is listed as missing, since anything owned may pay
//! something, unless its yield is set to zero: that says it pays nothing.
//! Gold is the one exception and is never asked about.
//!
//! Debts are left out: interest paid is a cost, not income turned negative.

use crate::dates;
use crate::performance::{self, Cut, HiddenLabel};
use crate::valuation::{Distribution, HoldingView, LotView, PortfolioView};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct IncomeQuery {
    /// The first month shown, `YYYY-MM`. `None` starts with this month.
    pub start: Option<String>,
    /// How many months to show.
    pub months: u32,
    pub by: Cut,
    pub hidden: Vec<HiddenLabel>,
    /// Assume that the principal of a matured bond, bill or deposit (what
    /// was paid for it, not the gain) goes on earning at the rate it had,
    /// month by month.
    pub reinvest: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct IncomeRow {
    pub holding_id: String,
    pub name: String,
    /// `coupon`, `maturity`, `rent`, `income`, `dividend`, `interest` or
    /// `yield`; `recorded` for a holding with payments received and nothing
    /// to forecast from.
    pub source: String,
    /// Worked out from a yield on a quoted holding, so the amounts and the
    /// months are a guess.
    pub estimated: bool,
    /// The months ahead follow the payments recorded over the last twelve
    /// months, not an even split of the amount entered.
    #[serde(default)]
    pub from_recorded: bool,
    /// One amount per month shown, in the view currency.
    pub amounts: Vec<f64>,
    pub total: f64,
    /// The place in `amounts` of the month the holding matures, if shown.
    pub matures: Option<u32>,
    /// What comes back that month besides the income.
    pub principal: f64,
    /// The place in `amounts` from which the amounts are a guess: what the
    /// money paid out at maturity would earn if put to work again.
    pub reinvested_from: Option<u32>,
    /// The yearly rate assumed for that, as a percent.
    pub reinvest_pct: Option<f64>,
    /// This month's amount is what was recorded as received, not a forecast.
    #[serde(default)]
    pub received_now: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct IncomeGroup {
    /// Empty for lots that have no label.
    pub label: String,
    pub amounts: Vec<f64>,
    pub total: f64,
    /// Largest total first.
    pub holdings: Vec<IncomeRow>,
}

/// A holding with nothing entered to say what it pays, or that it pays nothing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct IncomeMissing {
    pub holding_id: String,
    pub name: String,
    pub value: Option<f64>,
    /// What is wanting: `rate` for cash, such as a bank account or a money
    /// market fund, or `payout` for a yield or dividend on anything else.
    pub wanting: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Income {
    /// The months shown, `YYYY-MM`.
    pub months: Vec<String>,
    /// The place in `months` of the month today is in, if shown.
    pub this_month: Option<u32>,
    pub amounts: Vec<f64>,
    /// Of `amounts`, what was recorded as received: all of a month behind
    /// us, and of this month what has come in.
    #[serde(default)]
    pub received: Vec<f64>,
    pub total: f64,
    /// Largest total first.
    pub groups: Vec<IncomeGroup>,
    pub missing: Vec<IncomeMissing>,
    /// Some amount shown comes from a yield on a quoted holding, or from
    /// assuming a maturity is reinvested.
    pub estimated: bool,
}

/// Months since year 0: what makes month arithmetic plain.
fn month_of(serial: i64) -> i64 {
    let (year, month, _) = dates::ymd(serial);
    year * 12 + month - 1
}

fn parse_month(text: &str) -> Option<i64> {
    let (year, month) = text.trim().split_once('-')?;
    let (year, month): (i64, i64) = (year.parse().ok()?, month.parse().ok()?);
    (1..=12).contains(&month).then_some(year * 12 + month - 1)
}

fn month_name(month: i64) -> String {
    format!(
        "{:04}-{:02}",
        month.div_euclid(12),
        month.rem_euclid(12) + 1
    )
}

/// How a holding pays.
enum Method {
    Bond {
        /// The month it matures, and whether that day has passed.
        maturity: Option<i64>,
        over: bool,
        /// Coupon per payment as a fraction of face, and months between
        /// payments. Zero months means the payments do not fall on whole
        /// months, and a twelfth of the year's coupon counts every month.
        coupon: Option<(f64, i64)>,
        /// The yearly rate, as a fraction, that what was paid for it is
        /// assumed to earn once it has matured. `None` assumes nothing.
        reinvest: Option<f64>,
    },
    Monthly(f64),
    Dividend(f64),
    Yield(f64),
}

/// The yearly rate a bond was bought at, as a fraction: the stated rate for a
/// deposit, what the purchases imply for a bill, the coupon otherwise.
fn bought_at(holding: &HoldingView) -> Option<f64> {
    if let Some(rate) = holding.yield_pct.filter(|y| *y > 0.0) {
        return Some(rate / 100.0);
    }
    let bond = holding.bond.as_ref()?;
    if let Some(coupon) = bond.coupon_pct.filter(|c| *c > 0.0) {
        return Some(coupon / 100.0);
    }
    // No coupon: each purchase grows from its cost to its face by maturity.
    let maturity = bond.maturity_date.as_deref().and_then(dates::parse_iso)?;
    let (mut weighted, mut face) = (0.0, 0.0);
    for lot in &holding.lots {
        let quantity = lot.quantity.unwrap_or(0.0);
        let bought = lot.purchase_date.as_deref().and_then(dates::parse_iso);
        let (Some(cost), Some(bought)) = (lot.cost_basis.filter(|c| *c > 0.0), bought) else {
            continue;
        };
        if quantity <= 0.0 || maturity <= bought {
            continue;
        }
        let years = (maturity - bought) as f64 / 365.0;
        weighted += quantity * ((quantity / cost).powf(1.0 / years) - 1.0);
        face += quantity;
    }
    (face > 0.0)
        .then(|| weighted / face)
        .filter(|r| r.is_finite() && *r > 0.0)
}

fn method(holding: &HoldingView, today: i64, reinvest: bool) -> Option<Method> {
    if let Some(bond) = &holding.bond {
        let day = bond.maturity_date.as_deref().and_then(dates::parse_iso);
        let coupon = bond.coupon_pct.filter(|c| *c > 0.0).map(|pct| {
            let times = bond
                .coupon_frequency
                .unwrap_or(2.0)
                .round()
                .clamp(1.0, 12.0) as i64;
            if 12 % times == 0 {
                (pct / 100.0 / times as f64, 12 / times)
            } else {
                (pct / 100.0 / 12.0, 0)
            }
        });
        return Some(Method::Bond {
            maturity: day.map(month_of),
            over: day.is_some_and(|d| d < today),
            coupon,
            reinvest: bought_at(holding).filter(|_| reinvest),
        });
    }
    if let Some(amount) = holding.income_monthly.filter(|a| *a != 0.0) {
        return Some(Method::Monthly(amount));
    }
    if let Some(each) = holding.dividend.filter(|d| *d > 0.0) {
        return Some(Method::Dividend(each));
    }
    holding.yield_pct.filter(|y| *y > 0.0).map(Method::Yield)
}

fn source(holding: &HoldingView, method: &Method) -> &'static str {
    match method {
        Method::Bond {
            coupon: Some(_), ..
        } => "coupon",
        Method::Bond { .. } => "maturity",
        Method::Monthly(_)
            if holding
                .asset_type
                .trim()
                .eq_ignore_ascii_case("real estate") =>
        {
            "rent"
        }
        Method::Monthly(_) => "income",
        Method::Dividend(_) => "dividend",
        Method::Yield(_) if holding.price_source.as_deref() == Some("ticker") => "yield",
        Method::Yield(_) => "interest",
    }
}

/// What the holding is recorded as having paid in `month`, in its own
/// currency.
fn received(holding: &HoldingView, month: i64) -> f64 {
    holding
        .distributions
        .iter()
        .filter(|paid| dates::parse_iso(&paid.date).is_some_and(|day| month_of(day) == month))
        .map(|paid| paid.amount)
        .sum()
}

/// Whether income is paid in the calendar month of `month`.
fn pays_in(holding: &HoldingView, month: i64) -> bool {
    holding.pay_months.is_empty()
        || holding
            .pay_months
            .contains(&(month.rem_euclid(12) as u32 + 1))
}

/// How many times a year the holding pays.
fn times(holding: &HoldingView) -> f64 {
    if holding.pay_months.is_empty() {
        12.0
    } else {
        holding.pay_months.len() as f64
    }
}

/// What one lot pays in `month`, in the holding's currency, and what comes
/// back besides. `value` is the lot's value today in the view currency and
/// `rate` turns the holding's currency into it.
fn pays(
    holding: &HoldingView,
    lot: &LotView,
    method: &Method,
    month: i64,
    value: Option<f64>,
    rate: f64,
    pattern: Option<&[f64; 12]>,
) -> (f64, f64) {
    let quantity = lot.quantity.unwrap_or(0.0);
    // What the recorded payments say this calendar month pays, by the lot's
    // share of the holding.
    if let (Some(year), Method::Dividend(_) | Method::Yield(_)) = (pattern, method) {
        let share = if holding.quantity != 0.0 {
            quantity / holding.quantity
        } else {
            0.0
        };
        return (year[month.rem_euclid(12) as usize] * share * rate, 0.0);
    }
    match method {
        Method::Bond {
            maturity,
            over,
            coupon,
            reinvest,
        } => {
            if *over {
                return (0.0, 0.0);
            }
            if maturity.is_some_and(|m| month > m) {
                // Matured: what was paid for it, put to work again at the
                // same rate. The gain is taken as spent, to stay on the
                // careful side.
                let principal = lot.cost_basis.filter(|c| *c > 0.0).unwrap_or(quantity);
                return (reinvest.map_or(0.0, |r| principal * r / 12.0 * rate), 0.0);
            }
            let mut amount = match (coupon, maturity) {
                (Some((each, 0)), _) | (Some((each, _)), None) => quantity * each * rate,
                (Some((each, step)), Some(m)) if (m - month) % step == 0 => quantity * each * rate,
                _ => 0.0,
            };
            let mut back = 0.0;
            if *maturity == Some(month) {
                // Without a cost there is no saying what it pays over it.
                let cost = lot.cost_basis.filter(|c| *c > 0.0);
                amount += cost.map_or(0.0, |cost| (quantity - cost) * rate);
                back = cost.unwrap_or(quantity) * rate;
            }
            (amount, back)
        }
        Method::Monthly(amount) => {
            let share = if holding.quantity != 0.0 {
                quantity / holding.quantity
            } else {
                0.0
            };
            (amount * share * rate, 0.0)
        }
        Method::Dividend(yearly) if pays_in(holding, month) => {
            (quantity * yearly * rate / times(holding), 0.0)
        }
        Method::Yield(pct) if pays_in(holding, month) => {
            (value.unwrap_or(0.0) * pct / 100.0 / times(holding), 0.0)
        }
        _ => (0.0, 0.0),
    }
}

/// What a holding that pays a dividend or a yield is expected to pay in each
/// calendar month (January first), in its own currency, going by the
/// payments recorded over the twelve months to `now`: each for every share
/// held now what it was for every share held then. Nothing when none is
/// recorded, and the split is the even one.
///
/// In this order (Isaac, 2026-12-23): the payment of a calendar month within
/// the trailing twelve months, this month's as soon as it is in; else what
/// that month paid in the twelve months before those; else, for a month it
/// pays in with nothing recorded either time, a share of what is left of
/// the amount entered for the year (the dividend a share, or else the
/// yield). With a payment found for every month it pays in, the amount
/// entered is not used.
fn pattern(holding: &HoldingView, method: &Method, now: i64) -> Option<[f64; 12]> {
    let entered = match method {
        Method::Dividend(each) => holding.quantity * each,
        Method::Yield(pct) => match (holding.value, holding.currency_rate) {
            (Some(value), Some(rate)) if rate != 0.0 => value / rate * pct / 100.0,
            _ => 0.0,
        },
        _ => return None,
    };
    let day_of = |text: Option<&str>| text.and_then(dates::parse_iso);
    let lots: Vec<(f64, Option<i64>)> = holding
        .lots
        .iter()
        .map(|lot| {
            (
                lot.quantity.unwrap_or(0.0),
                day_of(lot.purchase_date.as_deref()),
            )
        })
        .collect();
    let sold: Vec<(f64, Option<i64>, i64)> = holding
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
    let mut known = [0.0; 12];
    let mut seen = [false; 12];
    let mut year_back = false;
    // The twelve months before those: a month with nothing in since goes
    // by what it paid then (this month, until its payment is in).
    let mut before = [0.0; 12];
    for paid in &holding.distributions {
        let Some(day) = dates::parse_iso(&paid.date) else {
            continue;
        };
        // One off: it says nothing about next year.
        if paid.amount <= 0.0 || paid.kind.trim().eq_ignore_ascii_case("special") {
            continue;
        }
        year_back |= month_of(day) <= now - 11;
        if month_of(day) > now {
            continue;
        }
        // Where the months it pays in are said, they stand (Isaac,
        // 2026-12-23: "stick with the schedule"): a payment belongs to the
        // nearest of them, the earlier when it falls between two, as one
        // for a quarter that arrives on the first days of the next month.
        let month = if holding.pay_months.is_empty() {
            month_of(day)
        } else {
            [0, -1, 1, -2, 2, -3, 3, -4, 4, -5, 5, -6]
                .into_iter()
                .map(|by| month_of(day) + by)
                .find(|month| pays_in(holding, *month))
                .unwrap_or(month_of(day))
        };
        if month < now - 23 {
            continue;
        }
        let held = crate::closed::held_on(&lots, &sold, day);
        let scale = if held > 0.0 {
            holding.quantity / held
        } else {
            1.0
        };
        let place = month.rem_euclid(12) as usize;
        if month < now - 11 {
            before[place] += paid.amount * scale;
            continue;
        }
        known[place] += paid.amount * scale;
        seen[place] = true;
    }
    for place in 0..12 {
        if !seen[place] && before[place] > 0.0 {
            known[place] = before[place];
            seen[place] = true;
        }
    }
    if !seen.contains(&true) {
        return None;
    }
    // The months it pays in: those said, or else those its payments keep
    // to (every third month, say), or else any.
    let kept = rhythm(holding).filter(|_| holding.pay_months.is_empty());
    let pays = |place: usize| match kept {
        Some((last, step, _)) => (place as i64 - month_of(last)).rem_euclid(step) == 0,
        None => pays_in(holding, place as i64),
    };
    let wanting: Vec<usize> = (0..12)
        .filter(|place| !seen[*place] && pays(*place))
        .collect();
    // With no months said or kept to, a year of records says which months
    // it pays in. Otherwise one of its months with nothing recorded is one
    // not typed in, and still pays.
    let whole = holding.pay_months.is_empty() && kept.is_none() && year_back;
    let left = entered - known.iter().sum::<f64>();
    // Next to nothing left is the year accounted for.
    if !whole && left > entered * 0.02 {
        for place in &wanting {
            known[*place] = left / wanting.len() as f64;
        }
    }
    Some(known)
}

/// A payment a holding was due to make in a month, going by how it pays,
/// that has not been recorded as received.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ExpectedPayment {
    pub holding_id: String,
    pub name: String,
    /// The account this part of the holding sits in, when the holding is in
    /// more than one: each is asked about by itself, and its payment is
    /// recorded with this as its note. Empty for a holding in one place.
    #[serde(default)]
    pub account: String,
    /// The month it falls in, `YYYY-MM`.
    pub month: String,
    /// What is expected, for the whole holding, in `currency`.
    pub amount: f64,
    pub currency: String,
    /// What to call it when it is recorded: `dividend`, `interest` or `rent`.
    pub kind: String,
    /// A day to offer for it, `YYYY-MM-DD`: the day it was expected by the
    /// rhythm of earlier payments, or else the last day of its month.
    pub date: String,
}

/// The rhythm of the payments recorded for a holding, when they have one:
/// how many months apart they come, and the day of the month they have all
/// arrived by. It takes three payments, and the gaps between the latest of
/// them all of one length, give or take a few days; anything less regular
/// is no rhythm, and the holding is asked about by the month instead.
fn rhythm(holding: &HoldingView) -> Option<(i64, i64, i64)> {
    let mut days: Vec<i64> = holding
        .distributions
        .iter()
        .filter(|paid| paid.amount > 0.0)
        .filter_map(|paid| dates::parse_iso(&paid.date))
        .collect();
    days.sort_unstable();
    // One a month, the latest: a holding in several accounts is paid in each,
    // days apart, and that is still one payment for the rhythm.
    days.reverse();
    days.dedup_by_key(|day| month_of(*day));
    days.reverse();
    if days.len() < 3 {
        return None;
    }
    // The latest payments say most about the next one.
    let recent = &days[days.len().saturating_sub(5)..];
    let gaps: Vec<i64> = recent.windows(2).map(|pair| pair[1] - pair[0]).collect();
    let months = [(1, 24, 38), (3, 80, 102), (6, 168, 198), (12, 350, 381)]
        .into_iter()
        .find(|(_, least, most)| gaps.iter().all(|gap| (least..=most).contains(&gap)))?
        .0;
    // The latest in the month any of them came: the next is not late before then.
    let by_day = recent.iter().map(|day| dates::ymd(*day).2).max()?;
    Some((*days.last()?, months, by_day))
}

/// The day `months` after the month of `from`, on `day` of that month or its last day.
fn months_on(from: i64, months: i64, day: i64) -> i64 {
    let month = month_of(from) + months;
    let (year, number) = (month.div_euclid(12), month.rem_euclid(12) + 1);
    let next = month + 1;
    let last = dates::serial_from_ymd(next.div_euclid(12), next.rem_euclid(12) + 1, 1) - 1;
    dates::serial_from_ymd(year, number, day).min(last)
}

/// The payments to ask about, for holdings that pay, left out where a
/// payment is already recorded in the month. The aim is a short list of
/// things that can be acted on, so nothing is asked about early:
///
/// - Where the payments recorded so far have a rhythm (`rhythm`), the next
///   one is asked about the day after it was due by that rhythm.
/// - Otherwise a month is asked about once it is over: December's dividend
///   comes up on the first of January, which leaves the month itself for
///   recording it unprompted.
///
/// A bill or a deposit, which pays only when it matures, is not asked about.
/// Nothing before `since` (a month, `YYYY-MM`), and at most three months
/// back. Oldest first.
pub fn expected_payments(view: &PortfolioView, since: &str, today: i64) -> Vec<ExpectedPayment> {
    let now = month_of(today);
    let first = parse_month(since).unwrap_or(now).clamp(now - 3, now);
    let mut expected = Vec::new();
    // What each part of a holding is expected to pay in a month by how it is
    // set up, in its own currency, with what to call it.
    let scheduled = |holding: &HoldingView, month: i64| -> Option<(Vec<f64>, &'static str)> {
        let method = method(holding, today, false)?;
        if matches!(method, Method::Bond { coupon: None, .. }) {
            return None;
        }
        let rate = holding.currency_rate.filter(|r| *r > 0.0)?;
        // In the view currency, lot by lot, then back into its own.
        let amounts = parts(holding)
            .iter()
            .map(|(_, lots)| {
                lots.iter()
                    .map(|lot| {
                        let value = holding
                            .value
                            .filter(|_| holding.quantity != 0.0)
                            .map(|v| v * lot.quantity.unwrap_or(0.0) / holding.quantity);
                        pays(holding, lot, &method, month, value, rate, None).0
                    })
                    .sum::<f64>()
                    / rate
            })
            .collect();
        let kind = match source(holding, &method) {
            "rent" => "rent",
            "interest" | "coupon" => "interest",
            _ => "dividend",
        };
        Some((amounts, kind))
    };
    // One entry for each part of the holding still to be recorded for the month.
    let mut ask = |holding: &HoldingView, month: i64, date: i64, last: Option<&Distribution>| {
        let parts = parts(holding);
        let planned =
            scheduled(holding, month).filter(|(amounts, _)| amounts.iter().sum::<f64>() >= 0.005);
        let held: f64 = holding.lots.iter().filter_map(|l| l.quantity).sum();
        let said = last
            .map(|paid| paid.kind.trim().to_lowercase())
            .unwrap_or_default();
        let kind = match (&planned, said.as_str()) {
            (Some((_, kind)), _) => kind.to_string(),
            (None, "rent" | "interest") => said,
            _ => "dividend".to_string(),
        };
        for (index, (account, lots)) in parts.iter().enumerate() {
            if recorded(holding, month, account, &parts) {
                continue;
            }
            // Without a figure from how it is set up, its share of what was paid last time.
            let amount = match (&planned, last) {
                (Some((amounts, _)), _) => amounts[index],
                (None, Some(paid)) if held != 0.0 => {
                    // What was paid last time was one account's, where it is noted with one.
                    let of = parts
                        .iter()
                        .find(|(name, _)| {
                            !name.is_empty() && name.eq_ignore_ascii_case(paid.note.trim())
                        })
                        .map(|(_, lots)| lots.iter().filter_map(|l| l.quantity).sum::<f64>())
                        .filter(|quantity| *quantity != 0.0)
                        .unwrap_or(held);
                    paid.amount * lots.iter().filter_map(|l| l.quantity).sum::<f64>() / of
                }
                (None, Some(paid)) => paid.amount / parts.len() as f64,
                (None, None) => continue,
            };
            if amount < 0.005 {
                continue;
            }
            expected.push(ExpectedPayment {
                holding_id: holding.id.clone(),
                name: performance::display_name(holding),
                account: account.clone(),
                month: month_name(month),
                amount: (amount * 100.0).round() / 100.0,
                currency: holding.currency.clone(),
                kind: kind.clone(),
                date: dates::iso(date),
            });
        }
    };
    // By the rhythm of what was paid before.
    let mut by_rhythm = std::collections::HashSet::new();
    for holding in view.holdings.iter().filter(|h| !h.debt) {
        let Some((last, months, by_day)) = rhythm(holding) else {
            continue;
        };
        by_rhythm.insert(holding.id.as_str());
        let latest = holding
            .distributions
            .iter()
            .rfind(|paid| dates::parse_iso(&paid.date) == Some(last));
        // The month last paid in comes first: where the holding is in several
        // accounts, the ones not yet recorded for it are still to do.
        for step in 0..=3 {
            let due = if step == 0 {
                last
            } else {
                months_on(last, months * step, by_day)
            };
            // Asked about the day after it was due, and not before.
            if (step > 0 && due >= today) || month_of(due) < first {
                continue;
            }
            ask(holding, month_of(due), due, latest);
        }
    }
    for month in first..now {
        for holding in view
            .holdings
            .iter()
            .filter(|h| !h.debt && !by_rhythm.contains(h.id.as_str()))
        {
            // The day before the first of the next month.
            let last_day = months_on(
                dates::serial_from_ymd(month.div_euclid(12), month.rem_euclid(12) + 1, 1),
                0,
                31,
            );
            ask(holding, month, last_day, None);
        }
    }
    expected.sort_by(|a, b| {
        a.date
            .cmp(&b.date)
            .then(a.name.cmp(&b.name))
            .then(a.account.cmp(&b.account))
    });
    expected
}

/// What a payment recorded for the part of a holding outside any account is noted as.
pub const NO_ACCOUNT: &str = "Not in an account";

/// A holding in the parts it is asked about: one for each account it sits in,
/// so each account's payment can be recorded as its statement shows it. A
/// holding in one place is one part with no name.
fn parts(holding: &HoldingView) -> Vec<(String, Vec<&LotView>)> {
    let mut found: Vec<(String, Vec<&LotView>)> = Vec::new();
    for lot in holding
        .lots
        .iter()
        .filter(|lot| lot.quantity.unwrap_or(0.0) != 0.0)
    {
        let name = lot.account.trim();
        match found.iter_mut().find(|(account, _)| account == name) {
            Some((_, lots)) => lots.push(lot),
            None => found.push((name.to_string(), vec![lot])),
        }
    }
    if found.len() < 2 {
        return vec![(
            String::new(),
            found.into_iter().flat_map(|(_, lots)| lots).collect(),
        )];
    }
    for (account, _) in &mut found {
        if account.is_empty() {
            *account = NO_ACCOUNT.to_string();
        }
    }
    found
}

/// Whether a part's payment for the month is already recorded. A payment
/// noted with an account's name is that account's; one noted with anything
/// else, or nothing, is taken as the whole holding's.
fn recorded(
    holding: &HoldingView,
    month: i64,
    account: &str,
    parts: &[(String, Vec<&LotView>)],
) -> bool {
    holding
        .distributions
        .iter()
        .filter(|paid| paid.amount != 0.0)
        .filter(|paid| dates::parse_iso(&paid.date).is_some_and(|day| month_of(day) == month))
        .any(|paid| {
            let note = paid.note.trim();
            let named = parts
                .iter()
                .any(|(name, _)| !name.is_empty() && name.eq_ignore_ascii_case(note));
            !named || note.eq_ignore_ascii_case(account)
        })
}

#[derive(Default)]
struct Paid {
    amounts: Vec<f64>,
    received: Vec<f64>,
    principal: f64,
}

/// The income of the assets in `view`, month by month: what is expected
/// from the month `today` is in onwards, and before it what was recorded as
/// received.
pub fn income(view: &PortfolioView, query: &IncomeQuery, today: i64) -> Income {
    let now = month_of(today);
    let first = query.start.as_deref().and_then(parse_month).unwrap_or(now);
    let count = query.months.clamp(1, 120) as usize;
    let months: Vec<i64> = (0..count as i64).map(|i| first + i).collect();

    // Label, then holding, then what the holding's lots under that label pay.
    let mut by_label: BTreeMap<String, BTreeMap<usize, Paid>> = BTreeMap::new();
    let mut missing = Vec::new();
    for (index, holding) in view.holdings.iter().enumerate().filter(|(_, h)| !h.debt) {
        let method = method(holding, today, query.reinvest);
        if method.is_none() {
            // Anything owned may pay something: a fund, a partnership, a
            // business. Only gold is not asked about.
            let kind = holding.asset_type.trim();
            let wanting = if kind.eq_ignore_ascii_case("gold") {
                None
            } else if kind.eq_ignore_ascii_case("cash") {
                Some("rate")
            } else {
                Some("payout")
            };
            // A yield or a monthly income of zero is the user saying it
            // pays nothing.
            let pays_nothing =
                holding.yield_pct == Some(0.0) || holding.income_monthly == Some(0.0);
            if let Some(wanting) = wanting.filter(|_| holding.quantity != 0.0 && !pays_nothing) {
                missing.push(IncomeMissing {
                    holding_id: holding.id.clone(),
                    name: performance::display_name(holding),
                    value: holding.value,
                    wanting: wanting.to_string(),
                });
            }
            // With nothing recorded either, there is nothing to show.
            if holding.distributions.is_empty() {
                continue;
            }
        }
        let Some(rate) = holding.currency_rate else {
            continue;
        };
        let year = method.as_ref().and_then(|m| pattern(holding, m, now));
        for lot in &holding.lots {
            let quantity = lot.quantity.unwrap_or(0.0);
            if quantity == 0.0 {
                continue;
            }
            let labels = performance::lot_labels(holding, lot);
            if performance::is_hidden(&labels, &query.hidden) {
                continue;
            }
            let value = holding
                .value
                .filter(|_| holding.quantity != 0.0)
                .map(|v| v * quantity / holding.quantity);
            let paid = by_label
                .entry(labels[query.by as usize].clone())
                .or_default()
                .entry(index)
                .or_insert_with(|| Paid {
                    amounts: vec![0.0; count],
                    received: vec![0.0; count],
                    principal: 0.0,
                });
            let share = if holding.quantity != 0.0 {
                quantity / holding.quantity
            } else {
                0.0
            };
            for (place, month) in months.iter().enumerate() {
                // Behind us: what was recorded as received that month. This
                // month too, once something has come in, where the month's
                // payment is one amount (a bond's month can hold its gain).
                let came = received(holding, *month) * share * rate;
                let counts = *month < now
                    || (*month == now
                        && came != 0.0
                        && !matches!(method, Some(Method::Bond { .. })));
                if counts {
                    paid.amounts[place] += came;
                    paid.received[place] += came;
                } else if let Some(method) = &method {
                    let (amount, back) =
                        pays(holding, lot, method, *month, value, rate, year.as_ref());
                    paid.amounts[place] += amount;
                    paid.principal += back;
                }
            }
        }
    }

    let mut result = Income {
        months: months.iter().map(|m| month_name(*m)).collect(),
        this_month: months.iter().position(|m| *m == now).map(|p| p as u32),
        amounts: vec![0.0; count],
        received: vec![0.0; count],
        missing,
        ..Default::default()
    };
    for (label, holdings) in by_label {
        let mut group = IncomeGroup {
            label,
            amounts: vec![0.0; count],
            total: 0.0,
            holdings: Vec::new(),
        };
        for (index, paid) in holdings {
            let holding = &view.holdings[index];
            let method = method(holding, today, query.reinvest);
            // Nothing to forecast from: the row shows what was received.
            let source = method.as_ref().map_or("recorded", |m| source(holding, m));
            let matures = match method {
                Some(Method::Bond {
                    maturity: Some(m),
                    over: false,
                    ..
                }) => months.iter().position(|month| *month == m && m >= now),
                _ => None,
            };
            let (reinvested_from, reinvest_pct) = match method {
                Some(Method::Bond {
                    maturity: Some(m),
                    over: false,
                    reinvest: Some(rate),
                    ..
                }) => (
                    months
                        .iter()
                        .position(|month| *month > m && *month >= now)
                        .map(|p| p as u32),
                    Some(rate * 100.0),
                ),
                _ => (None, None),
            };
            let total: f64 = paid.amounts.iter().sum();
            for (sum, amount) in group.amounts.iter_mut().zip(&paid.amounts) {
                *sum += amount;
            }
            for (sum, amount) in result.received.iter_mut().zip(&paid.received) {
                *sum += amount;
            }
            let here = months.iter().position(|m| *m == now);
            let ahead: f64 = months
                .iter()
                .zip(&paid.amounts)
                .filter(|(month, _)| **month >= now)
                .map(|(_, amount)| amount)
                .sum();
            result.estimated |= (source == "yield" && ahead != 0.0) || reinvested_from.is_some();
            group.holdings.push(IncomeRow {
                holding_id: holding.id.clone(),
                name: performance::display_name(holding),
                source: source.to_string(),
                estimated: source == "yield",
                from_recorded: method
                    .as_ref()
                    .is_some_and(|m| pattern(holding, m, now).is_some()),
                received_now: here.is_some_and(|place| paid.received[place] != 0.0),
                total,
                matures: matures.map(|p| p as u32),
                principal: if matures.is_some() {
                    paid.principal
                } else {
                    0.0
                },
                amounts: paid.amounts,
                reinvested_from,
                reinvest_pct: reinvest_pct.filter(|_| reinvested_from.is_some()),
            });
        }
        group.total = group.amounts.iter().sum();
        group.holdings.sort_by(|a, b| {
            b.total
                .total_cmp(&a.total)
                .then_with(|| a.name.cmp(&b.name))
        });
        for (sum, amount) in result.amounts.iter_mut().zip(&group.amounts) {
            *sum += amount;
        }
        result.groups.push(group);
    }
    result.total = result.amounts.iter().sum();
    result.groups.sort_by(|a, b| {
        b.total
            .total_cmp(&a.total)
            .then_with(|| a.label.cmp(&b.label))
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::valuation::BondView;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    fn lot(quantity: f64, cost: Option<f64>, owner: &str) -> LotView {
        LotView {
            planned: false,
            fee: false,
            id: format!("l{quantity}{owner}"),
            quantity: Some(quantity),
            purchase_date: None,
            cost_basis: cost,
            account: String::new(),
            owner: owner.into(),
            tax_treatment: String::new(),
            pieces: None,
            note: String::new(),
        }
    }

    fn holding(id: &str, kind: &str, source: &str, price: f64, lots: Vec<LotView>) -> HoldingView {
        let quantity: f64 = lots.iter().filter_map(|l| l.quantity).sum();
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
            cost: None,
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
            tax_kind: Default::default(),
            not_investable: false,
            counts_as: Vec::new(),
            reviewed: None,
            commitment: None,
            off_plan: None,
            scheduled: Vec::new(),
            distributions: Vec::new(),
            sold: Vec::new(),
            currency_rate: Some(1.0),
            bond: None,
            secured_by: None,
            lots,
        }
    }

    fn run(holdings: Vec<HoldingView>, by: Cut, today: &str) -> Income {
        let view = PortfolioView {
            view_currency: "USD".into(),
            holdings,
            ..Default::default()
        };
        let query = IncomeQuery {
            start: None,
            months: 12,
            by,
            hidden: Vec::new(),
            reinvest: false,
        };
        income(&view, &query, dates::parse_iso(today).unwrap())
    }

    fn only(result: &Income) -> &IncomeRow {
        assert_eq!(result.groups.len(), 1);
        &result.groups[0].holdings[0]
    }

    #[test]
    fn a_dividend_is_paid_on_every_share_in_its_months() {
        let mut stock = holding("AAA", "Stocks", "ticker", 100.0, vec![lot(10.0, None, "")]);
        // 2 a share over the year, in four payments.
        stock.dividend = Some(2.0);
        stock.pay_months = vec![3, 6, 9, 12];
        // A yield is set as well: the written dividend wins.
        stock.yield_pct = Some(9.0);
        let result = run(vec![stock], Cut::AssetType, "2026-11-30");
        assert_eq!(result.months[0], "2026-11");
        assert_eq!(result.months[11], "2027-10");
        assert_eq!(result.this_month, Some(0));
        let row = only(&result);
        assert_eq!(row.source, "dividend");
        assert!(!row.estimated);
        let paid: Vec<usize> = (0..12).filter(|i| row.amounts[*i] != 0.0).collect();
        // December, March, June, September.
        assert_eq!(paid, vec![1, 4, 7, 10]);
        assert!(close(row.amounts[1], 5.0));
        assert!(close(result.total, 20.0));
        assert!(!result.estimated);
    }

    #[test]
    fn payments_recorded_over_the_last_year_are_the_forecast() {
        let paid = |date: &str, amount: f64, kind: &str| crate::valuation::Distribution {
            date: date.into(),
            amount,
            kind: kind.into(),
            note: String::new(),
        };
        // 100 shares said to pay 4 each over the year, in four payments.
        let fund = |lots: Vec<LotView>| {
            let mut fund = holding("AAA", "Stocks", "ticker", 50.0, lots);
            fund.dividend = Some(4.0);
            fund.pay_months = vec![3, 6, 9, 12];
            fund
        };
        // Only December is in, and it is twice a quarter of the year: it is
        // the month, and the other three share what is left of the 400.
        let mut one = fund(vec![lot(100.0, None, "")]);
        one.distributions = vec![paid("2026-12-18", 200.0, "dividend")];
        let result = run(vec![one], Cut::AssetType, "2026-12-23");
        let row = only(&result);
        assert!(row.from_recorded && row.received_now);
        assert!(close(row.amounts[0], 200.0));
        assert!(close(result.received[0], 200.0));
        for place in [3, 6, 9] {
            assert!(close(row.amounts[place], 200.0 / 3.0), "{place}");
            assert!(close(result.received[place], 0.0));
        }
        assert!(close(result.total, 400.0));

        // The four quarters are in: they are the forecast, each in its own
        // month, and the 4 a share entered is not used. A one-off is no part.
        let mut year = fund(vec![lot(100.0, None, "")]);
        year.distributions = vec![
            paid("2026-03-20", 80.0, "dividend"),
            paid("2026-06-20", 90.0, "dividend"),
            paid("2026-09-20", 70.0, "dividend"),
            paid("2026-10-02", 500.0, "special"),
            paid("2026-12-18", 200.0, "dividend"),
        ];
        let result = run(vec![year.clone()], Cut::AssetType, "2026-12-23");
        let row = only(&result);
        let ahead: Vec<f64> = [0, 3, 6, 9].iter().map(|i| row.amounts[*i]).collect();
        assert_eq!(ahead, vec![200.0, 80.0, 90.0, 70.0]);
        assert!(close(result.total, 440.0));
        // A month later nothing is in for January: all of it is forecast,
        // and December comes round again at what it paid.
        let result = run(vec![year.clone()], Cut::AssetType, "2027-01-10");
        let row = only(&result);
        assert!(!row.received_now);
        assert!(close(row.amounts[11], 200.0));
        assert!(close(row.amounts[2], 80.0));

        // Early in December, with this year's not in yet: last December's
        // stands for it, as expected and not as received.
        let mut due = fund(vec![lot(100.0, None, "")]);
        due.distributions = vec![
            paid("2025-12-19", 190.0, "dividend"),
            paid("2026-03-20", 80.0, "dividend"),
            paid("2026-06-20", 90.0, "dividend"),
            paid("2026-09-20", 70.0, "dividend"),
        ];
        let result = run(vec![due.clone()], Cut::AssetType, "2026-12-10");
        let row = only(&result);
        assert!(!row.received_now);
        assert!(close(row.amounts[0], 190.0));
        assert!(close(result.received[0], 0.0));
        assert!(close(row.amounts[3], 80.0));
        // A quarter that was never typed in is still expected: it has what
        // is left of the 400 entered. Had it been typed the year before,
        // that is what it would go by.
        due.distributions.remove(2);
        let result = run(vec![due.clone()], Cut::AssetType, "2026-12-10");
        assert!(close(only(&result).amounts[6], 400.0 - 190.0 - 80.0 - 70.0));
        due.distributions.push(paid("2025-06-20", 85.0, "dividend"));
        let result = run(vec![due], Cut::AssetType, "2026-12-10");
        assert!(close(only(&result).amounts[6], 85.0));

        // No months said, three quarters in and December not yet: their
        // spacing says it pays every third month, so December has what is left.
        let mut plain = fund(vec![lot(100.0, None, "")]);
        plain.pay_months = Vec::new();
        plain.distributions = vec![
            paid("2026-03-20", 80.0, "dividend"),
            paid("2026-06-20", 90.0, "dividend"),
            paid("2026-09-20", 70.0, "dividend"),
        ];
        let result = run(vec![plain], Cut::AssetType, "2026-12-10");
        let row = only(&result);
        let paying: Vec<usize> = (0..12).filter(|i| row.amounts[*i] != 0.0).collect();
        assert_eq!(paying, vec![0, 3, 6, 9]);
        assert!(close(row.amounts[0], 160.0));

        // The months said are kept to: payments that arrive a few days into
        // the next month, or at the end of the one before, are those months'.
        let mut late = fund(vec![lot(100.0, None, "")]);
        late.distributions = vec![
            paid("2026-01-02", 190.0, "dividend"),
            paid("2026-03-28", 80.0, "dividend"),
            paid("2026-07-01", 90.0, "dividend"),
            paid("2026-10-01", 70.0, "dividend"),
        ];
        let result = run(vec![late.clone()], Cut::AssetType, "2026-12-10");
        let row = only(&result);
        let paying: Vec<(usize, f64)> = (0..12)
            .filter(|i| row.amounts[*i] != 0.0)
            .map(|i| (i, row.amounts[i]))
            .collect();
        assert_eq!(paying, vec![(0, 190.0), (3, 80.0), (6, 90.0), (9, 70.0)]);
        // This December's, in early: it takes the place of last year's and is not added to it.
        late.distributions
            .push(paid("2026-12-05", 210.0, "dividend"));
        let result = run(vec![late], Cut::AssetType, "2027-01-10");
        let row = only(&result);
        assert!(close(row.amounts[11], 210.0));
        assert!(close(row.amounts[2], 80.0));
        assert!(close(result.total, 210.0 + 80.0 + 90.0 + 70.0));

        // Shares bought since a payment get it too: what it paid a share
        // then, on every share held now.
        let mut more = lot(100.0, None, "Bo");
        more.purchase_date = Some("2026-10-01".into());
        let mut first = lot(100.0, None, "");
        first.purchase_date = Some("2020-01-01".into());
        year.lots = vec![first, more];
        year.quantity = 200.0;
        let result = run(vec![year], Cut::AssetType, "2026-12-23");
        let row = only(&result);
        assert!(close(row.amounts[3], 160.0));
        assert!(close(row.amounts[0], 200.0));
    }

    #[test]
    fn a_yield_is_split_between_the_months_paid() {
        let mut fund = holding("VTI", "Stocks", "ticker", 100.0, vec![lot(12.0, None, "")]);
        fund.yield_pct = Some(2.0);
        let monthly = run(vec![fund.clone()], Cut::AssetType, "2026-11-30");
        let row = only(&monthly);
        assert_eq!(row.source, "yield");
        assert!(row.estimated && monthly.estimated);
        assert!(row.amounts.iter().all(|a| close(*a, 2.0)));
        assert!(close(row.total, 24.0));

        fund.pay_months = vec![1, 4, 7, 10];
        let quarterly = run(vec![fund], Cut::AssetType, "2026-11-30");
        let row = only(&quarterly);
        assert!(close(row.amounts[2], 6.0)); // January
        assert!(close(row.amounts[0], 0.0));
        assert!(close(row.total, 24.0));

        // A bank balance with a rate is interest, and not a guess.
        let mut bank = holding(
            "Savings",
            "Cash",
            "manual",
            1200.0,
            vec![lot(1.0, None, "")],
        );
        bank.yield_pct = Some(4.0);
        let result = run(vec![bank], Cut::AssetType, "2026-11-30");
        let row = only(&result);
        assert_eq!(row.source, "interest");
        assert!(!row.estimated);
        assert!(close(row.amounts[5], 4.0));
    }

    #[test]
    fn a_bond_pays_coupons_back_from_maturity_and_its_gain_at_the_end() {
        // 1,000 of face at 4% twice a year, bought for 970, due 15 May 2027.
        let mut bond = holding(
            "Note",
            "Bonds",
            "manual",
            0.99,
            vec![lot(1000.0, Some(970.0), "")],
        );
        bond.bond = Some(BondView {
            maturity_date: Some("2027-05-15".into()),
            coupon_pct: Some(4.0),
            coupon_frequency: Some(2.0),
            identifier: String::new(),
        });
        // The yield is the app's own estimate for a bond and is not income.
        bond.yield_pct = Some(5.0);
        let result = run(vec![bond], Cut::AssetType, "2026-10-01");
        let row = only(&result);
        assert_eq!(row.source, "coupon");
        // October 2026 first: coupons in November and May, nothing after.
        assert!(close(row.amounts[1], 20.0));
        assert!(close(row.amounts[7], 20.0 + 30.0));
        assert!(close(row.total, 70.0));
        assert_eq!(row.matures, Some(7));
        assert!(close(row.principal, 970.0));

        // A deposit: no coupon, what it pays over its cost when it matures.
        let mut deposit = holding(
            "CD",
            "Cash",
            "estimated",
            0.97,
            vec![lot(10_500.0, Some(10_000.0), "")],
        );
        deposit.bond = Some(BondView {
            maturity_date: Some("2027-03-01".into()),
            coupon_pct: None,
            coupon_frequency: None,
            identifier: String::new(),
        });
        let result = run(vec![deposit.clone()], Cut::AssetType, "2026-10-01");
        let row = only(&result);
        assert_eq!(row.source, "maturity");
        assert!(close(row.amounts[5], 500.0));
        assert!(close(row.total, 500.0));
        // Once it has matured it pays nothing more.
        let result = run(vec![deposit], Cut::AssetType, "2027-03-02");
        assert!(close(result.total, 0.0));
    }

    #[test]
    fn rent_follows_the_owners_and_what_pays_nothing_known_is_listed() {
        let mut house = holding(
            "House",
            "Real estate",
            "manual",
            500_000.0,
            vec![lot(0.75, None, "Ann"), lot(0.25, None, "Bo")],
        );
        house.income_monthly = Some(2000.0);
        house.currency_rate = Some(2.0);
        let stock = holding("AAA", "Stocks", "ticker", 10.0, vec![lot(1.0, None, "Ann")]);
        let coin = holding("BTC", "Crypto", "ticker", 10.0, vec![lot(1.0, None, "Ann")]);
        // A stock marked as paying nothing is not asked about.
        let mut growth = holding("GRO", "Stocks", "ticker", 10.0, vec![lot(1.0, None, "Ann")]);
        growth.yield_pct = Some(0.0);
        let mut loan = holding("Loan", "Debt", "manual", 100.0, vec![lot(1.0, None, "Ann")]);
        loan.debt = true;
        loan.yield_pct = Some(6.0);
        // A money market fund with no yield entered, and a checking account.
        let mut fund = holding(
            "SNSXX",
            "Cash",
            "manual",
            1.0,
            vec![lot(500.0, None, "Ann")],
        );
        fund.subtype = "Money market".into();
        let checking = holding(
            "Checking",
            "Cash",
            "manual",
            900.0,
            vec![lot(1.0, None, "Ann")],
        );
        // A business and a private loan fund, with nothing entered.
        let shop = holding(
            "Shop",
            "Business ownership",
            "manual",
            900.0,
            vec![lot(1.0, None, "Ann")],
        );
        let mut credit = holding(
            "Loan fund",
            "Other",
            "manual",
            900.0,
            vec![lot(1.0, None, "Ann")],
        );
        credit.subtype = "Private credit".into();
        let bar = holding("Bar", "Gold", "ticker", 10.0, vec![lot(1.0, None, "Ann")]);
        let result = run(
            vec![
                bar, house, stock, coin, growth, loan, fund, checking, shop, credit,
            ],
            Cut::Owner,
            "2026-11-30",
        );
        let groups: Vec<(&str, f64)> = result
            .groups
            .iter()
            .map(|g| (g.label.as_str(), g.amounts[0]))
            .collect();
        assert_eq!(groups, vec![("Ann", 3000.0), ("Bo", 1000.0)]);
        assert_eq!(result.groups[0].holdings[0].source, "rent");
        assert!(close(result.total, 48_000.0));
        let missing: Vec<(&str, &str)> = result
            .missing
            .iter()
            .map(|m| (m.name.as_str(), m.wanting.as_str()))
            .collect();
        assert_eq!(
            missing,
            vec![
                ("AAA", "payout"),
                ("BTC", "payout"),
                ("SNSXX", "rate"),
                ("Checking", "rate"),
                ("Shop", "payout"),
                ("Loan fund", "payout"),
            ]
        );
    }

    #[test]
    fn a_maturity_can_be_assumed_reinvested_at_the_rate_it_had() {
        // A bill: 10,000 of face bought for 9,523.81 a year before it is due,
        // which is 5% a year.
        let mut first = lot(10_000.0, Some(9_523.809_523_8), "");
        first.purchase_date = Some("2026-03-01".into());
        let mut bill = holding("Bill", "Bonds", "estimated", 0.98, vec![first]);
        bill.bond = Some(BondView {
            maturity_date: Some("2027-03-01".into()),
            coupon_pct: None,
            coupon_frequency: None,
            identifier: String::new(),
        });
        let view = PortfolioView {
            view_currency: "USD".into(),
            holdings: vec![bill],
            ..Default::default()
        };
        let mut query = IncomeQuery {
            start: None,
            months: 12,
            by: Cut::AssetType,
            hidden: Vec::new(),
            reinvest: true,
        };
        let today = dates::parse_iso("2026-10-01").unwrap();
        let result = income(&view, &query, today);
        let row = only(&result);
        // October first; it matures in March, the sixth month shown.
        assert_eq!(row.matures, Some(5));
        assert!((row.amounts[5] - 476.19).abs() < 0.01);
        assert_eq!(row.reinvested_from, Some(6));
        assert!((row.reinvest_pct.unwrap() - 5.0).abs() < 1e-6);
        // The 9,523.81 paid, not the gain, at 5% a year: 39.68 a month for
        // the six months after.
        assert!((row.amounts[6] - 39.682_539).abs() < 1e-3);
        assert!((row.total - (476.19 + 6.0 * 39.682_539)).abs() < 0.01);
        assert!(result.estimated);

        // Without the assumption it stops at maturity.
        query.reinvest = false;
        let result = income(&view, &query, today);
        let row = only(&result);
        assert_eq!(row.reinvested_from, None);
        assert!(close(row.amounts[6], 0.0));
        assert!(!result.estimated);
    }

    #[test]
    fn payments_due_by_now_are_expected_until_one_is_recorded() {
        // A quarterly dividend due in November, monthly rent, and a bill.
        let mut stock = holding("AAA", "Stocks", "ticker", 100.0, vec![lot(100.0, None, "")]);
        stock.dividend = Some(2.0);
        stock.pay_months = vec![2, 5, 8, 11];
        let mut house = holding(
            "House",
            "Real estate",
            "manual",
            500_000.0,
            vec![lot(1.0, None, "")],
        );
        house.income_monthly = Some(2000.0);
        house.distributions = vec![crate::valuation::Distribution {
            date: "2026-10-03".into(),
            amount: 2000.0,
            kind: "rent".into(),
            note: String::new(),
        }];
        let mut bill = holding(
            "Bill",
            "Bonds",
            "estimated",
            0.98,
            vec![lot(1000.0, Some(970.0), "")],
        );
        bill.bond = Some(BondView {
            maturity_date: Some("2026-11-20".into()),
            coupon_pct: None,
            coupon_frequency: None,
            identifier: String::new(),
        });
        let view = PortfolioView {
            view_currency: "USD".into(),
            holdings: vec![stock, house, bill],
            ..Default::default()
        };
        // In the middle of November nothing of November's is asked about yet,
        // and October's rent is recorded; the stock pays nothing in October.
        let early = expected_payments(&view, "2026-10", dates::parse_iso("2026-11-18").unwrap());
        assert!(early.is_empty(), "{early:?}");
        // On the first of December, November's are.
        let found = expected_payments(&view, "2026-10", dates::parse_iso("2026-12-01").unwrap());
        let list: Vec<(&str, &str, f64, &str, &str)> = found
            .iter()
            .map(|p| {
                (
                    p.name.as_str(),
                    p.month.as_str(),
                    p.amount,
                    p.kind.as_str(),
                    p.date.as_str(),
                )
            })
            .collect();
        assert_eq!(
            list,
            vec![
                ("AAA", "2026-11", 50.0, "dividend", "2026-11-30"),
                ("House", "2026-11", 2000.0, "rent", "2026-11-30"),
            ]
        );
        // Looking further back offers the last day of a month that is over,
        // and no further than three months.
        let found = expected_payments(&view, "2020-01", dates::parse_iso("2026-11-18").unwrap());
        assert_eq!(found[0].month, "2026-08");
        assert_eq!(
            (found[0].name.as_str(), found[0].date.as_str()),
            ("AAA", "2026-08-31")
        );
        assert!(found.iter().all(|p| p.name != "Bill"));
    }

    #[test]
    fn a_holding_with_a_rhythm_is_asked_about_the_day_after_its_payment_was_due() {
        let paid = |date: &str, amount: f64| crate::valuation::Distribution {
            date: date.into(),
            amount,
            kind: "dividend".into(),
            note: String::new(),
        };
        // Quarterly, between the 19th and the 24th of the month.
        let mut fund = holding(
            "Fund",
            "Stocks",
            "ticker",
            100.0,
            vec![lot(100.0, Some(9000.0), "")],
        );
        fund.distributions = vec![
            paid("2026-03-24", 40.0),
            paid("2026-06-19", 41.0),
            paid("2026-09-22", 42.0),
        ];
        // Monthly rent, by the 5th, with nothing entered about how it pays.
        let mut flat = holding(
            "Flat",
            "Real estate",
            "manual",
            300_000.0,
            vec![lot(1.0, Some(250_000.0), "")],
        );
        flat.distributions = vec![
            crate::valuation::Distribution {
                kind: "rent".into(),
                ..paid("2026-09-03", 1500.0)
            },
            crate::valuation::Distribution {
                kind: "rent".into(),
                ..paid("2026-10-05", 1500.0)
            },
            crate::valuation::Distribution {
                kind: "rent".into(),
                ..paid("2026-11-04", 1500.0)
            },
        ];
        // Two payments are not a rhythm, and nothing says how this one pays.
        let mut odd = holding(
            "Odd",
            "Stocks",
            "ticker",
            10.0,
            vec![lot(10.0, Some(90.0), "")],
        );
        odd.distributions = vec![paid("2026-02-01", 5.0), paid("2026-11-01", 5.0)];
        let view = PortfolioView {
            view_currency: "USD".into(),
            holdings: vec![fund, flat, odd],
            ..Default::default()
        };
        let on = |day: &str| -> Vec<(String, String, f64, String)> {
            expected_payments(&view, "2026-09", dates::parse_iso(day).unwrap())
                .into_iter()
                .map(|p| (p.name, p.date, p.amount, p.kind))
                .collect()
        };
        // Early in December neither is late yet: the rent has come by the 5th
        // before, the dividend by the 24th.
        assert!(on("2026-12-05").is_empty(), "{:?}", on("2026-12-05"));
        // The day after the 5th, the rent is asked about, at what it paid last.
        assert_eq!(
            on("2026-12-06"),
            vec![(
                "Flat".to_string(),
                "2026-12-05".to_string(),
                1500.0,
                "rent".to_string()
            )]
        );
        // The dividend is not asked about on the day it is due, only after.
        assert_eq!(on("2026-12-24").len(), 1);
        let late = on("2026-12-25");
        assert_eq!(late.len(), 2);
        assert_eq!(
            late[1],
            (
                "Fund".to_string(),
                "2026-12-24".to_string(),
                42.0,
                "dividend".to_string()
            )
        );
    }

    #[test]
    fn a_holding_in_two_accounts_is_asked_about_account_by_account() {
        // A money market fund paying 4.8% a year: 12,000 at one broker, 6,000 at another.
        let mut fund = holding(
            "Fund",
            "Cash",
            "manual",
            1.0,
            vec![
                LotView {
                    account: "Schwab".into(),
                    ..lot(12_000.0, None, "")
                },
                LotView {
                    account: "Fidelity".into(),
                    ..lot(6_000.0, None, "")
                },
            ],
        );
        fund.yield_pct = Some(4.8);
        let on_december_first = |fund: &HoldingView| -> Vec<(String, f64)> {
            let view = PortfolioView {
                view_currency: "USD".into(),
                holdings: vec![fund.clone()],
                ..Default::default()
            };
            expected_payments(&view, "2026-11", dates::parse_iso("2026-12-01").unwrap())
                .into_iter()
                .map(|p| (p.account, p.amount))
                .collect()
        };
        assert_eq!(
            on_december_first(&fund),
            vec![("Fidelity".to_string(), 24.0), ("Schwab".to_string(), 48.0)]
        );
        let paid = |note: &str| crate::valuation::Distribution {
            date: "2026-11-30".into(),
            amount: 48.0,
            kind: "interest".into(),
            note: note.into(),
        };
        // One account's recorded: the other is still asked about.
        fund.distributions = vec![paid("schwab")];
        assert_eq!(
            on_december_first(&fund),
            vec![("Fidelity".to_string(), 24.0)]
        );
        // A payment with no account against it is the whole holding's.
        fund.distributions = vec![paid("")];
        assert!(on_december_first(&fund).is_empty());
        // In one account there is one entry, with no account named.
        let mut single = fund.clone();
        single.distributions.clear();
        single.lots.truncate(1);
        assert_eq!(on_december_first(&single), vec![(String::new(), 48.0)]);
    }

    #[test]
    fn recording_one_account_of_a_holding_with_a_rhythm_leaves_the_others() {
        // A fund with no yield entered, paid monthly in two accounts before.
        let mut fund = holding(
            "Fund",
            "Cash",
            "manual",
            1.0,
            vec![
                LotView {
                    account: "Schwab".into(),
                    ..lot(12_000.0, None, "")
                },
                LotView {
                    account: "Fidelity".into(),
                    ..lot(6_000.0, None, "")
                },
            ],
        );
        let paid = |date: &str, amount: f64, note: &str| crate::valuation::Distribution {
            date: date.into(),
            amount,
            kind: "interest".into(),
            note: note.into(),
        };
        fund.distributions = vec![
            paid("2026-08-31", 72.0, ""),
            paid("2026-09-30", 72.0, ""),
            paid("2026-10-30", 48.0, "Schwab"),
            paid("2026-10-31", 24.0, "Fidelity"),
        ];
        let asked = |fund: &HoldingView, day: &str| -> Vec<(String, String, f64)> {
            let view = PortfolioView {
                view_currency: "USD".into(),
                holdings: vec![fund.clone()],
                ..Default::default()
            };
            expected_payments(&view, "2026-09", dates::parse_iso(day).unwrap())
                .into_iter()
                .map(|p| (p.account, p.month, p.amount))
                .collect()
        };
        // November's is asked about for both, each at its own share.
        assert_eq!(
            asked(&fund, "2026-12-02"),
            vec![
                ("Fidelity".to_string(), "2026-11".to_string(), 24.0),
                ("Schwab".to_string(), "2026-11".to_string(), 48.0)
            ]
        );
        // One of them recorded, even today: the other stays.
        fund.distributions.push(paid("2026-12-02", 49.0, "Schwab"));
        let left = asked(&fund, "2026-12-02");
        assert_eq!(left.len(), 1, "{left:?}");
        assert_eq!(left[0].0, "Fidelity");
        assert_eq!(left[0].2, 24.5);
        // Both recorded: nothing more until the next is due.
        fund.distributions
            .push(paid("2026-12-02", 24.5, "Fidelity"));
        assert!(asked(&fund, "2026-12-02").is_empty());
    }

    #[test]
    fn months_before_this_one_are_empty() {
        let mut bank = holding(
            "Savings",
            "Cash",
            "manual",
            1200.0,
            vec![lot(1.0, None, "")],
        );
        bank.yield_pct = Some(4.0);
        let view = PortfolioView {
            view_currency: "USD".into(),
            holdings: vec![bank],
            ..Default::default()
        };
        let query = IncomeQuery {
            start: Some("2026-09".into()),
            months: 4,
            by: Cut::AssetType,
            hidden: Vec::new(),
            reinvest: false,
        };
        let result = income(&view, &query, dates::parse_iso("2026-11-30").unwrap());
        assert_eq!(
            result.months,
            vec!["2026-09", "2026-10", "2026-11", "2026-12"]
        );
        assert_eq!(result.this_month, Some(2));
        assert_eq!(result.amounts, vec![0.0, 0.0, 4.0, 4.0]);
    }

    #[test]
    fn months_behind_show_what_was_received() {
        let paid = |date: &str, amount: f64| crate::valuation::Distribution {
            date: date.into(),
            amount,
            kind: "dividend".into(),
            note: String::new(),
        };
        // A stock with a yield and two payments recorded, held by two owners.
        let mut stock = holding(
            "AAA",
            "Stocks",
            "ticker",
            100.0,
            vec![lot(30.0, None, "Ann"), lot(10.0, None, "Bo")],
        );
        stock.yield_pct = Some(3.0);
        stock.currency_rate = Some(2.0);
        stock.distributions = vec![
            paid("2026-09-15", 40.0),
            paid("2026-09-30", 8.0),
            paid("2026-11-05", 99.0),
        ];
        // A fund with payments recorded and nothing entered to forecast from.
        let mut fund = holding(
            "Fund",
            "Other",
            "manual",
            500.0,
            vec![lot(1.0, None, "Ann")],
        );
        fund.distributions = vec![paid("2026-10-10", 70.0)];
        let view = PortfolioView {
            view_currency: "USD".into(),
            holdings: vec![stock, fund],
            ..Default::default()
        };
        let query = IncomeQuery {
            start: Some("2026-09".into()),
            months: 4,
            by: Cut::Owner,
            hidden: Vec::new(),
            reinvest: false,
        };
        let result = income(&view, &query, dates::parse_iso("2026-11-30").unwrap());
        let ann = result.groups.iter().find(|g| g.label == "Ann").unwrap();
        // September: three quarters of 48, at 2 to 1. October: the fund.
        // November on is the forecast: 3% of 3,000 a year, a month.
        assert!(close(ann.amounts[0], 72.0));
        assert!(close(ann.amounts[1], 70.0));
        // November has a payment in: that is the month. December is the
        // forecast, and with payments recorded it follows them: nothing was
        // paid in a December, and they come to more than the 3% entered,
        // so no month is given a share of what is left.
        assert!(close(ann.amounts[2], 99.0 * 0.75 * 2.0));
        assert!(close(result.received[2], 99.0 * 2.0));
        assert!(close(ann.amounts[3], 0.0));
        let bo = result.groups.iter().find(|g| g.label == "Bo").unwrap();
        assert!(close(bo.amounts[0], 24.0));
        let rows: Vec<(&str, &str)> = ann
            .holdings
            .iter()
            .map(|h| (h.name.as_str(), h.source.as_str()))
            .collect();
        assert!(rows.contains(&("Fund", "recorded")) && rows.contains(&("AAA", "yield")));
        // The fund still has nothing to forecast from, so it is still asked about.
        assert_eq!(result.missing.len(), 1);
    }
}
