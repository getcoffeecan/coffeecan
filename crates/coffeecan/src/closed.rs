//! Positions that have been sold: what each lot cost, what it fetched and
//! what it paid while it was held, kept after the holding itself is gone.
//!
//! A sale moves a lot, or part of one, to the Closed tab as a row that
//! stands on its own: it carries the holding's name and labels, the account
//! and owner, and the lot's share of every payment recorded while it was
//! held. Nothing else in the sheet is needed to read it later.

use crate::dates;
use crate::model::{self, Book, Holding, Lot};
use crate::performance::{xirr, Flow};
use crate::valuation::PortfolioView;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A lot's share of one payment received while it was held.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ClosedPayment {
    /// `YYYY-MM-DD`.
    pub date: String,
    pub amount: f64,
}

/// A lot that was sold, as the Closed tab holds it. Amounts are in
/// `currency`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ClosedLot {
    /// The holding's symbol or name when it was sold.
    pub holding: String,
    pub name: String,
    pub asset_type: String,
    pub subtype: String,
    pub theme: String,
    pub account: String,
    pub owner: String,
    pub tax_treatment: String,
    pub quantity: f64,
    /// `YYYY-MM-DD`, when it is known.
    pub purchase_date: Option<String>,
    /// What the part sold had cost.
    pub cost: Option<f64>,
    /// `YYYY-MM-DD`.
    pub sale_date: String,
    /// What the sale brought in, in all.
    pub proceeds: f64,
    /// What it paid while held. The sum of `payments` when there are any.
    pub income: f64,
    pub payments: Vec<ClosedPayment>,
    pub currency: String,
    pub note: String,
    /// View currency per unit of `currency`, today. Filled in for the view.
    #[serde(default)]
    pub to_view: Option<f64>,
    /// Where the row stands in the Closed tab, the headings being row 0.
    /// Nothing (0) for a lot that was not read from a spreadsheet.
    #[serde(default)]
    pub row: u32,
    /// How its gain or loss is taxed, where the user said: `short`, `long`
    /// or `exempt` (not counted). Empty for the app's own reading: by how
    /// long it was held, and a home lived in not at all.
    #[serde(default)]
    pub tax_kind: String,
}

/// What can be put right on a sold lot after the sale. Amounts are in the
/// lot's own currency.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ClosedEdit {
    /// How it is sorted and whose it was. Its tax treatment follows the
    /// account when that changes.
    pub asset_type: String,
    pub subtype: String,
    pub theme: String,
    pub account: String,
    pub owner: String,
    pub quantity: f64,
    /// `YYYY-MM-DD`, or none when it is not known.
    pub purchase_date: Option<String>,
    pub cost: Option<f64>,
    /// `YYYY-MM-DD`.
    pub sale_date: String,
    pub proceeds: f64,
    /// What it paid while held, in all.
    pub income: f64,
    pub note: String,
}

/// The row of the Closed tab that `was` is now: the sold lot the app showed,
/// found again among what the spreadsheet holds at this moment. The row it
/// stood on when it still reads the same, else another row that does (rows
/// above it may have been taken out on another device), else none: it has
/// been changed or removed since.
pub fn row_of(closed: &[ClosedLot], was: &ClosedLot) -> Option<u32> {
    let near = |a: f64, b: f64| (a - b).abs() <= 1e-6 * a.abs().max(b.abs()).max(1.0);
    let same = |lot: &&ClosedLot| {
        lot.row > 0
            && lot.holding.trim() == was.holding.trim()
            && lot.sale_date == was.sale_date
            && lot.purchase_date == was.purchase_date
            && lot.account.trim() == was.account.trim()
            && lot.owner.trim() == was.owner.trim()
            && near(lot.quantity, was.quantity)
            && near(lot.proceeds, was.proceeds)
            && match (lot.cost, was.cost) {
                (Some(a), Some(b)) => near(a, b),
                (None, None) => true,
                _ => false,
            }
    };
    let found: Vec<&ClosedLot> = closed.iter().filter(same).collect();
    found
        .iter()
        .find(|lot| lot.row == was.row)
        .or(found.first())
        .map(|lot| lot.row)
}

/// The payments as a cell holds them: `2026-03-01: 45; 2026-09-01: 60`.
pub fn payments_cell(payments: &[ClosedPayment]) -> String {
    payments
        .iter()
        .map(|p| format!("{}: {}", p.date, p.amount))
        .collect::<Vec<_>>()
        .join("; ")
}

/// Reads [`payments_cell`] back. A part that is not a date and an amount is
/// passed over.
pub fn parse_payments(text: &str) -> Vec<ClosedPayment> {
    text.split(';')
        .filter_map(|part| {
            let (date, amount) = part.split_once(':')?;
            let date = date.trim();
            dates::parse_iso(date)?;
            let amount: f64 = amount.trim().replace(',', "").parse().ok()?;
            amount.is_finite().then(|| ClosedPayment {
                date: date.to_string(),
                amount,
            })
        })
        .collect()
}

/// One lot, or part of one, being sold.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Sale {
    pub lot_id: String,
    /// How much of the lot is sold: no more than it holds.
    pub quantity: f64,
    /// What this part fetched, in the holding's currency.
    pub proceeds: f64,
}

/// Amounts that are shares of one sum, each brought down to the cent, with
/// the cents that leaves over given one each to those that lost the most,
/// so that they still add up to the sum (itself to the nearest cent).
pub fn to_cents(amounts: &[f64]) -> Vec<f64> {
    let total = (amounts.iter().sum::<f64>() * 100.0).round() as i64;
    let mut cents: Vec<i64> = amounts
        .iter()
        .map(|amount| (amount * 100.0 + 1e-6).floor() as i64)
        .collect();
    let mut order: Vec<usize> = (0..amounts.len()).collect();
    let lost = |i: usize| amounts[i] * 100.0 - (amounts[i] * 100.0 + 1e-6).floor();
    order.sort_by(|a, b| lost(*b).total_cmp(&lost(*a)));
    let mut over = total - cents.iter().sum::<i64>();
    for i in order.into_iter().cycle().take(over.unsigned_abs() as usize) {
        cents[i] += over.signum();
        over -= over.signum();
    }
    cents.into_iter().map(|c| c as f64 / 100.0).collect()
}

/// How much of a holding was held on `day`: the lots it has now that were
/// bought by then, and what has since been sold but was still held. A lot
/// with no purchase date counts as held all along.
pub fn held_on(lots: &[(f64, Option<i64>)], sold: &[(f64, Option<i64>, i64)], day: i64) -> f64 {
    let open: f64 = lots
        .iter()
        .filter(|(_, bought)| bought.is_none_or(|b| b <= day))
        .map(|(quantity, _)| quantity)
        .sum();
    let gone: f64 = sold
        .iter()
        .filter(|(_, bought, sale)| bought.is_none_or(|b| b <= day) && day < *sale)
        .map(|(quantity, _, _)| quantity)
        .sum();
    open + gone
}

/// To the cent: a share of an amount has no end otherwise.
fn cents(amount: f64) -> f64 {
    (amount * 100.0).round() / 100.0
}

/// The rows for the Closed tab when `sales` of `holding` are made on
/// `date`: each with the lot's share of what the holding is recorded as
/// having paid between its purchase and the sale.
pub fn closed_rows(
    book: &Book,
    holding: &Holding,
    sales: &[(&Lot, f64, f64)],
    date: &str,
    note: &str,
) -> Vec<ClosedLot> {
    let key = model::normalize_key(&holding.key);
    let day_of = |text: Option<&str>| text.and_then(dates::parse_iso);
    let sale_day = dates::parse_iso(date).unwrap_or(i64::MAX);
    // The accounts a payment can be recorded for, in lower case.
    let lower = |name: &str| name.trim().to_lowercase();
    let known: std::collections::HashSet<String> = book
        .accounts
        .iter()
        .map(|a| lower(&a.name))
        .chain(
            book.holdings
                .iter()
                .flat_map(|h| h.lots.iter().map(|l| lower(&l.account))),
        )
        .chain(book.closed.iter().map(|c| lower(&c.account)))
        .filter(|name| !name.is_empty())
        .collect();
    sales
        .iter()
        .map(|(lot, quantity, proceeds)| {
            let bought = day_of(lot.purchase_date.as_deref());
            let whole = lot.quantity.unwrap_or(0.0);
            let part = if whole != 0.0 { quantity / whole } else { 0.0 };
            let payments: Vec<ClosedPayment> = book
                .distributions
                .iter()
                .filter(|d| model::normalize_key(&d.holding) == key)
                .filter_map(|d| {
                    let day = dates::parse_iso(&d.date)?;
                    if bought.is_some_and(|b| day < b) || day > sale_day {
                        return None;
                    }
                    // A payment recorded for an account is shared within
                    // that account, and is none of a lot held elsewhere.
                    let account = Some(lower(&d.note)).filter(|name| known.contains(name));
                    let within = |name: &str| account.as_deref().is_none_or(|a| lower(name) == a);
                    if !within(&lot.account) {
                        return None;
                    }
                    let lots: Vec<(f64, Option<i64>)> = holding
                        .lots
                        .iter()
                        .filter(|l| within(&l.account))
                        .map(|l| {
                            (
                                l.quantity.unwrap_or(0.0),
                                day_of(l.purchase_date.as_deref()),
                            )
                        })
                        .collect();
                    let sold: Vec<(f64, Option<i64>, i64)> = book
                        .closed
                        .iter()
                        .filter(|c| model::normalize_key(&c.holding) == key && within(&c.account))
                        .filter_map(|c| {
                            Some((
                                c.quantity,
                                day_of(c.purchase_date.as_deref()),
                                dates::parse_iso(&c.sale_date)?,
                            ))
                        })
                        .collect();
                    let held = held_on(&lots, &sold, day);
                    (held > 0.0).then(|| ClosedPayment {
                        date: d.date.clone(),
                        amount: cents(d.amount * quantity / held),
                    })
                })
                .collect();
            ClosedLot {
                holding: holding.key.clone(),
                name: holding.name.clone(),
                asset_type: holding.asset_type.clone(),
                subtype: holding.subtype.clone(),
                theme: holding.theme.clone(),
                account: lot.account.clone(),
                owner: lot.owner.clone(),
                tax_treatment: lot.tax_treatment.clone(),
                quantity: *quantity,
                purchase_date: lot.purchase_date.clone(),
                cost: lot.cost_basis.map(|c| cents(c * part)),
                sale_date: date.to_string(),
                proceeds: *proceeds,
                income: payments.iter().map(|p| p.amount).sum(),
                payments,
                currency: holding.currency.clone(),
                note: note.trim().to_string(),
                to_view: None,
                row: 0,
                tax_kind: String::new(),
            }
        })
        .collect()
}

/// A way to group what was sold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum ClosedCut {
    Holding,
    AssetType,
    Subtype,
    Theme,
    Account,
    Owner,
    Tax,
    /// The year of the sale.
    Year,
}

/// The figures for a set of sold lots, in the view currency at today's
/// exchange rates.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ClosedMeasure {
    pub lots: u32,
    /// Lots with a cost and a purchase date, which the returns are over.
    pub measured: u32,
    pub cost: f64,
    pub proceeds: f64,
    pub income: f64,
    /// Proceeds and income less cost, over the measured lots.
    pub gain: f64,
    pub simple_pct: Option<f64>,
    /// The money-weighted return, as a percent a year.
    pub annual_pct: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ClosedRow {
    pub lot: ClosedLot,
    /// Days from purchase to sale, when both are known.
    pub days: Option<u32>,
    pub measure: ClosedMeasure,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ClosedGroup {
    pub label: String,
    pub measure: ClosedMeasure,
    /// Latest sale first.
    pub rows: Vec<ClosedRow>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ClosedReport {
    pub total: ClosedMeasure,
    /// Largest gain first.
    pub groups: Vec<ClosedGroup>,
    /// How many sold lots there are before the search narrows them.
    pub all: u32,
}

/// What the sold lots are narrowed to: for each kind of label, the ones
/// picked. None picked of a kind is every one of it; an empty label is a lot
/// that has none.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ClosedFilter {
    pub asset_types: Vec<String>,
    pub subtypes: Vec<String>,
    pub themes: Vec<String>,
    pub accounts: Vec<String>,
    pub owners: Vec<String>,
    pub taxes: Vec<String>,
}

impl ClosedFilter {
    fn shows(&self, lot: &ClosedLot) -> bool {
        let among = |picked: &[String], label: &str| {
            picked.is_empty() || picked.iter().any(|p| p.trim() == label.trim())
        };
        among(&self.asset_types, &lot.asset_type)
            && among(&self.subtypes, &lot.subtype)
            && among(&self.themes, &lot.theme)
            && among(&self.accounts, &lot.account)
            && among(&self.owners, &lot.owner)
            && among(&self.taxes, &lot.tax_treatment)
    }
}

/// The dated money of one sold lot, in the view currency: cost out, what it
/// paid and what it fetched back. `None` without a cost, a purchase date or
/// an exchange rate.
fn flows(lot: &ClosedLot) -> Option<Vec<Flow>> {
    let rate = lot.to_view?;
    let cost = lot.cost.filter(|c| *c > 0.0)?;
    let bought = lot.purchase_date.as_deref().and_then(dates::parse_iso)?;
    let sold = dates::parse_iso(&lot.sale_date)?;
    let mut flows = vec![Flow {
        day: bought,
        amount: -cost * rate,
    }];
    if lot.payments.is_empty() {
        // Only a total is known: it counts on the day of the sale.
        if lot.income != 0.0 {
            flows.push(Flow {
                day: sold,
                amount: lot.income * rate,
            });
        }
    } else {
        flows.extend(lot.payments.iter().filter_map(|p| {
            Some(Flow {
                day: dates::parse_iso(&p.date)?,
                amount: p.amount * rate,
            })
        }));
    }
    flows.push(Flow {
        day: sold,
        amount: lot.proceeds * rate,
    });
    Some(flows)
}

/// The sums and returns of some sold lots taken together, as a row of the
/// report has them: for the lots of one thing sold on one day, say.
pub fn measure_of(lots: &[ClosedLot]) -> ClosedMeasure {
    measure(&lots.iter().collect::<Vec<_>>())
}

fn measure(lots: &[&ClosedLot]) -> ClosedMeasure {
    let mut result = ClosedMeasure {
        lots: lots.len() as u32,
        ..Default::default()
    };
    let mut all: Vec<Flow> = Vec::new();
    // Whether anything among them was held a year or more.
    let mut a_year = false;
    for lot in lots {
        let rate = lot.to_view.unwrap_or(0.0);
        result.proceeds += lot.proceeds * rate;
        result.income += lot.income * rate;
        if let Some(own) = flows(lot) {
            result.measured += 1;
            result.cost += lot.cost.unwrap_or(0.0) * rate;
            result.gain += (lot.proceeds + lot.income - lot.cost.unwrap_or(0.0)) * rate;
            all.extend(own);
            a_year |= lot
                .purchase_date
                .as_deref()
                .and_then(dates::parse_iso)
                .zip(dates::parse_iso(&lot.sale_date))
                .is_some_and(|(bought, sold)| sold - bought >= 365);
        }
    }
    result.simple_pct = (result.cost > 0.0).then(|| result.gain / result.cost * 100.0);
    // A return over a few months, stretched to a year, says more than was
    // earned: it is given only where something was held a year or more.
    result.annual_pct = a_year.then(|| xirr(&all).map(|r| r * 100.0)).flatten();
    result
}

fn label(lot: &ClosedLot, by: ClosedCut) -> String {
    match by {
        ClosedCut::Holding if lot.name.trim().is_empty() => lot.holding.trim().to_string(),
        ClosedCut::Holding => lot.name.trim().to_string(),
        ClosedCut::AssetType => lot.asset_type.trim().to_string(),
        ClosedCut::Subtype => lot.subtype.trim().to_string(),
        ClosedCut::Theme => lot.theme.trim().to_string(),
        ClosedCut::Account => lot.account.trim().to_string(),
        ClosedCut::Owner => lot.owner.trim().to_string(),
        ClosedCut::Tax => lot.tax_treatment.trim().to_string(),
        ClosedCut::Year => lot.sale_date.chars().take(4).collect(),
    }
}

/// What was sold, grouped, with returns. `search` keeps the lots whose name,
/// labels, account, owner, dates or note contain every word of it; `owner`
/// keeps one owner's; `only` the labels picked.
pub fn report(
    view: &PortfolioView,
    by: ClosedCut,
    search: &str,
    owner: Option<&str>,
    only: &ClosedFilter,
) -> ClosedReport {
    let words: Vec<String> = search
        .split_whitespace()
        .map(|w| w.to_lowercase())
        .collect();
    let kept: Vec<&ClosedLot> = view
        .closed
        .iter()
        .filter(|lot| owner.is_none_or(|o| lot.owner.trim() == o.trim()))
        .filter(|lot| only.shows(lot))
        .filter(|lot| {
            let text = [
                lot.holding.as_str(),
                &lot.name,
                &lot.asset_type,
                &lot.subtype,
                &lot.theme,
                &lot.account,
                &lot.owner,
                &lot.tax_treatment,
                &lot.sale_date,
                lot.purchase_date.as_deref().unwrap_or(""),
                &lot.note,
            ]
            .join(" ")
            .to_lowercase();
            words.iter().all(|w| text.contains(w))
        })
        .collect();
    let mut by_label: BTreeMap<String, Vec<&ClosedLot>> = BTreeMap::new();
    for lot in &kept {
        by_label.entry(label(lot, by)).or_default().push(lot);
    }
    let mut groups: Vec<ClosedGroup> = by_label
        .into_iter()
        .map(|(label, mut lots)| {
            lots.sort_by(|a, b| b.sale_date.cmp(&a.sale_date).then(a.name.cmp(&b.name)));
            ClosedGroup {
                label,
                measure: measure(&lots),
                rows: lots
                    .iter()
                    .map(|lot| ClosedRow {
                        lot: (*lot).clone(),
                        days: lot
                            .purchase_date
                            .as_deref()
                            .and_then(dates::parse_iso)
                            .zip(dates::parse_iso(&lot.sale_date))
                            .map(|(bought, sold)| (sold - bought).max(0) as u32),
                        measure: measure(&[lot]),
                    })
                    .collect(),
            }
        })
        .collect();
    if by == ClosedCut::Year {
        groups.sort_by(|a, b| b.label.cmp(&a.label));
    } else {
        groups.sort_by(|a, b| {
            b.measure
                .gain
                .total_cmp(&a.measure.gain)
                .then_with(|| a.label.cmp(&b.label))
        });
    }
    ClosedReport {
        total: measure(&kept),
        groups,
        all: view.closed.len() as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    fn sold(
        name: &str,
        kind: &str,
        bought: Option<&str>,
        cost: Option<f64>,
        date: &str,
        proceeds: f64,
    ) -> ClosedLot {
        ClosedLot {
            holding: name.into(),
            name: name.into(),
            asset_type: kind.into(),
            quantity: 10.0,
            purchase_date: bought.map(str::to_string),
            cost,
            sale_date: date.into(),
            proceeds,
            currency: "USD".into(),
            to_view: Some(1.0),
            ..Default::default()
        }
    }

    #[test]
    fn a_sold_lot_is_measured_from_purchase_to_sale_with_what_it_paid() {
        // 1,000 in, 50 a year later, 1,160 back after two years.
        let mut lot = sold(
            "AAA",
            "Stocks",
            Some("2024-01-01"),
            Some(1000.0),
            "2026-01-01",
            1160.0,
        );
        lot.payments = vec![ClosedPayment {
            date: "2025-01-01".into(),
            amount: 50.0,
        }];
        lot.income = 50.0;
        // A loss, and one with no cost that cannot be measured.
        let loser = sold(
            "BBB",
            "Crypto",
            Some("2025-01-01"),
            Some(500.0),
            "2025-07-01",
            400.0,
        );
        let unknown = sold("CCC", "Stocks", None, None, "2026-03-01", 300.0);
        let view = PortfolioView {
            closed: vec![lot, loser, unknown],
            ..Default::default()
        };
        let all = report(
            &view,
            ClosedCut::Holding,
            "",
            None,
            &ClosedFilter::default(),
        );
        assert_eq!((all.total.lots, all.total.measured, all.all), (3, 2, 3));
        assert!(close(all.total.cost, 1500.0));
        assert!(close(all.total.proceeds, 1860.0));
        assert!(close(all.total.income, 50.0));
        // 210 on the first, minus 100 on the second.
        assert!(close(all.total.gain, 110.0));
        // Largest gain first.
        let names: Vec<&str> = all.groups.iter().map(|g| g.label.as_str()).collect();
        assert_eq!(names, vec!["AAA", "CCC", "BBB"]);
        let first = &all.groups[0].rows[0];
        assert_eq!(first.days, Some(731));
        assert!(close(first.measure.simple_pct.unwrap(), 21.0));
        // 21% over two years with a payment halfway: a little over 10% a year.
        let yearly = first.measure.annual_pct.unwrap();
        assert!(yearly > 10.0 && yearly < 10.5, "{yearly}");
        assert!(all.groups[1].rows[0].measure.simple_pct.is_none());

        // By year, latest first; and a search narrows it.
        let years = report(&view, ClosedCut::Year, "", None, &ClosedFilter::default());
        let labels: Vec<&str> = years.groups.iter().map(|g| g.label.as_str()).collect();
        assert_eq!(labels, vec!["2026", "2025"]);
        let found = report(
            &view,
            ClosedCut::AssetType,
            "crypto 2025",
            None,
            &ClosedFilter::default(),
        );
        assert_eq!((found.total.lots, found.all), (1, 3));
        assert!(close(found.total.gain, -100.0));
    }

    #[test]
    fn held_under_a_year_has_no_yearly_return() {
        let short = sold(
            "AAA",
            "Stocks",
            Some("2025-01-01"),
            Some(1000.0),
            "2025-07-01",
            1100.0,
        );
        let long = sold(
            "BBB",
            "Stocks",
            Some("2024-01-01"),
            Some(1000.0),
            "2025-01-01",
            1100.0,
        );
        let alone = measure(&[&short]);
        assert!(close(alone.simple_pct.unwrap(), 10.0));
        assert!(alone.annual_pct.is_none());
        assert!(measure(&[&long]).annual_pct.is_some());
        // Together they have one, since one of them was held a year.
        assert!(measure(&[&short, &long]).annual_pct.is_some());
    }

    #[test]
    fn a_sold_lot_is_found_again_by_what_it_says() {
        let lot = |row: u32, name: &str, proceeds: f64| ClosedLot {
            row,
            ..sold(
                name,
                "Stocks",
                Some("2024-01-01"),
                Some(100.0),
                "2025-01-01",
                proceeds,
            )
        };
        let now = vec![
            lot(1, "AAA", 150.0),
            lot(2, "BBB", 80.0),
            lot(3, "BBB", 80.0),
        ];
        // Where it stood, when it still reads the same.
        assert_eq!(row_of(&now, &lot(3, "BBB", 80.0)), Some(3));
        // A row above was taken out elsewhere: the app saw it one lower.
        assert_eq!(row_of(&now, &lot(2, "AAA", 150.0)), Some(1));
        // Changed or gone since it was read.
        assert_eq!(row_of(&now, &lot(1, "AAA", 151.0)), None);
        assert_eq!(row_of(&now, &lot(4, "CCC", 10.0)), None);
        // A lot that never stood in a spreadsheet is no row.
        assert_eq!(row_of(&[lot(0, "AAA", 150.0)], &lot(0, "AAA", 150.0)), None);
    }

    #[test]
    fn labels_picked_narrow_what_was_sold() {
        let mut a = sold(
            "AAA",
            "Stocks",
            Some("2024-01-01"),
            Some(100.0),
            "2025-01-01",
            150.0,
        );
        a.theme = "Growth".into();
        a.account = "First".into();
        let mut b = sold(
            "BBB",
            "Crypto",
            Some("2024-01-01"),
            Some(100.0),
            "2025-01-01",
            80.0,
        );
        b.account = "Second".into();
        let c = sold(
            "CCC",
            "Stocks",
            Some("2024-01-01"),
            Some(100.0),
            "2025-01-01",
            110.0,
        );
        let view = PortfolioView {
            closed: vec![a, b, c],
            ..Default::default()
        };
        let pick = |only: ClosedFilter| {
            let found = report(&view, ClosedCut::Holding, "", None, &only);
            let mut names: Vec<String> = found.groups.iter().map(|g| g.label.clone()).collect();
            names.sort();
            (names.join(" "), found.total.gain, found.all)
        };
        // One label of a kind; the total is of what is shown.
        let stocks = pick(ClosedFilter {
            asset_types: vec!["Stocks".into()],
            ..Default::default()
        });
        assert_eq!((stocks.0.as_str(), stocks.2), ("AAA CCC", 3));
        assert!(close(stocks.1, 60.0));
        // Several of a kind add up; an empty label is what has none.
        let accounts = pick(ClosedFilter {
            accounts: vec!["Second".into(), "".into()],
            ..Default::default()
        });
        assert_eq!(accounts.0, "BBB CCC");
        // Two kinds must both hold.
        let both = pick(ClosedFilter {
            asset_types: vec!["Stocks".into()],
            themes: vec!["Growth".into()],
            ..Default::default()
        });
        assert_eq!(both.0, "AAA");
    }

    #[test]
    fn shares_of_a_sum_are_whole_cents_that_still_add_up() {
        // 1,000,000.01 over three lots of 1, 1 and 1.
        let third = 1_000_000.01 / 3.0;
        let shares = to_cents(&[third, third, third]);
        assert_eq!(shares, [333_333.34, 333_333.34, 333_333.33]);
        let uneven = to_cents(&[406_932.418_652_85, 93_067.581_347_15]);
        assert_eq!(uneven, [406_932.42, 93_067.58]);
        assert_eq!(to_cents(&[12.5, 7.25]), [12.5, 7.25]);
        assert!(to_cents(&[]).is_empty());
    }

    #[test]
    fn payments_are_read_from_and_written_to_a_cell() {
        let payments = parse_payments("2026-03-01: 45; 2026-09-01:60.5; nonsense; 2026-13-01: 5");
        assert_eq!(payments.len(), 2);
        assert_eq!(payments_cell(&payments), "2026-03-01: 45; 2026-09-01: 60.5");
    }

    #[test]
    fn what_was_held_counts_what_has_since_been_sold() {
        let lots = [(30.0, Some(100)), (10.0, Some(300))];
        let sold = [(20.0, Some(50), 250)];
        assert!(close(held_on(&lots, &sold, 200), 50.0));
        // After the sale, and after the second purchase.
        assert!(close(held_on(&lots, &sold, 300), 40.0));
        assert!(close(held_on(&lots, &sold, 60), 20.0));
    }
}
