//! What is worth a look: things about to mature, values typed by hand that
//! have not been confirmed for a while, and details that are missing.
//!
//! Nothing here is urgent and nothing nags. A value the user types is
//! stamped with the day (Holdings column Last reviewed); so is one they
//! confirm as still right. The list is what has gone past its time since.

use crate::dates;
use crate::income::{self, IncomeQuery};
use crate::performance::{display_name, Cut};
use crate::valuation::{HoldingView, PortfolioView};
use serde::{Deserialize, Serialize};

/// A balance moves all the time: look at it again after this many days.
pub const BALANCE_DAYS: i64 = 35;
/// A value someone estimates, such as a property or a private fund.
pub const VALUE_DAYS: i64 = 100;
/// How far ahead a maturity is brought up.
pub const MATURITY_DAYS: i64 = 45;
/// How far ahead a payment that is scheduled is brought up.
pub const PAYMENT_DAYS: i64 = 45;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ReviewItem {
    pub holding_id: String,
    pub name: String,
    /// `matured`, `maturing`, `balance` (cash and debts) or `value`.
    pub kind: String,
    /// For a maturity, the day, `YYYY-MM-DD`. For the rest, the day it was
    /// last reviewed, when it ever was.
    pub date: Option<String>,
    /// Days until it matures (below zero once it has), or days since it was
    /// reviewed. `None` when it never was.
    pub days: Option<i64>,
    /// What it stands at today, in the view currency.
    pub value: Option<f64>,
    /// The figure as typed, in `currency`, when the whole holding is one
    /// figure that can be retyped on the spot.
    pub typed: Option<f64>,
    pub currency: String,
    pub debt: bool,
}

/// Money that will have to be found: an instalment on a property under
/// construction, or a capital call on a private fund, entered ahead.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct UpcomingPayment {
    pub holding_id: String,
    pub name: String,
    /// `instalment` or `call`.
    pub kind: String,
    /// The day it is due, `YYYY-MM-DD`.
    pub date: String,
    /// Days until then.
    pub days: i64,
    /// In `currency`, the holding's own. `None` when no amount was entered.
    pub amount: Option<f64>,
    pub currency: String,
    /// Whose it is, when it is one owner's alone. Empty otherwise.
    pub owner: String,
}

/// Holdings that are missing something, of one kind.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ReviewGap {
    /// `no_price`, `no_cost_or_date` or `no_income`.
    pub kind: String,
    pub holdings: Vec<ReviewHolding>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ReviewHolding {
    pub holding_id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Review {
    /// Matured first, then the soonest.
    pub maturing: Vec<ReviewItem>,
    /// Longest unreviewed first.
    pub stale: Vec<ReviewItem>,
    /// Details that are missing. Not counted in `due`.
    pub gaps: Vec<ReviewGap>,
    /// Scheduled payments coming up, soonest first.
    #[serde(default)]
    pub upcoming: Vec<UpcomingPayment>,
    /// Scheduled payments whose day has come and that nobody has confirmed:
    /// they count as made as planned until someone says what was paid, and
    /// when. Oldest first; `days` is zero or below.
    #[serde(default)]
    pub unconfirmed: Vec<UpcomingPayment>,
    /// How many things are due: `maturing`, `stale`, `upcoming` and
    /// `unconfirmed` together.
    pub due: u32,
}

/// A holding whose value is a figure the user keeps up by hand.
fn typed_by_hand(holding: &HoldingView) -> bool {
    holding.price_source.as_deref() == Some("manual") && holding.bond.is_none()
}

/// What is worth a look in `view` today.
pub fn review(view: &PortfolioView, today: i64) -> Review {
    let mut maturing = Vec::new();
    let mut stale = Vec::new();
    let mut upcoming = Vec::new();
    let mut unconfirmed: Vec<UpcomingPayment> = Vec::new();
    for holding in &view.holdings {
        // One entry for each day: a payment split between owners is one payment.
        let kind = if holding.off_plan.is_some() {
            "instalment"
        } else {
            "call"
        };
        let gather = |lots: &mut dyn Iterator<Item = &crate::valuation::LotView>| {
            let mut days: Vec<UpcomingPayment> = Vec::new();
            for lot in lots {
                let Some(day) = lot.purchase_date.as_deref().and_then(dates::parse_iso) else {
                    continue;
                };
                match days.iter_mut().find(|p| p.days == day - today) {
                    Some(found) => {
                        found.amount = found.amount.zip(lot.cost_basis).map(|(a, b)| a + b);
                        if found.owner != lot.owner {
                            found.owner.clear();
                        }
                    }
                    None => days.push(UpcomingPayment {
                        holding_id: holding.id.clone(),
                        name: display_name(holding),
                        kind: kind.to_string(),
                        date: dates::iso(day),
                        days: day - today,
                        amount: lot.cost_basis,
                        currency: holding.currency.clone(),
                        owner: lot.owner.clone(),
                    }),
                }
            }
            days
        };
        upcoming.extend(gather(&mut holding.scheduled.iter().filter(|lot| {
            let day = lot.purchase_date.as_deref().and_then(dates::parse_iso);
            day.is_some_and(|day| day - today <= PAYMENT_DAYS)
        })));
        if holding.off_plan.is_some() || holding.commitment.is_some() {
            unconfirmed.extend(gather(&mut holding.lots.iter().filter(|lot| lot.planned)));
        }
        if holding.quantity == 0.0 {
            continue;
        }
        let item = |kind: &str, date: Option<String>, days: Option<i64>| ReviewItem {
            holding_id: holding.id.clone(),
            name: display_name(holding),
            kind: kind.to_string(),
            date,
            days,
            value: holding.value,
            // One figure stands for the whole holding when there is one
            // unit of it: a balance, or a property in shares that add up.
            typed: holding
                .price
                .filter(|_| typed_by_hand(holding) && (holding.quantity - 1.0).abs() < 1e-9),
            currency: holding.price_currency.clone(),
            debt: holding.debt,
        };
        if let Some(day) = holding
            .bond
            .as_ref()
            .and_then(|b| b.maturity_date.as_deref())
            .and_then(dates::parse_iso)
        {
            let left = day - today;
            if left <= MATURITY_DAYS {
                let kind = if left < 0 { "matured" } else { "maturing" };
                maturing.push(item(kind, Some(dates::iso(day)), Some(left)));
            }
            continue;
        }
        if !typed_by_hand(holding) {
            continue;
        }
        let balance = holding.debt || holding.asset_type.trim().eq_ignore_ascii_case("cash");
        let limit = if balance { BALANCE_DAYS } else { VALUE_DAYS };
        let reviewed = holding.reviewed.as_deref().and_then(dates::parse_iso);
        let since = reviewed.map(|day| today - day);
        if since.is_none_or(|days| days > limit) {
            stale.push(item(
                if balance { "balance" } else { "value" },
                reviewed.map(dates::iso),
                since,
            ));
        }
    }
    maturing.sort_by(|a, b| a.days.cmp(&b.days).then_with(|| a.name.cmp(&b.name)));
    // Never reviewed first, then the longest ago.
    stale.sort_by(|a, b| {
        (a.days.is_some(), std::cmp::Reverse(a.days))
            .cmp(&(b.days.is_some(), std::cmp::Reverse(b.days)))
            .then_with(|| a.name.cmp(&b.name))
    });

    let named = |holding: &HoldingView| ReviewHolding {
        holding_id: holding.id.clone(),
        name: display_name(holding),
    };
    let mut gaps = Vec::new();
    let mut gap = |kind: &str, holdings: Vec<ReviewHolding>| {
        if !holdings.is_empty() {
            gaps.push(ReviewGap {
                kind: kind.to_string(),
                holdings,
            });
        }
    };
    gap(
        "no_price",
        view.holdings
            .iter()
            .filter(|h| h.value.is_none() && h.quantity != 0.0)
            .map(named)
            .collect(),
    );
    // What keeps a holding out of the returns. Cash kept as a balance has
    // neither and needs neither.
    let is_balance =
        |h: &HoldingView| h.asset_type.trim().eq_ignore_ascii_case("cash") && typed_by_hand(h);
    gap(
        "no_cost_or_date",
        view.holdings
            .iter()
            .filter(|h| !h.debt && h.value.is_some() && !is_balance(h))
            .filter(|h| {
                h.lots.iter().any(|lot| {
                    lot.quantity.unwrap_or(0.0) != 0.0
                        && (lot.purchase_date.is_none() || !lot.cost_basis.is_some_and(|c| c > 0.0))
                })
            })
            .map(named)
            .collect(),
    );
    // A bond or a deposit kept as a plain value: without its day of maturity it
    // pays nothing in the forecast and never comes up as maturing. A fund of
    // bonds has none to give.
    gap(
        "no_maturity",
        view.holdings
            .iter()
            .filter(|h| !h.debt && typed_by_hand(h) && h.quantity != 0.0)
            .filter(|h| {
                let kind = h.asset_type.trim();
                let subtype = h.subtype.trim().to_ascii_lowercase();
                (kind.eq_ignore_ascii_case("bonds") && !subtype.contains("fund"))
                    || (kind.eq_ignore_ascii_case("cash") && subtype == "cds")
            })
            .map(named)
            .collect(),
    );
    let query = IncomeQuery {
        start: None,
        months: 1,
        by: Cut::Holding,
        hidden: Vec::new(),
        reinvest: false,
    };
    gap(
        "no_income",
        income::income(view, &query, today)
            .missing
            .into_iter()
            .map(|m| ReviewHolding {
                holding_id: m.holding_id,
                name: m.name,
            })
            .collect(),
    );
    upcoming.sort_by(|a, b| a.days.cmp(&b.days).then_with(|| a.name.cmp(&b.name)));
    unconfirmed.sort_by(|a, b| a.days.cmp(&b.days).then_with(|| a.name.cmp(&b.name)));
    Review {
        due: (maturing.len() + stale.len() + upcoming.len() + unconfirmed.len()) as u32,
        maturing,
        stale,
        gaps,
        upcoming,
        unconfirmed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::valuation::{BondView, LotView};

    fn day(text: &str) -> i64 {
        dates::parse_iso(text).unwrap()
    }

    fn holding(name: &str, kind: &str, source: &str, quantity: f64, price: f64) -> HoldingView {
        HoldingView {
            notes: String::new(),
            id: format!("h_{name}"),
            key: name.into(),
            name: name.into(),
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
            yield_pct: Some(0.0),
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
            lots: vec![LotView {
                planned: false,
                fee: false,
                id: format!("l_{name}"),
                quantity: Some(quantity),
                purchase_date: Some("2020-01-01".into()),
                cost_basis: Some(100.0),
                account: String::new(),
                owner: String::new(),
                tax_treatment: String::new(),
                pieces: None,
                note: String::new(),
            }],
        }
    }

    #[test]
    fn scheduled_payments_come_up_as_their_day_nears() {
        let today = day("2026-12-01");
        let ahead = |date: &str, amount: f64| LotView {
            planned: false,
            fee: false,
            id: format!("l_{date}"),
            quantity: Some(0.1),
            purchase_date: Some(date.into()),
            cost_basis: Some(amount),
            account: String::new(),
            owner: String::new(),
            tax_treatment: String::new(),
            pieces: None,
            note: String::new(),
        };
        let mut flat = holding("Tower flat", "Real estate", "manual", 0.2, 1_250_000.0);
        flat.off_plan = Some(crate::valuation::OffPlanView {
            contract_price: 1_000_000.0,
            full_value: Some(1_050_000.0),
            paid: 200_000.0,
            unpaid: 800_000.0,
        });
        flat.reviewed = Some("2026-11-30".into());
        flat.scheduled = vec![
            ahead("2026-12-20", 300_000.0),
            ahead("2028-03-01", 500_000.0),
        ];
        // A fund with nothing paid yet still says when its first call is.
        let mut fund = holding("New fund", "Private equity", "manual", 0.0, 0.0);
        fund.commitment = Some(100_000.0);
        fund.scheduled = vec![ahead("2026-12-05", 25_000.0)];

        let view = PortfolioView {
            holdings: vec![flat, fund],
            ..Default::default()
        };
        let result = review(&view, today);
        let found: Vec<(&str, &str, i64)> = result
            .upcoming
            .iter()
            .map(|p| (p.name.as_str(), p.kind.as_str(), p.days))
            .collect();
        assert_eq!(
            found,
            vec![("New fund", "call", 4), ("Tower flat", "instalment", 19)],
            "soonest first; the one in 2028 waits"
        );
        assert_eq!(result.upcoming[1].amount, Some(300_000.0));
        assert_eq!(result.due, 2);
        assert!(result.unconfirmed.is_empty());

        // The day comes: the payment counts, and is asked about until confirmed.
        let mut view = view;
        let mut due = view.holdings[0].scheduled.remove(0);
        due.planned = true;
        view.holdings[0].lots.push(due);
        let later = review(&view, day("2026-12-22"));
        let asked: Vec<(&str, i64, Option<f64>)> = later
            .unconfirmed
            .iter()
            .map(|p| (p.name.as_str(), p.days, p.amount))
            .collect();
        assert_eq!(asked, vec![("Tower flat", -2, Some(300_000.0))]);
    }

    #[test]
    fn values_typed_by_hand_come_up_when_they_have_sat_too_long() {
        let today = day("2026-11-30");
        let mut checking = holding("Checking", "Cash", "manual", 1.0, 6000.0);
        checking.reviewed = Some("2026-10-20".into()); // 41 days
        let mut savings = holding("Savings", "Cash", "manual", 1.0, 9000.0);
        savings.reviewed = Some("2026-11-10".into()); // 20 days: fine
        let mut house = holding("House", "Real estate", "manual", 1.0, 500_000.0);
        house.reviewed = Some("2026-09-01".into()); // 90 days: fine for a value
        let fund = holding("Fund", "Private equity", "manual", 1.0, 80_000.0); // never
        let mut loan = holding("Loan", "Debt", "manual", 1.0, 20_000.0);
        loan.debt = true;
        loan.reviewed = Some("2026-08-01".into());
        // Shares of a money market fund: a balance, but not one figure.
        let mut market = holding("Money market", "Cash", "manual", 12_000.0, 1.0);
        market.reviewed = Some("2026-01-01".into());
        // Priced by a symbol: never asked about.
        let stock = holding("AAA", "Stocks", "ticker", 10.0, 50.0);
        let view = PortfolioView {
            holdings: vec![checking, savings, house, fund, loan, market, stock],
            ..Default::default()
        };
        let result = review(&view, today);
        let stale: Vec<(&str, &str, Option<i64>)> = result
            .stale
            .iter()
            .map(|i| (i.name.as_str(), i.kind.as_str(), i.days))
            .collect();
        assert_eq!(
            stale,
            vec![
                ("Fund", "value", None),
                ("Money market", "balance", Some(333)),
                ("Loan", "balance", Some(121)),
                ("Checking", "balance", Some(41)),
            ]
        );
        assert_eq!(result.due, 4);
        // One figure can be retyped for a balance, not for 12,000 shares.
        assert_eq!(result.stale[3].typed, Some(6000.0));
        assert_eq!(result.stale[1].typed, None);
        assert!(result.stale[2].debt);
    }

    #[test]
    fn maturities_come_up_ahead_of_time_and_stay_once_past() {
        let today = day("2026-11-30");
        let bill = |name: &str, date: &str| {
            let mut bill = holding(name, "Bonds", "estimated", 10_000.0, 0.99);
            bill.bond = Some(BondView {
                maturity_date: Some(date.into()),
                coupon_pct: None,
                coupon_frequency: None,
                identifier: String::new(),
            });
            bill
        };
        let view = PortfolioView {
            holdings: vec![
                bill("Far", "2027-05-20"),
                bill("Soon", "2026-12-20"),
                bill("Past", "2026-11-15"),
            ],
            ..Default::default()
        };
        let result = review(&view, today);
        let found: Vec<(&str, &str, Option<i64>)> = result
            .maturing
            .iter()
            .map(|i| (i.name.as_str(), i.kind.as_str(), i.days))
            .collect();
        assert_eq!(
            found,
            vec![
                ("Past", "matured", Some(-15)),
                ("Soon", "maturing", Some(20))
            ]
        );
        assert!(result.stale.is_empty());
    }

    #[test]
    fn missing_details_are_listed_apart() {
        let today = day("2026-11-30");
        let mut undated = holding("AAA", "Stocks", "ticker", 10.0, 50.0);
        undated.lots[0].purchase_date = None;
        let mut unpriced = holding("BBB", "Stocks", "ticker", 5.0, 0.0);
        unpriced.value = None;
        // Says nothing about income: asked about.
        let mut silent = holding("CCC", "Stocks", "ticker", 5.0, 10.0);
        silent.yield_pct = None;
        let mut bank = holding("Bank", "Cash", "manual", 1.0, 100.0);
        bank.reviewed = Some("2026-11-29".into());
        bank.lots[0].purchase_date = None;
        // A bond that came in as a plain value, with no day of maturity; a fund of bonds has none.
        let mut bare_bond = holding("Note 2030", "Bonds", "manual", 1.0, 100.0);
        bare_bond.reviewed = Some("2026-11-29".into());
        bare_bond.yield_pct = Some(0.0);
        let mut bond_fund = holding("Bond fund", "Bonds", "manual", 1.0, 100.0);
        bond_fund.subtype = "Funds".into();
        bond_fund.reviewed = Some("2026-11-29".into());
        bond_fund.yield_pct = Some(0.0);
        let view = PortfolioView {
            holdings: vec![undated, unpriced, silent, bank, bare_bond, bond_fund],
            ..Default::default()
        };
        let result = review(&view, today);
        let gaps: Vec<(&str, Vec<&str>)> = result
            .gaps
            .iter()
            .map(|g| {
                (
                    g.kind.as_str(),
                    g.holdings.iter().map(|h| h.name.as_str()).collect(),
                )
            })
            .collect();
        assert_eq!(
            gaps,
            vec![
                ("no_price", vec!["BBB"]),
                ("no_cost_or_date", vec!["AAA"]),
                ("no_maturity", vec!["Note 2030"]),
                ("no_income", vec!["CCC"]),
            ]
        );
        assert_eq!(result.due, 0);
    }
}
