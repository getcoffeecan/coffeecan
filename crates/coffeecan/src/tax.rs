//! An estimate of US federal income tax for a year, from what the portfolio
//! is expected to pay and a few figures the user types.
//!
//! It covers the ordinary brackets, the lower rates on long-term gains and
//! qualified dividends, the net investment income tax and the foreign earned
//! income exclusion. It leaves out state tax, payroll tax, the alternative
//! minimum tax, credits and everything else: an estimate, not a return.
//!
//! The figures for a year come from the Internal Revenue Service: for 2026,
//! Revenue Procedure 2025-32. A new year needs a new table here.

use crate::income::{self, IncomeQuery};
use crate::performance::Cut;
use crate::valuation::{HoldingView, PortfolioView};
use serde::{Deserialize, Serialize};

/// How a return is filed, as the Settings tab holds it.
pub const SINGLE: &str = "single";
pub const JOINT: &str = "joint";
pub const HEAD: &str = "head";

/// How a holding's income is taxed, when the user says so (Holdings column
/// Taxed as). Empty lets the app decide from what the holding is.
pub const TAX_KINDS: &[&str] = &["", "qualified", "ordinary", "exempt"];

/// What the user types: kept in the Settings tab, one row each.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct TaxInputs {
    /// `single`, `joint` or `head`.
    pub filing_status: String,
    /// Wages and other earned income for the year, before tax.
    pub earned: f64,
    pub spouse_earned: f64,
    /// The earned income is earned abroad and qualifies for the exclusion.
    pub earned_foreign: bool,
    pub spouse_earned_foreign: bool,
    /// Gains realised in the year, or losses as negative amounts.
    pub short_term_gains: f64,
    pub long_term_gains: f64,
    /// The calendar year the two gains are of. Nothing (0) when it was never
    /// said: figures typed before the app kept the year.
    #[serde(default)]
    pub gains_year: u32,
    /// Itemised deductions. `None` takes the standard deduction.
    pub deduction: Option<f64>,
}

impl Default for TaxInputs {
    fn default() -> Self {
        TaxInputs {
            filing_status: SINGLE.to_string(),
            earned: 0.0,
            spouse_earned: 0.0,
            earned_foreign: false,
            spouse_earned_foreign: false,
            short_term_gains: 0.0,
            long_term_gains: 0.0,
            gains_year: 0,
            deduction: None,
        }
    }
}

/// The keys of the Settings rows the inputs are kept in.
pub mod key {
    pub const FILING_STATUS: &str = "tax_filing_status";
    pub const EARNED: &str = "tax_earned";
    pub const SPOUSE_EARNED: &str = "tax_spouse_earned";
    pub const EARNED_FOREIGN: &str = "tax_earned_foreign";
    pub const SPOUSE_EARNED_FOREIGN: &str = "tax_spouse_earned_foreign";
    pub const SHORT_TERM_GAINS: &str = "tax_short_term_gains";
    pub const LONG_TERM_GAINS: &str = "tax_long_term_gains";
    pub const GAINS_YEAR: &str = "tax_gains_year";
    pub const DEDUCTION: &str = "tax_deduction";
}

/// One filing status in one year.
struct Table {
    /// Where each rate starts, lowest first: taxable income and the rate.
    brackets: [(f64, f64); 7],
    standard_deduction: f64,
    /// Long-term gains and qualified dividends: taxed at 0% up to the
    /// first, 15% up to the second, 20% above.
    gains_zero_to: f64,
    gains_fifteen_to: f64,
    /// Net investment income tax: income above this is in reach.
    investment_threshold: f64,
}

/// The year the tables are for.
pub const YEAR: u32 = 2026;
/// The most earned income abroad one person can exclude.
const FOREIGN_EXCLUSION: f64 = 132_900.0;
const INVESTMENT_RATE: f64 = 0.038;
/// The most net capital loss a year's other income can be reduced by. The
/// rest is carried to later years.
const LOSS_LIMIT: f64 = 3_000.0;

const fn rates(starts: [f64; 6]) -> [(f64, f64); 7] {
    [
        (0.0, 0.10),
        (starts[0], 0.12),
        (starts[1], 0.22),
        (starts[2], 0.24),
        (starts[3], 0.32),
        (starts[4], 0.35),
        (starts[5], 0.37),
    ]
}

fn table(status: &str) -> Table {
    match status {
        JOINT => Table {
            brackets: rates([
                24_800.0, 100_800.0, 211_400.0, 403_550.0, 512_450.0, 768_700.0,
            ]),
            standard_deduction: 32_200.0,
            gains_zero_to: 98_900.0,
            gains_fifteen_to: 613_700.0,
            investment_threshold: 250_000.0,
        },
        HEAD => Table {
            brackets: rates([
                17_700.0, 67_450.0, 105_700.0, 201_750.0, 256_200.0, 640_600.0,
            ]),
            standard_deduction: 24_150.0,
            gains_zero_to: 66_200.0,
            gains_fifteen_to: 579_600.0,
            investment_threshold: 200_000.0,
        },
        _ => Table {
            brackets: rates([
                12_400.0, 50_400.0, 105_700.0, 201_775.0, 256_225.0, 640_600.0,
            ]),
            standard_deduction: 16_100.0,
            gains_zero_to: 49_450.0,
            gains_fifteen_to: 545_500.0,
            investment_threshold: 200_000.0,
        },
    }
}

/// The filing status as the tables know it: anything unknown is single.
pub fn clean_status(status: &str) -> &'static str {
    match status.trim().to_ascii_lowercase().as_str() {
        JOINT | "married filing jointly" | "married" => JOINT,
        HEAD | "head of household" => HEAD,
        _ => SINGLE,
    }
}

/// Tax on `income` of ordinary taxable income.
fn bracket_tax(table: &Table, income: f64) -> f64 {
    let mut tax = 0.0;
    for (index, (start, rate)) in table.brackets.iter().enumerate() {
        let end = table
            .brackets
            .get(index + 1)
            .map_or(f64::INFINITY, |next| next.0);
        tax += (income.min(end) - start).max(0.0) * rate;
    }
    tax
}

/// The rate on the next unit of ordinary income, as a fraction.
fn bracket_rate(table: &Table, income: f64) -> f64 {
    table
        .brackets
        .iter()
        .rev()
        .find(|(start, _)| income >= *start)
        .map_or(0.10, |(_, rate)| *rate)
}

/// Tax on `gains` taxed at the lower rates, which sit on top of `below`.
fn gains_tax(table: &Table, below: f64, gains: f64) -> f64 {
    let top = below + gains;
    let slice = |low: f64, high: f64| (top.min(high) - below.max(low)).max(0.0);
    0.15 * slice(table.gains_zero_to, table.gains_fifteen_to)
        + 0.20 * slice(table.gains_fifteen_to, f64::INFINITY)
}

/// What the portfolio is expected to pay in a year, by how it is taxed, in
/// the view currency.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct PortfolioIncome {
    pub interest: f64,
    pub rent: f64,
    pub ordinary_dividends: f64,
    pub qualified_dividends: f64,
    /// Marked tax-exempt, in a taxable account: not taxed, not counted.
    pub exempt: f64,
    /// Paid inside tax-deferred and tax-free accounts: not taxed now.
    pub sheltered: f64,
    /// Largest first.
    pub rows: Vec<TaxedIncome>,
    /// What makes up `sheltered`, holding by holding, largest first. Their
    /// line is `sheltered`.
    pub sheltered_rows: Vec<TaxedIncome>,
    /// The same rows under the line each is counted on, in the order of
    /// [`LINES`]; a line with nothing on it is left out.
    pub groups: Vec<TaxedGroup>,
}

/// The lines portfolio income is counted on, in the order they are shown:
/// what is taxed at the ordinary rates, then at the lower ones, then not at all.
pub const LINES: &[&str] = &[
    "interest",
    "rent",
    "ordinary_dividends",
    "qualified_dividends",
    "exempt",
];

/// The holdings whose income is counted on one line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct TaxedGroup {
    /// One of [`LINES`].
    pub line: String,
    /// `ordinary`, `lower` or `none`: the rates the line is taxed at.
    pub rates: String,
    pub total: f64,
    /// Largest first.
    pub rows: Vec<TaxedIncome>,
}

/// One holding's taxable income for the year.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct TaxedIncome {
    pub holding_id: String,
    pub name: String,
    pub amount: f64,
    /// `interest`, `rent`, `ordinary_dividends`, `qualified_dividends` or
    /// `exempt`.
    pub line: String,
    /// What the user said of how it is taxed (one of [`TAX_KINDS`]); empty
    /// when the line is the app's own reading of what the holding is.
    pub tax_kind: String,
    /// The line it would be on if the user had said nothing.
    pub usual: String,
    /// Whether what it pays can be qualified dividends at all: interest
    /// and rent cannot, whatever is said.
    pub can_qualify: bool,
    /// The kinds the user may say of it ([`TAX_KINDS`]), the app's own
    /// reading (empty) first: only those that would change its line, and
    /// the one it has.
    pub choices: Vec<String>,
}

/// The kinds worth offering for a holding: saying "ordinary" of interest
/// changes nothing, and "qualified" of it means nothing.
fn choices(usual: &str, can_qualify: bool, said: &str) -> Vec<String> {
    let mut kinds = vec![""];
    if can_qualify && usual != "qualified_dividends" {
        kinds.push("qualified");
    }
    if usual == "qualified_dividends" {
        kinds.push("ordinary");
    }
    kinds.push("exempt");
    if !kinds.contains(&said) && TAX_KINDS.contains(&said) {
        kinds.push(said);
    }
    kinds.into_iter().map(str::to_string).collect()
}

/// Whether a holding's income can be qualified dividends: what a share or a
/// fund pays, or income typed by hand for something that is not property,
/// cash or a bond. Interest and rent never are.
fn can_qualify(holding: &HoldingView, source: &str) -> bool {
    let kind = holding.asset_type.trim().to_ascii_lowercase();
    match source {
        "dividend" | "yield" => true,
        "income" => !matches!(kind.as_str(), "real estate" | "cash" | "bonds"),
        _ => false,
    }
}

/// The line a holding's income goes on. `source` is how the income view
/// says it pays.
fn line_for(holding: &HoldingView, source: &str) -> &'static str {
    line_as(holding, source, holding.tax_kind.as_str())
}

/// The line for a holding's income if the user had said `kind` of it.
fn line_as(holding: &HoldingView, source: &str, kind: &str) -> &'static str {
    let dividend = matches!(source, "dividend" | "yield");
    match kind {
        "exempt" => "exempt",
        // Said of interest or rent it means nothing, and is passed over.
        "qualified" if can_qualify(holding, source) => "qualified_dividends",
        "ordinary" if dividend => "ordinary_dividends",
        // Left to the app: shares pay qualified dividends, the rest is
        // ordinary income of one kind or another.
        "" if dividend && holding.asset_type.trim().eq_ignore_ascii_case("stocks") => {
            "qualified_dividends"
        }
        _ if dividend => "ordinary_dividends",
        _ if matches!(source, "rent" | "income") => "rent",
        _ => "interest",
    }
}

/// The next twelve months of income, sorted into tax lines. Income in
/// accounts that are not taxable is set aside.
pub fn portfolio_income(view: &PortfolioView, reinvest: bool, today: i64) -> PortfolioIncome {
    let query = IncomeQuery {
        start: None,
        months: 12,
        by: Cut::Tax,
        hidden: Vec::new(),
        reinvest,
    };
    let mut result = PortfolioIncome::default();
    for group in income::income(view, &query, today).groups {
        // No account, or a taxable one.
        let taxable = group.label.is_empty() || group.label.eq_ignore_ascii_case("taxable");
        if !taxable {
            result.sheltered += group.total;
            for row in group.holdings.into_iter().filter(|r| r.total != 0.0) {
                result.sheltered_rows.push(TaxedIncome {
                    holding_id: row.holding_id,
                    name: row.name,
                    amount: row.total,
                    line: "sheltered".to_string(),
                    tax_kind: String::new(),
                    usual: "sheltered".to_string(),
                    can_qualify: false,
                    choices: Vec::new(),
                });
            }
            continue;
        }
        for row in group.holdings {
            if row.total == 0.0 {
                continue;
            }
            let Some(holding) = view.holdings.iter().find(|h| h.id == row.holding_id) else {
                continue;
            };
            let line = line_for(holding, &row.source);
            match line {
                "exempt" => result.exempt += row.total,
                "qualified_dividends" => result.qualified_dividends += row.total,
                "ordinary_dividends" => result.ordinary_dividends += row.total,
                "rent" => result.rent += row.total,
                _ => result.interest += row.total,
            }
            result.rows.push(TaxedIncome {
                holding_id: row.holding_id,
                name: row.name,
                amount: row.total,
                line: line.to_string(),
                tax_kind: holding.tax_kind.clone(),
                usual: line_as(holding, &row.source, "").to_string(),
                can_qualify: can_qualify(holding, &row.source),
                choices: choices(
                    line_as(holding, &row.source, ""),
                    can_qualify(holding, &row.source),
                    holding.tax_kind.as_str(),
                ),
            });
        }
    }
    result.rows.sort_by(|a, b| {
        b.amount
            .total_cmp(&a.amount)
            .then_with(|| a.name.cmp(&b.name))
    });
    result.sheltered_rows.sort_by(|a, b| {
        b.amount
            .total_cmp(&a.amount)
            .then_with(|| a.name.cmp(&b.name))
    });
    result.groups = LINES
        .iter()
        .filter_map(|line| {
            let rows: Vec<TaxedIncome> = result
                .rows
                .iter()
                .filter(|r| r.line == *line)
                .cloned()
                .collect();
            (!rows.is_empty()).then(|| TaxedGroup {
                line: line.to_string(),
                rates: match *line {
                    "qualified_dividends" => "lower",
                    "exempt" => "none",
                    _ => "ordinary",
                }
                .to_string(),
                total: rows.iter().map(|r| r.amount).sum(),
                rows,
            })
        })
        .collect();
    result
}

/// The estimate, line by line.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct TaxEstimate {
    pub year: u32,
    /// The filing status used: `single`, `joint` or `head`.
    pub filing_status: String,
    pub income: PortfolioIncome,
    pub earned: f64,
    /// As typed: a loss is negative.
    pub short_term_gains: f64,
    pub long_term_gains: f64,
    /// What is taxed once losses of one kind are set against gains of the
    /// other: never negative.
    pub net_short_term: f64,
    pub net_long_term: f64,
    /// A net loss taken off other income this year, up to the yearly limit.
    pub loss_deducted: f64,
    /// The rest of a net loss, carried to later years.
    pub loss_carried: f64,
    /// Taxed at the ordinary rates, before any exclusion or deduction.
    pub ordinary_income: f64,
    /// Long-term gains and qualified dividends.
    pub preferential_income: f64,
    pub gross_income: f64,
    /// Foreign earned income left out of the tax.
    pub excluded: f64,
    pub adjusted_gross_income: f64,
    pub deduction: f64,
    pub deduction_is_standard: bool,
    pub taxable_income: f64,
    pub taxable_ordinary: f64,
    pub ordinary_tax: f64,
    pub preferential_tax: f64,
    pub investment_tax: f64,
    pub total_tax: f64,
    pub net_income: f64,
    /// Total tax over gross income, as a percent.
    pub effective_pct: Option<f64>,
    /// The rate on the next unit of ordinary income, as a percent.
    pub marginal_pct: f64,
    /// The calendar year it is now, when the estimate was asked for with
    /// one ([`estimate_in`]); else the tables' year.
    pub this_year: u32,
    /// The tables are an earlier year's than it is now.
    pub tables_stale: bool,
    /// The year the typed gains were of, when that year is over: they are
    /// not counted.
    pub gains_passed_over: Option<u32>,
    /// The part of `short_term_gains` and `long_term_gains` that was typed:
    /// the rest is the year's sales from the sold lots.
    pub other_short_term: f64,
    pub other_long_term: f64,
}

/// The estimate as [`estimate`] gives it, in the calendar year `this_year`:
/// the year's sales (`sold`) are counted, and what is typed is on top of
/// them, for gains and losses the app has no sale of. Gains typed for an
/// earlier year are not counted, and tables of an earlier year are said to
/// be.
pub fn estimate_in(
    inputs: &TaxInputs,
    income: PortfolioIncome,
    this_year: u32,
    sold: &Realised,
) -> TaxEstimate {
    let over = inputs.gains_year != 0 && inputs.gains_year < this_year;
    let finite = |value: f64| if value.is_finite() { value } else { 0.0 };
    let (other_short, other_long) = if over {
        (0.0, 0.0)
    } else {
        (
            finite(inputs.short_term_gains),
            finite(inputs.long_term_gains),
        )
    };
    let counted = TaxInputs {
        short_term_gains: other_short + sold.short_term,
        long_term_gains: other_long + sold.long_term,
        ..inputs.clone()
    };
    let mut result = estimate(&counted, income);
    result.other_short_term = other_short;
    result.other_long_term = other_long;
    result.this_year = this_year;
    result.tables_stale = this_year > YEAR;
    result.gains_passed_over = (over
        && (inputs.short_term_gains != 0.0 || inputs.long_term_gains != 0.0))
        .then_some(inputs.gains_year);
    result
}

/// What the year's sales came to, from the sold lots.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Realised {
    pub year: u32,
    /// Held a year or less, in the view currency. A loss is below nothing.
    pub short_term: f64,
    /// Held more than a year.
    pub long_term: f64,
    /// The sold lots counted.
    pub sales: u32,
    /// Sold in the year in a taxable account, but with no day of purchase
    /// or no cost: not counted.
    pub left_out: u32,
    /// The year's sales, the latest first: those counted, those not counted
    /// (`exempt`) and those that cannot be placed (`left_out`).
    pub lots: Vec<RealisedLot>,
}

/// One sold lot of the year.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct RealisedLot {
    /// Where it stands among the view's sold lots, to say something of it.
    pub index: u32,
    pub name: String,
    /// `YYYY-MM-DD`.
    pub sold: String,
    pub bought: Option<String>,
    /// The line it is on: `short`, `long`, `exempt` (not counted), or
    /// `left_out` where it cannot be placed for want of a purchase date or
    /// a cost.
    pub term: String,
    /// In the view currency. Nothing where it has no cost.
    pub gain: Option<f64>,
    /// What the user said of it ([`SALE_KINDS`]); empty for the app's own
    /// reading.
    pub tax_kind: String,
    /// Where it would be if nothing had been said.
    pub usual: String,
    /// The kinds that may be said of it, the app's own reading (empty)
    /// first. None where it has no cost: nothing said would place it.
    pub choices: Vec<String>,
}

/// What can be said of how a sale is taxed. Empty is the app's own reading.
pub const SALE_KINDS: &[&str] = &["", "short", "long", "exempt"];

/// Where a sale stands when nothing is said of it: a home lived in is not
/// counted (its gain is mostly excluded and its loss never deductible);
/// anything else by how long it was held, long-term when sold after the
/// same day a year on.
fn usual_term(lot: &crate::closed::ClosedLot, sold: i64) -> &'static str {
    if lot.subtype.trim().eq_ignore_ascii_case("primary home") {
        return "exempt";
    }
    match lot
        .purchase_date
        .as_deref()
        .and_then(crate::dates::parse_iso)
    {
        Some(bought) if crate::dates::months_before(sold, 12) > bought => "long",
        Some(_) => "short",
        None => "left_out",
    }
}

/// The gains and losses realised in `year`, from the sold lots of `view`:
/// those sold in that calendar year in a taxable account (or in none), each
/// at its proceeds less its cost, on the line the user said or else the
/// usual one. One that comes to nothing is passed over.
pub fn realised(view: &PortfolioView, year: u32) -> Realised {
    let mut result = Realised {
        year,
        ..Default::default()
    };
    for (index, lot) in view.closed.iter().enumerate() {
        let Some(sold) = crate::dates::parse_iso(&lot.sale_date) else {
            continue;
        };
        if year_of(sold) != year {
            continue;
        }
        let treatment = lot.tax_treatment.trim();
        if !(treatment.is_empty() || treatment.eq_ignore_ascii_case("taxable")) {
            continue;
        }
        let gain = lot
            .cost
            .map(|cost| (lot.proceeds - cost) * lot.to_view.unwrap_or(1.0));
        // Sold for what it cost (cash, a deposit paid back): nothing to tax
        // and nothing to list.
        if gain.is_some_and(|g| g.abs() < 0.5) {
            continue;
        }
        let usual = usual_term(lot, sold);
        let said = lot.tax_kind.as_str();
        let term = match (gain, said) {
            (None, _) => "left_out",
            (Some(_), "short" | "long" | "exempt") => said,
            (Some(_), _) => usual,
        };
        match (term, gain) {
            ("short", Some(g)) => result.short_term += g,
            ("long", Some(g)) => result.long_term += g,
            _ => {}
        }
        match term {
            "short" | "long" => result.sales += 1,
            "left_out" => result.left_out += 1,
            _ => {}
        }
        result.lots.push(RealisedLot {
            index: index as u32,
            name: if lot.name.trim().is_empty() {
                lot.holding.clone()
            } else {
                lot.name.clone()
            },
            sold: lot.sale_date.clone(),
            bought: lot.purchase_date.clone(),
            term: term.to_string(),
            gain,
            tax_kind: if SALE_KINDS.contains(&said) {
                said.to_string()
            } else {
                String::new()
            },
            usual: usual.to_string(),
            // The usual one is offered once, as the usual; and what was
            // said stays among them.
            choices: if gain.is_some() {
                SALE_KINDS
                    .iter()
                    .filter(|kind| **kind != usual || **kind == said)
                    .map(|kind| kind.to_string())
                    .collect()
            } else {
                Vec::new()
            },
        });
    }
    // The latest sale first.
    result
        .lots
        .sort_by(|a, b| b.sold.cmp(&a.sold).then_with(|| a.name.cmp(&b.name)));
    result
}

/// The calendar year of a date serial.
pub fn year_of(day: i64) -> u32 {
    crate::dates::iso(day)
        .get(..4)
        .and_then(|y| y.parse().ok())
        .unwrap_or(YEAR)
}

/// The estimate for `inputs` and what the portfolio pays. Earned income and
/// deductions below zero are read as zero; gains below zero are losses.
pub fn estimate(inputs: &TaxInputs, income: PortfolioIncome) -> TaxEstimate {
    let status = clean_status(&inputs.filing_status);
    let table = table(status);
    let joint = status == JOINT;
    let amount = |value: f64| {
        if value.is_finite() {
            value.max(0.0)
        } else {
            0.0
        }
    };

    let earned = [
        (amount(inputs.earned), inputs.earned_foreign),
        // A spouse's income belongs on a joint return only.
        (
            if joint {
                amount(inputs.spouse_earned)
            } else {
                0.0
            },
            inputs.spouse_earned_foreign,
        ),
    ];
    let earned_total: f64 = earned.iter().map(|(sum, _)| sum).sum();
    // Each person excludes their own foreign earnings, up to the limit.
    let excluded: f64 = earned
        .iter()
        .filter(|(_, foreign)| *foreign)
        .map(|(sum, _)| sum.min(FOREIGN_EXCLUSION))
        .sum();
    // Losses of one kind come off gains of the other. A net loss comes off
    // other income up to the limit, and the rest waits for later years.
    let finite = |value: f64| if value.is_finite() { value } else { 0.0 };
    let (typed_short, typed_long) = (
        finite(inputs.short_term_gains),
        finite(inputs.long_term_gains),
    );
    let net = typed_short + typed_long;
    let (short, long) = if typed_short >= 0.0 && typed_long >= 0.0 {
        (typed_short, typed_long)
    } else if net <= 0.0 {
        (0.0, 0.0)
    } else if typed_short < 0.0 {
        (0.0, net)
    } else {
        (net, 0.0)
    };
    let loss = (-net).max(0.0);
    let loss_deducted = loss.min(LOSS_LIMIT);

    let ordinary_income =
        income.interest + income.rent + income.ordinary_dividends + earned_total + short
            - loss_deducted;
    let preferential_income = income.qualified_dividends + long;
    let gross_income = ordinary_income + preferential_income;
    let adjusted_gross_income = gross_income - excluded;
    let (deduction, deduction_is_standard) = match inputs.deduction.filter(|d| *d > 0.0) {
        Some(itemised) => (itemised, false),
        None => (table.standard_deduction, true),
    };
    let taxable_income = (adjusted_gross_income - deduction).max(0.0);
    // The deduction comes off ordinary income first.
    let taxable_preferential = preferential_income.min(taxable_income);
    let taxable_ordinary = taxable_income - taxable_preferential;

    // Excluded income is not taxed, but it still fills the lower brackets:
    // the rest is taxed at the rates it would have met on top of it.
    let stacked = taxable_ordinary + excluded;
    let ordinary_tax = bracket_tax(&table, stacked) - bracket_tax(&table, excluded);
    let preferential_tax = gains_tax(&table, stacked, taxable_preferential);
    // Net investment income tax: on investment income, as far as income
    // (with the exclusion added back) is over the threshold.
    let investment = income.interest
        + income.rent
        + income.ordinary_dividends
        + income.qualified_dividends
        + short
        + long
        - loss_deducted;
    let investment_tax = INVESTMENT_RATE
        * (gross_income - table.investment_threshold)
            .min(investment)
            .max(0.0);
    let total_tax = ordinary_tax + preferential_tax + investment_tax;

    TaxEstimate {
        year: YEAR,
        filing_status: status.to_string(),
        earned: earned_total,
        short_term_gains: typed_short,
        long_term_gains: typed_long,
        net_short_term: short,
        net_long_term: long,
        loss_deducted,
        loss_carried: loss - loss_deducted,
        ordinary_income,
        preferential_income,
        gross_income,
        excluded,
        adjusted_gross_income,
        deduction,
        deduction_is_standard,
        taxable_income,
        taxable_ordinary,
        ordinary_tax,
        preferential_tax,
        investment_tax,
        total_tax,
        net_income: gross_income - total_tax,
        effective_pct: (gross_income > 0.0).then(|| total_tax / gross_income * 100.0),
        marginal_pct: bracket_rate(&table, stacked) * 100.0,
        this_year: YEAR,
        tables_stale: false,
        gains_passed_over: None,
        other_short_term: typed_short,
        other_long_term: typed_long,
        income,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 0.5
    }

    fn paid(interest: f64, rent: f64, qualified: f64) -> PortfolioIncome {
        PortfolioIncome {
            interest,
            rent,
            qualified_dividends: qualified,
            ..Default::default()
        }
    }

    /// The second scenario of the spreadsheet this came from: a couple with
    /// 100,000 of each kind of income, all earned at home.
    #[test]
    fn a_joint_return_matches_the_worked_example() {
        let inputs = TaxInputs {
            filing_status: JOINT.into(),
            earned: 100_000.0,
            spouse_earned: 100_000.0,
            short_term_gains: 100_000.0,
            long_term_gains: 100_000.0,
            ..Default::default()
        };
        let result = estimate(&inputs, paid(100_000.0, 100_000.0, 100_000.0));
        assert!(close(result.ordinary_income, 500_000.0));
        assert!(close(result.preferential_income, 200_000.0));
        assert!(close(result.adjusted_gross_income, 700_000.0));
        assert!(result.deduction_is_standard && close(result.deduction, 32_200.0));
        assert!(close(result.taxable_income, 667_800.0));
        assert!(close(result.taxable_ordinary, 467_800.0));
        assert!(close(result.ordinary_tax, 102_608.0));
        // 145,900 at 15% and 54,100 at 20%.
        assert!(close(result.preferential_tax, 32_705.0));
        assert!(close(result.investment_tax, 17_100.0));
        assert!(close(result.total_tax, 152_413.0));
        assert!(close(result.marginal_pct, 32.0));
        assert!((result.effective_pct.unwrap() - 21.77).abs() < 0.01);
    }

    #[test]
    fn excluded_foreign_income_still_fills_the_lower_brackets() {
        // The first scenario: both earn 100,000 abroad, all of it excluded.
        let inputs = TaxInputs {
            filing_status: JOINT.into(),
            earned: 100_000.0,
            spouse_earned: 100_000.0,
            earned_foreign: true,
            spouse_earned_foreign: true,
            short_term_gains: 100_000.0,
            long_term_gains: 100_000.0,
            ..Default::default()
        };
        let result = estimate(&inputs, paid(100_000.0, 100_000.0, 100_000.0));
        assert!(close(result.excluded, 200_000.0));
        assert!(close(result.adjusted_gross_income, 500_000.0));
        assert!(close(result.taxable_ordinary, 267_800.0));
        // Tax on 467,800 less tax on the 200,000 excluded: 102,608 - 33,424.
        assert!(close(result.ordinary_tax, 69_184.0));
        // The gains sit on top of all of it, as before.
        assert!(close(result.preferential_tax, 32_705.0));
        assert!(close(result.investment_tax, 17_100.0));

        // Only the first 132,900 each can be excluded.
        let more = TaxInputs {
            earned: 200_000.0,
            spouse_earned: 0.0,
            ..inputs
        };
        assert!(close(
            estimate(&more, PortfolioIncome::default()).excluded,
            132_900.0
        ));
    }

    #[test]
    fn losses_come_off_gains_and_then_off_other_income_up_to_the_limit() {
        let with = |short: f64, long: f64| {
            estimate(
                &TaxInputs {
                    earned: 116_100.0,
                    short_term_gains: short,
                    long_term_gains: long,
                    ..Default::default()
                },
                PortfolioIncome::default(),
            )
        };
        // A short-term loss eats part of a long-term gain.
        let partly = with(-4_000.0, 10_000.0);
        assert!(close(partly.net_short_term, 0.0));
        assert!(close(partly.net_long_term, 6_000.0));
        assert!(close(partly.loss_deducted, 0.0));
        assert!(close(partly.preferential_income, 6_000.0));
        assert!(close(partly.short_term_gains, -4_000.0));
        // A long-term loss eats part of a short-term gain, taxed as ordinary.
        let other = with(10_000.0, -4_000.0);
        assert!(close(other.net_short_term, 6_000.0));
        assert!(close(other.ordinary_income, 122_100.0));
        // A net loss of 10,000: 3,000 comes off this year, 7,000 is carried.
        let lost = with(-12_000.0, 2_000.0);
        assert!(close(lost.net_short_term, 0.0) && close(lost.net_long_term, 0.0));
        assert!(close(lost.loss_deducted, 3_000.0));
        assert!(close(lost.loss_carried, 7_000.0));
        assert!(close(lost.taxable_income, 97_000.0));
        // 16,712 on 100,000, less 3,000 at 22%.
        assert!(close(lost.ordinary_tax, 16_712.0 - 660.0));
        // Both lost.
        let both = with(-1_000.0, -500.0);
        assert!(close(both.loss_deducted, 1_500.0));
        assert!(close(both.loss_carried, 0.0));
    }

    #[test]
    fn each_filing_status_has_its_own_table() {
        let wages = |status: &str, earned: f64| {
            estimate(
                &TaxInputs {
                    filing_status: status.into(),
                    earned,
                    // Ignored unless the return is joint.
                    spouse_earned: 50_000.0,
                    ..Default::default()
                },
                PortfolioIncome::default(),
            )
        };
        // Single, 116,100 earned: 100,000 taxable. 1,240 + 4,560 + 49,600 x 22%.
        let single = wages("Single", 116_100.0);
        assert_eq!(single.filing_status, SINGLE);
        assert!(close(single.taxable_income, 100_000.0));
        assert!(close(single.ordinary_tax, 16_712.0));
        assert!(close(single.investment_tax, 0.0));
        // Head of household, 124,150 earned: 100,000 taxable.
        // 1,770 + 5,970 + 32,550 x 22%.
        let head = wages(HEAD, 124_150.0);
        assert!(close(head.taxable_income, 100_000.0));
        assert!(close(head.ordinary_tax, 14_901.0));
        // An unknown status is read as single.
        assert_eq!(wages("?", 1.0).filing_status, SINGLE);
    }

    #[test]
    fn gains_under_the_first_threshold_are_not_taxed_and_the_deduction_reaches_them() {
        // Single: 10,000 of interest and 60,000 of long-term gains. The
        // 16,100 deduction wipes out the interest and 6,100 of the gains;
        // 53,900 of gains are left, 4,450 of them above the 49,450 line.
        let inputs = TaxInputs {
            long_term_gains: 60_000.0,
            ..Default::default()
        };
        let result = estimate(&inputs, paid(10_000.0, 0.0, 0.0));
        assert!(close(result.taxable_ordinary, 0.0));
        assert!(close(result.taxable_income, 53_900.0));
        assert!(close(result.ordinary_tax, 0.0));
        assert!(close(result.preferential_tax, 4_450.0 * 0.15));
        // Itemising more than the income leaves nothing to tax.
        let itemised = TaxInputs {
            deduction: Some(500_000.0),
            ..inputs
        };
        let result = estimate(&itemised, paid(10_000.0, 0.0, 0.0));
        assert!(!result.deduction_is_standard);
        assert!(close(result.total_tax, 0.0));
    }

    #[test]
    fn portfolio_income_is_grouped_by_the_line_it_is_taxed_on() {
        let today = crate::dates::parse_iso("2026-12-11").unwrap();
        let (mut view, _) = crate::sample::sample(today).unwrap();
        let income = portfolio_income(&view, true, today);
        assert!(!income.groups.is_empty());
        // Every row is in exactly one group, the one of its line, and the
        // groups come in the order of LINES with their rows largest first.
        let grouped: usize = income.groups.iter().map(|g| g.rows.len()).sum();
        assert_eq!(grouped, income.rows.len());
        let order: Vec<usize> = income
            .groups
            .iter()
            .map(|g| LINES.iter().position(|l| *l == g.line).unwrap())
            .collect();
        assert!(order.windows(2).all(|w| w[0] < w[1]));
        for group in &income.groups {
            assert!(group.rows.iter().all(|r| r.line == group.line));
            assert!(group.rows.windows(2).all(|w| w[0].amount >= w[1].amount));
            assert!(close(
                group.total,
                group.rows.iter().map(|r| r.amount).sum()
            ));
        }
        let total = |line: &str| {
            income
                .groups
                .iter()
                .find(|g| g.line == line)
                .map_or(0.0, |g| g.total)
        };
        assert!(close(total("interest"), income.interest));
        assert!(close(
            total("qualified_dividends"),
            income.qualified_dividends
        ));

        // What the user says of a holding moves it, and is carried on its row.
        let moved = income
            .groups
            .iter()
            .find(|g| g.line == "qualified_dividends")
            .unwrap()
            .rows[0]
            .clone();
        assert_eq!(moved.tax_kind, "");
        let holding = view
            .holdings
            .iter_mut()
            .find(|h| h.id == moved.holding_id)
            .unwrap();
        holding.tax_kind = "ordinary".to_string();
        let again = portfolio_income(&view, true, today);
        let row = again
            .rows
            .iter()
            .find(|r| r.holding_id == moved.holding_id)
            .unwrap();
        assert_eq!(
            (row.line.as_str(), row.tax_kind.as_str()),
            ("ordinary_dividends", "ordinary")
        );
        assert!(close(
            again.qualified_dividends,
            income.qualified_dividends - moved.amount
        ));
    }

    #[test]
    fn the_years_sales_are_sorted_into_short_and_long_term() {
        use crate::closed::ClosedLot;
        let today = crate::dates::parse_iso("2026-12-11").unwrap();
        let (mut view, _) = crate::sample::sample(today).unwrap();
        let sold = |bought: Option<&str>, on: &str, cost: Option<f64>, proceeds: f64, tax: &str| {
            ClosedLot {
                holding: "ABC".into(),
                purchase_date: bought.map(str::to_string),
                sale_date: on.into(),
                cost,
                proceeds,
                tax_treatment: tax.into(),
                ..Default::default()
            }
        };
        view.closed = vec![
            // Held over a year: long-term, a gain of 400.
            sold(
                Some("2024-03-01"),
                "2026-05-01",
                Some(1_000.0),
                1_400.0,
                "Taxable",
            ),
            // Sold on the day a year on: still short-term. A loss of 50.
            sold(Some("2025-06-10"), "2026-06-10", Some(500.0), 450.0, ""),
            // The day after: long-term, 10.
            sold(Some("2025-06-10"), "2026-06-11", Some(500.0), 510.0, ""),
            // Another year, a sheltered account, no cost, no day: not counted.
            sold(Some("2024-01-01"), "2025-12-30", Some(1.0), 900.0, ""),
            sold(
                Some("2024-01-01"),
                "2026-02-01",
                Some(1.0),
                900.0,
                "Tax-deferred",
            ),
            sold(Some("2024-01-01"), "2026-02-01", None, 900.0, ""),
            sold(None, "2026-02-01", Some(1.0), 900.0, ""),
            // Sold for what it cost: neither counted nor listed.
            sold(Some("2026-01-05"), "2026-03-01", Some(700.0), 700.0, ""),
        ];
        let result = realised(&view, 2026);
        assert!(close(result.long_term, 410.0));
        assert!(close(result.short_term, -50.0));
        assert_eq!((result.sales, result.left_out), (3, 2));
        let terms: Vec<&str> = result.lots.iter().map(|l| l.term.as_str()).collect();
        assert_eq!(terms, ["long", "short", "long", "left_out", "left_out"]);
        assert_eq!(result.lots[0].sold, "2026-06-11");
        assert_eq!(result.lots[0].choices, ["", "short", "exempt"]);
        // What is said of a sale wins: the long-term one called short-term,
        // the undated one placed, and one not counted at all. A home lived
        // in is not counted unless it is said to be.
        view.closed[0].tax_kind = "short".into();
        view.closed[6].tax_kind = "long".into();
        view.closed[2].tax_kind = "exempt".into();
        let mut home = sold(
            Some("2015-01-01"),
            "2026-04-01",
            Some(300_000.0),
            500_000.0,
            "",
        );
        home.subtype = "Primary home".into();
        view.closed.push(home);
        let said = realised(&view, 2026);
        assert!(close(said.short_term, 400.0 - 50.0));
        assert!(close(said.long_term, 899.0));
        assert_eq!((said.sales, said.left_out), (3, 1));
        let home = said.lots.iter().find(|l| l.usual == "exempt").unwrap();
        assert_eq!((home.term.as_str(), home.tax_kind.as_str()), ("exempt", ""));
        view.closed.last_mut().unwrap().tax_kind = "long".into();
        assert!(close(realised(&view, 2026).long_term, 899.0 + 200_000.0));
    }

    #[test]
    fn gains_of_a_year_that_is_over_are_not_counted() {
        let inputs = TaxInputs {
            long_term_gains: 60_000.0,
            gains_year: 2026,
            ..Default::default()
        };
        let this = estimate_in(
            &inputs,
            paid(10_000.0, 0.0, 0.0),
            2026,
            &Realised::default(),
        );
        assert!(close(this.long_term_gains, 60_000.0));
        assert_eq!((this.tables_stale, this.gains_passed_over), (false, None));
        let next = estimate_in(
            &inputs,
            paid(10_000.0, 0.0, 0.0),
            2027,
            &Realised::default(),
        );
        assert!(close(next.long_term_gains, 0.0));
        assert_eq!(
            (next.tables_stale, next.gains_passed_over),
            (true, Some(2026))
        );
        // The year's sales are counted by themselves, what is typed on top.
        let sold = Realised {
            year: 2026,
            short_term: -500.0,
            long_term: 1_500.0,
            ..Default::default()
        };
        let both = estimate_in(&inputs, paid(10_000.0, 0.0, 0.0), 2026, &sold);
        assert!(close(both.long_term_gains, 61_500.0) && close(both.short_term_gains, -500.0));
        assert!(close(both.other_long_term, 60_000.0) && close(both.other_short_term, 0.0));
        let next = estimate_in(&inputs, paid(10_000.0, 0.0, 0.0), 2027, &sold);
        assert!(close(next.long_term_gains, 1_500.0) && close(next.other_long_term, 0.0));
        // Figures from before the year was kept are counted as ever.
        let old = TaxInputs {
            gains_year: 0,
            ..inputs
        };
        assert!(close(
            estimate_in(&old, paid(10_000.0, 0.0, 0.0), 2027, &Realised::default()).long_term_gains,
            60_000.0
        ));
    }

    #[test]
    fn interest_and_rent_cannot_be_called_qualified() {
        let today = crate::dates::parse_iso("2026-12-11").unwrap();
        let (mut view, _) = crate::sample::sample(today).unwrap();
        let before = portfolio_income(&view, true, today);
        let pick = |line: &str| {
            before
                .rows
                .iter()
                .find(|r| r.line == line)
                .unwrap_or_else(|| panic!("no {line} in the sample"))
                .clone()
        };
        let (interest, rent, dividend) =
            (pick("interest"), pick("rent"), pick("qualified_dividends"));
        assert!(!interest.can_qualify && !rent.can_qualify && dividend.can_qualify);
        assert_eq!(interest.choices, ["", "exempt"]);
        assert_eq!(dividend.choices, ["", "ordinary", "exempt"]);
        assert_eq!(dividend.usual, "qualified_dividends");
        for holding in view.holdings.iter_mut() {
            if holding.id == interest.holding_id || holding.id == rent.holding_id {
                holding.tax_kind = "qualified".to_string();
            }
        }
        let after = portfolio_income(&view, true, today);
        assert!(close(after.qualified_dividends, before.qualified_dividends));
        let line = |id: &str| {
            after
                .rows
                .iter()
                .find(|r| r.holding_id == id)
                .unwrap()
                .line
                .clone()
        };
        assert_eq!(line(&interest.holding_id), "interest");
        assert_eq!(line(&rent.holding_id), "rent");
        // What is paid in sheltered accounts is listed, and adds up.
        let listed: f64 = before.sheltered_rows.iter().map(|r| r.amount).sum();
        assert!(close(listed, before.sheltered));
    }
}
