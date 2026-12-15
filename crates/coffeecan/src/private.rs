//! Private funds: what was committed, what has been called and paid back,
//! and the multiples that follow.
//!
//! A private fund is a holding with a commitment (Holdings column
//! Commitment). Each capital call is a lot: its date and what was paid.
//! The holding's value is the fund's latest reported value. What it has
//! paid back is what is recorded as received from it.

use crate::dates;
use crate::performance::{display_name, xirr, Flow};
use crate::valuation::{HoldingView, PortfolioView};
use serde::{Deserialize, Serialize};

/// The figures for one fund, or for all of them, in the view currency at
/// today's exchange rates.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct PrivateMeasure {
    pub commitment: f64,
    /// Paid in so far: the capital calls.
    pub called: f64,
    /// Still to be called: the commitment less what was called, never
    /// below zero.
    pub unfunded: f64,
    /// Paid back so far.
    pub distributed: f64,
    /// What is left in the fund, as last reported.
    pub value: f64,
    /// Distributed over paid in.
    pub dpi: Option<f64>,
    /// Remaining value over paid in.
    pub rvpi: Option<f64>,
    /// Value and distributions together over paid in: the multiple.
    pub tvpi: Option<f64>,
    /// The money-weighted return, as a percent a year. `None` when a call
    /// has no date.
    pub irr_pct: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct PrivateFund {
    pub holding_id: String,
    pub name: String,
    pub asset_type: String,
    /// The year of the first capital call.
    pub vintage: Option<u32>,
    pub calls: u32,
    pub measure: PrivateMeasure,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct PrivateReport {
    pub total: PrivateMeasure,
    /// Largest unfunded commitment first.
    pub funds: Vec<PrivateFund>,
}

fn multiples(mut measure: PrivateMeasure, flows: Option<Vec<Flow>>) -> PrivateMeasure {
    measure.unfunded = (measure.commitment - measure.called).max(0.0);
    if measure.called > 0.0 {
        measure.dpi = Some(measure.distributed / measure.called);
        measure.rvpi = Some(measure.value / measure.called);
        measure.tvpi = Some((measure.value + measure.distributed) / measure.called);
    }
    measure.irr_pct = flows.and_then(|f| xirr(&f)).map(|r| r * 100.0);
    measure
}

/// One fund's figures and its dated money: calls out, distributions and
/// today's value back. The money is `None` when a call has no date.
fn fund(holding: &HoldingView, today: i64) -> Option<(PrivateFund, Option<Vec<Flow>>)> {
    let commitment = holding.commitment.filter(|c| *c > 0.0)?;
    let rate = holding.currency_rate.unwrap_or(0.0);
    let mut flows = Vec::new();
    let mut dated = true;
    let mut called = 0.0;
    let mut first: Option<i64> = None;
    let mut calls = 0;
    for lot in &holding.lots {
        let Some(paid) = lot.cost_basis.filter(|c| *c > 0.0) else {
            continue;
        };
        calls += 1;
        called += paid * rate;
        match lot.purchase_date.as_deref().and_then(dates::parse_iso) {
            Some(day) => {
                first = Some(first.map_or(day, |f| f.min(day)));
                flows.push(Flow {
                    day,
                    amount: -paid * rate,
                });
            }
            None => dated = false,
        }
    }
    let mut distributed = 0.0;
    for paid in &holding.distributions {
        distributed += paid.amount * rate;
        if let Some(day) = dates::parse_iso(&paid.date) {
            flows.push(Flow {
                day,
                amount: paid.amount * rate,
            });
        }
    }
    let value = holding.value.unwrap_or(0.0);
    flows.push(Flow {
        day: today,
        amount: value,
    });
    let flows = dated.then_some(flows);
    let measure = multiples(
        PrivateMeasure {
            commitment: commitment * rate,
            called,
            distributed,
            value,
            ..Default::default()
        },
        flows.clone(),
    );
    Some((
        PrivateFund {
            holding_id: holding.id.clone(),
            name: display_name(holding),
            asset_type: holding.asset_type.trim().to_string(),
            vintage: first.map(|day| dates::ymd(day).0 as u32),
            calls,
            measure,
        },
        flows,
    ))
}

/// The private funds in `view`: every holding that has a commitment.
pub fn report(view: &PortfolioView, today: i64) -> PrivateReport {
    let mut funds = Vec::new();
    let mut total = PrivateMeasure::default();
    let mut all: Option<Vec<Flow>> = Some(Vec::new());
    for holding in view.holdings.iter().filter(|h| !h.debt) {
        let Some((found, flows)) = fund(holding, today) else {
            continue;
        };
        total.commitment += found.measure.commitment;
        total.called += found.measure.called;
        total.distributed += found.measure.distributed;
        total.value += found.measure.value;
        // One fund with an undated call leaves the whole without a rate.
        all = all.zip(flows).map(|(mut sum, own)| {
            sum.extend(own);
            sum
        });
        funds.push(found);
    }
    funds.sort_by(|a, b| {
        b.measure
            .unfunded
            .total_cmp(&a.measure.unfunded)
            .then_with(|| a.name.cmp(&b.name))
    });
    PrivateReport {
        total: multiples(total, all.filter(|_| !funds.is_empty())),
        funds,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::valuation::{Distribution, LotView};

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    fn call(share: f64, date: Option<&str>, paid: f64) -> LotView {
        LotView {
            planned: false,
            fee: false,
            id: format!("l{paid}"),
            quantity: Some(share),
            purchase_date: date.map(str::to_string),
            cost_basis: Some(paid),
            account: String::new(),
            owner: String::new(),
            tax_treatment: String::new(),
            pieces: None,
            note: String::new(),
        }
    }

    fn holding(name: &str, value: f64, commitment: Option<f64>, lots: Vec<LotView>) -> HoldingView {
        HoldingView {
            notes: String::new(),
            id: format!("h_{name}"),
            key: name.into(),
            name: name.into(),
            asset_type: "Private equity".into(),
            subtype: "Funds".into(),
            theme: String::new(),
            debt: false,
            currency: "USD".into(),
            price_source: Some("manual".into()),
            quantity: 1.0,
            price: Some(value),
            price_currency: "USD".into(),
            value: Some(value),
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
            currency_rate: Some(1.0),
            tax_kind: String::new(),
            not_investable: false,
            counts_as: Vec::new(),
            reviewed: None,
            commitment,
            off_plan: None,
            scheduled: Vec::new(),
            distributions: Vec::new(),
            sold: Vec::new(),
            bond: None,
            secured_by: None,
            lots,
        }
    }

    #[test]
    fn a_fund_is_measured_from_its_calls_its_distributions_and_its_value() {
        let today = dates::parse_iso("2027-01-01").unwrap();
        // 500,000 committed; 100,000 called twice; 50,000 paid back; 260,000 left.
        let mut buyout = holding(
            "Buyout",
            260_000.0,
            Some(500_000.0),
            vec![
                call(0.5, Some("2023-01-01"), 100_000.0),
                call(0.5, Some("2024-01-01"), 100_000.0),
            ],
        );
        buyout.distributions = vec![Distribution {
            date: "2026-01-01".into(),
            amount: 50_000.0,
            kind: "distribution".into(),
            note: String::new(),
        }];
        // Fully called, in another currency worth two of the view's.
        let mut venture = holding(
            "Venture",
            300_000.0,
            Some(100_000.0),
            vec![call(1.0, Some("2021-06-01"), 100_000.0)],
        );
        venture.currency_rate = Some(2.0);
        // Not a fund: no commitment.
        let angel = holding("Angel", 80_000.0, None, vec![call(1.0, None, 25_000.0)]);
        let view = PortfolioView {
            holdings: vec![venture, buyout, angel],
            ..Default::default()
        };
        let result = report(&view, today);
        let names: Vec<&str> = result.funds.iter().map(|f| f.name.as_str()).collect();
        // Most left to call first.
        assert_eq!(names, vec!["Buyout", "Venture"]);
        let first = &result.funds[0];
        assert_eq!((first.vintage, first.calls), (Some(2023), 2));
        assert!(close(first.measure.called, 200_000.0));
        assert!(close(first.measure.unfunded, 300_000.0));
        assert!(close(first.measure.dpi.unwrap(), 0.25));
        assert!(close(first.measure.rvpi.unwrap(), 1.3));
        assert!(close(first.measure.tvpi.unwrap(), 1.55));
        let irr = first.measure.irr_pct.unwrap();
        assert!(irr > 12.0 && irr < 18.0, "{irr}");
        let second = &result.funds[1];
        assert!(close(second.measure.commitment, 200_000.0));
        assert!(close(second.measure.unfunded, 0.0));
        assert!(close(second.measure.tvpi.unwrap(), 1.5));
        // Together: 700,000 committed, 400,000 called, 300,000 to come.
        assert!(close(result.total.commitment, 700_000.0));
        assert!(close(result.total.called, 400_000.0));
        assert!(close(result.total.unfunded, 300_000.0));
        assert!(close(
            result.total.tvpi.unwrap(),
            (560_000.0 + 50_000.0) / 400_000.0
        ));
        assert!(result.total.irr_pct.is_some());
    }

    #[test]
    fn a_call_with_no_date_leaves_the_rate_out_but_not_the_multiples() {
        let today = dates::parse_iso("2027-01-01").unwrap();
        let fund = holding(
            "Fund",
            150_000.0,
            Some(200_000.0),
            vec![call(1.0, None, 100_000.0)],
        );
        let result = report(
            &PortfolioView {
                holdings: vec![fund],
                ..Default::default()
            },
            today,
        );
        assert!(close(result.funds[0].measure.tvpi.unwrap(), 1.5));
        assert_eq!(result.funds[0].measure.irr_pct, None);
        assert_eq!(result.funds[0].vintage, None);
        assert_eq!(result.total.irr_pct, None);
        // No funds at all: nothing, and no rate from nothing.
        let empty = report(&PortfolioView::default(), today);
        assert!(empty.funds.is_empty() && empty.total.irr_pct.is_none());
    }
}
