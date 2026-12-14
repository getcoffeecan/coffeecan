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
    /// Gains realised in the year, or losses as negative amounts. The app
    /// does not record sales yet.
    pub short_term_gains: f64,
    pub long_term_gains: f64,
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
}

/// The line a holding's income goes on. `source` is how the income view
/// says it pays.
fn line_for(holding: &HoldingView, source: &str) -> &'static str {
    let dividend = matches!(source, "dividend" | "yield");
    match holding.tax_kind.as_str() {
        "exempt" => "exempt",
        "qualified" => "qualified_dividends",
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
            });
        }
    }
    result.rows.sort_by(|a, b| {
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
}
