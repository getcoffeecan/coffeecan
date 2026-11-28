//! Turns the book into what the apps display: values in one currency,
//! gains, day change, and totals by group. Pure arithmetic, no I/O.

use crate::model::{Book, Holding, PriceSource};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// The currency a quote is really in. Some exchanges quote in a minor unit:
/// London in pence (`GBX`), Johannesburg in cents (`ZAC`), Tel Aviv in agorot
/// (`ILA`). Returns the major currency and the factor to convert a quote.
pub fn quote_unit(quote_currency: &str) -> (&str, f64) {
    match quote_currency {
        "GBX" => ("GBP", 0.01),
        "ZAC" => ("ZAR", 0.01),
        "ILA" => ("ILS", 0.01),
        other => (other, 1.0),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct LotView {
    pub id: String,
    pub quantity: Option<f64>,
    pub purchase_date: Option<String>,
    /// In the holding's currency.
    pub cost_basis: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct HoldingView {
    pub id: String,
    pub key: String,
    pub name: String,
    pub asset_type: String,
    pub subtype: String,
    pub theme: String,
    pub debt: bool,
    /// The holding's own currency: what its cost basis is in.
    pub currency: String,
    /// `ticker`, `manual`, `formula`, or `None` when there is no price.
    pub price_source: Option<String>,
    pub quantity: f64,
    /// Per unit, in `price_currency`, converted from minor units.
    pub price: Option<f64>,
    pub price_currency: String,
    /// In the view currency. Positive for debts too; `debt` gives the sign.
    pub value: Option<f64>,
    /// In the view currency. `None` when a lot has no cost basis.
    pub cost: Option<f64>,
    pub gain: Option<f64>,
    pub gain_pct: Option<f64>,
    /// In the view currency, from Google's day change.
    pub day_change: Option<f64>,
    pub day_change_pct: Option<f64>,
    pub as_of: Option<String>,
    /// Set when there is no price today and the last logged one is used
    /// instead: the date that price is from, `YYYY-MM-DD`.
    pub price_date: Option<String>,
    /// Why there is no price today, when there is none. The holding may
    /// still have a value, from the last logged price (`price_date`).
    pub problem: Option<String>,
    pub lots: Vec<LotView>,
}

/// Totals over a set of holdings. Debts count negative in `value` and
/// `day_change`. Gains cover assets only.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Line {
    /// The group's label; empty for holdings that have none.
    pub label: String,
    pub holdings: u32,
    pub value: f64,
    pub gain: Option<f64>,
    pub gain_pct: Option<f64>,
    pub day_change: Option<f64>,
    pub day_change_pct: Option<f64>,
    /// True when some valued holdings have no day change and were left out
    /// of `day_change`.
    pub day_change_partial: bool,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct PortfolioView {
    pub view_currency: String,
    pub assets: f64,
    pub debts: f64,
    /// Net worth, with gain and day change across everything.
    pub total: Line,
    pub by_type: Vec<Line>,
    pub by_subtype: Vec<Line>,
    pub by_theme: Vec<Line>,
    pub holdings: Vec<HoldingView>,
    /// Holdings left out of every total because they have no value.
    pub unvalued: u32,
}

pub fn rate_to_usd(book: &Book, currency: &str) -> Option<f64> {
    if currency == "USD" {
        return Some(1.0);
    }
    book.rates
        .iter()
        .find(|r| r.currency == currency)
        .and_then(|r| r.to_usd)
        .filter(|rate| *rate > 0.0)
}

/// A holding's price as the history log records it.
#[derive(Debug, Clone, PartialEq)]
pub struct Quote {
    /// Per unit, in `currency`, converted from minor units. `None` when the
    /// holding has no usable price.
    pub price: Option<f64>,
    /// The currency the price is in.
    pub currency: String,
    /// That currency's rate to USD today.
    pub to_usd: Option<f64>,
}

pub fn quote(book: &Book, holding: &Holding) -> Quote {
    let (currency, scale) = match holding.quote_currency.as_deref() {
        Some(quote) => quote_unit(quote),
        None => (holding.currency.as_str(), 1.0),
    };
    let usable = holding.price_error.is_none() && holding.price_source.is_some();
    Quote {
        price: holding.price.filter(|_| usable).map(|p| p * scale),
        currency: currency.to_string(),
        to_usd: rate_to_usd(book, currency),
    }
}

/// Today's rate from one currency to another, through USD.
pub fn convert(book: &Book, from: &str, to: &str) -> Option<f64> {
    Some(rate_to_usd(book, from)? / rate_to_usd(book, to)?)
}

/// The last price the app saw for a holding, kept so that a holding Google
/// gives no price for today is shown at its last known value instead of
/// dropping out of the totals.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LastPrice {
    /// Per unit, in `currency`, in major units.
    pub price: f64,
    pub currency: String,
    /// `YYYY-MM-DD`.
    pub date: String,
}

/// Last prices by holding id.
pub type LastPrices = HashMap<String, LastPrice>;

fn value_holding(book: &Book, holding: &Holding, last: Option<&LastPrice>) -> HoldingView {
    let quantity = holding.quantity();
    let (price_currency, scale) = match holding.quote_currency.as_deref() {
        Some(quote) => quote_unit(quote),
        None => (holding.currency.as_str(), 1.0),
    };
    let view_rate = rate_to_usd(book, &book.view_currency);
    let convert = |currency: &str| Some(rate_to_usd(book, currency)? / view_rate?);

    let mut problem = holding.price_error.clone();
    if holding.price_source.is_none() {
        problem = Some("no price".into());
    }
    let mut price = holding.price.map(|p| p * scale);
    let mut price_currency = price_currency;
    let mut price_date = None;
    // No price today: fall back to the last one logged, and say so.
    if let (true, Some(last)) = (problem.is_some(), last) {
        price = Some(last.price);
        price_currency = last.currency.as_str();
        price_date = Some(last.date.clone());
    }
    let fx = convert(price_currency);
    if problem.is_none() && fx.is_none() {
        let missing = if view_rate.is_none() {
            book.view_currency.as_str()
        } else {
            price_currency
        };
        problem = Some(format!("no exchange rate for {missing}"));
    }
    let usable = problem.is_none() || price_date.is_some();
    let value = match (usable, price, fx) {
        (true, Some(price), Some(fx)) => Some(quantity * price * fx),
        _ => None,
    };

    // Cost is only known when every lot that holds something has one.
    let cost_known = holding
        .lots
        .iter()
        .all(|l| l.cost_basis.is_some() || l.quantity.unwrap_or(0.0) == 0.0);
    let cost = (cost_known && !holding.lots.is_empty())
        .then(|| convert(&holding.currency).map(|fx| holding.cost_basis() * fx))
        .flatten();
    let gain = match (value, cost, holding.debt) {
        (Some(value), Some(cost), false) => Some(value - cost),
        _ => None,
    };
    let day_change = match (value.filter(|_| price_date.is_none()), holding.change, fx) {
        (Some(_), Some(change), Some(fx)) => Some(change * scale * quantity * fx),
        _ => None,
    };
    let previous = value.zip(day_change).map(|(value, change)| value - change);

    HoldingView {
        id: holding.id.clone(),
        key: holding.key.clone(),
        name: holding.name.clone(),
        asset_type: holding.asset_type.clone(),
        subtype: holding.subtype.clone(),
        theme: holding.theme.clone(),
        debt: holding.debt,
        currency: holding.currency.clone(),
        price_source: holding.price_source.map(|source| {
            match source {
                PriceSource::Ticker => "ticker",
                PriceSource::Manual => "manual",
                PriceSource::Formula => "formula",
            }
            .to_string()
        }),
        quantity,
        price,
        price_currency: price_currency.to_string(),
        value,
        cost,
        gain,
        gain_pct: gain
            .zip(cost)
            .filter(|(_, cost)| *cost > 0.0)
            .map(|(gain, cost)| gain / cost * 100.0),
        day_change,
        day_change_pct: day_change
            .zip(previous)
            .filter(|(_, p)| *p > 0.0)
            .map(|(change, p)| change / p * 100.0),
        as_of: holding.as_of.clone(),
        price_date,
        problem,
        lots: holding
            .lots
            .iter()
            .map(|l| LotView {
                id: l.id.clone(),
                quantity: l.quantity,
                purchase_date: l.purchase_date.clone(),
                cost_basis: l.cost_basis,
            })
            .collect(),
    }
}

/// Adds up the valued holdings among `items`.
fn line<'a>(label: &str, items: impl Iterator<Item = &'a HoldingView>) -> Line {
    let mut out = Line {
        label: label.to_string(),
        ..Line::default()
    };
    let (mut gain, mut gain_cost, mut gains) = (0.0, 0.0, 0);
    let (mut change, mut previous, mut changes) = (0.0, 0.0, 0);
    for holding in items {
        let Some(value) = holding.value else {
            continue;
        };
        let sign = if holding.debt { -1.0 } else { 1.0 };
        out.holdings += 1;
        out.value += sign * value;
        if let (Some(g), Some(cost)) = (holding.gain, holding.cost) {
            gain += g;
            gain_cost += cost;
            gains += 1;
        }
        match holding.day_change {
            Some(c) => {
                change += sign * c;
                previous += sign * (value - c);
                changes += 1;
            }
            None => out.day_change_partial = true,
        }
    }
    if gains > 0 {
        out.gain = Some(gain);
        out.gain_pct = (gain_cost > 0.0).then(|| gain / gain_cost * 100.0);
    }
    if changes > 0 {
        out.day_change = Some(change);
        out.day_change_pct = (previous > 0.0).then(|| change / previous * 100.0);
    } else {
        // Nothing to be partial about: the line simply has no day change.
        out.day_change_partial = false;
    }
    out
}

fn grouped(holdings: &[HoldingView], label: impl Fn(&HoldingView) -> &str) -> Vec<Line> {
    let mut groups: BTreeMap<&str, Vec<&HoldingView>> = BTreeMap::new();
    for holding in holdings.iter().filter(|h| h.value.is_some()) {
        groups
            .entry(label(holding).trim())
            .or_default()
            .push(holding);
    }
    let mut lines: Vec<Line> = groups
        .into_iter()
        .map(|(name, members)| line(name, members.into_iter()))
        .collect();
    lines.sort_by(|a, b| {
        b.value
            .abs()
            .total_cmp(&a.value.abs())
            .then_with(|| a.label.cmp(&b.label))
    });
    lines
}

/// Values every holding in the book's view currency and totals them.
pub fn value(book: &Book) -> PortfolioView {
    value_with(book, &LastPrices::new())
}

/// [`value`], using the last known price for holdings with none today.
pub fn value_with(book: &Book, last: &LastPrices) -> PortfolioView {
    let holdings: Vec<HoldingView> = book
        .holdings
        .iter()
        .map(|h| value_holding(book, h, last.get(&h.id)))
        .collect();
    let sum = |debt: bool| {
        holdings
            .iter()
            .filter(|h| h.debt == debt)
            .filter_map(|h| h.value)
            .sum::<f64>()
    };
    PortfolioView {
        view_currency: book.view_currency.clone(),
        assets: sum(false),
        debts: sum(true),
        total: line("", holdings.iter()),
        by_type: grouped(&holdings, |h| &h.asset_type),
        by_subtype: grouped(&holdings, |h| &h.subtype),
        by_theme: grouped(&holdings, |h| &h.theme),
        unvalued: holdings.iter().filter(|h| h.value.is_none()).count() as u32,
        holdings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Lot, Rate};

    fn lot(quantity: f64, cost: Option<f64>) -> Lot {
        Lot {
            id: "l_x".into(),
            row: 2,
            quantity: Some(quantity),
            purchase_date: None,
            cost_basis: cost,
        }
    }

    fn holding(key: &str, asset_type: &str, currency: &str, price: f64, lots: Vec<Lot>) -> Holding {
        Holding {
            id: format!("h_{}", key.to_lowercase()),
            row: 2,
            key: key.into(),
            name: key.into(),
            asset_type: asset_type.into(),
            subtype: String::new(),
            theme: String::new(),
            debt: false,
            currency: currency.into(),
            price_source: Some(PriceSource::Ticker),
            price: Some(price),
            price_error: None,
            change: None,
            quote_currency: None,
            as_of: None,
            yield_pct: None,
            income_monthly: None,
            lots,
        }
    }

    fn book(view: &str, holdings: Vec<Holding>) -> Book {
        Book {
            sheet_now: None,
            view_currency: view.into(),
            history_estimated: false,
            holdings,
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
            ],
        }
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn values_gain_and_day_change_in_usd() {
        let mut aapl = holding(
            "AAPL",
            "Stocks",
            "USD",
            200.0,
            vec![lot(10.0, Some(1500.0)), lot(5.0, Some(900.0))],
        );
        aapl.change = Some(2.0);
        let view = value(&book("USD", vec![aapl]));
        let h = &view.holdings[0];
        assert_eq!(h.value, Some(3000.0));
        assert_eq!(h.cost, Some(2400.0));
        assert_eq!(h.gain, Some(600.0));
        assert_eq!(h.gain_pct, Some(25.0));
        assert_eq!(h.day_change, Some(30.0));
        assert!(close(h.day_change_pct.unwrap(), 30.0 / 2970.0 * 100.0));
        assert_eq!(view.total.value, 3000.0);
        assert!(!view.total.day_change_partial);
    }

    #[test]
    fn london_pence_become_pounds_then_the_view_currency() {
        let mut vod = holding(
            "LON:VOD",
            "Stocks",
            "GBP",
            104.0,
            vec![lot(300.0, Some(250.0))],
        );
        vod.quote_currency = Some("GBX".into());
        vod.change = Some(1.0);
        let view = value(&book("EUR", vec![vod]));
        let h = &view.holdings[0];
        assert_eq!(h.price, Some(1.04));
        assert_eq!(h.price_currency, "GBP");
        // 300 x 1.04 GBP = 312 GBP = 390 USD = 354.5454... EUR
        assert!(close(h.value.unwrap(), 312.0 * 1.25 / 1.10));
        assert!(close(h.cost.unwrap(), 250.0 * 1.25 / 1.10));
        assert!(close(h.day_change.unwrap(), 300.0 * 0.01 * 1.25 / 1.10));
    }

    #[test]
    fn quote_currency_wins_over_the_holding_currency_for_price() {
        // The user left the holding as USD but Google quotes it in EUR.
        let mut sap = holding(
            "ETR:SAP",
            "Stocks",
            "USD",
            100.0,
            vec![lot(1.0, Some(90.0))],
        );
        sap.quote_currency = Some("EUR".into());
        let h = &value(&book("USD", vec![sap])).holdings[0];
        assert!(close(h.value.unwrap(), 110.0));
        assert_eq!(h.cost, Some(90.0));
    }

    #[test]
    fn debts_count_negative_and_have_no_gain() {
        let house = holding(
            "House",
            "Real estate",
            "USD",
            650_000.0,
            vec![lot(1.0, Some(500_000.0))],
        );
        let mut mortgage = holding(
            "Mortgage",
            "Debt",
            "USD",
            300_000.0,
            vec![lot(1.0, Some(400_000.0))],
        );
        mortgage.debt = true;
        let view = value(&book("USD", vec![house, mortgage]));
        assert_eq!(
            (view.assets, view.debts, view.total.value),
            (650_000.0, 300_000.0, 350_000.0)
        );
        assert_eq!(view.holdings[1].gain, None);
        assert_eq!(view.total.gain, Some(150_000.0));
        let debt_line = view.by_type.iter().find(|l| l.label == "Debt").unwrap();
        assert_eq!(debt_line.value, -300_000.0);
        assert_eq!(view.by_type[0].label, "Real estate");
    }

    #[test]
    fn day_change_is_partial_when_some_holdings_have_none() {
        let mut aapl = holding("AAPL", "Stocks", "USD", 100.0, vec![lot(10.0, Some(500.0))]);
        aapl.change = Some(1.0);
        let btc = holding(
            "BTCUSD",
            "Crypto",
            "USD",
            50_000.0,
            vec![lot(1.0, Some(20_000.0))],
        );
        let view = value(&book("USD", vec![aapl, btc]));
        assert_eq!(view.total.day_change, Some(10.0));
        assert!(view.total.day_change_partial);
        let crypto = view.by_type.iter().find(|l| l.label == "Crypto").unwrap();
        assert_eq!(
            (crypto.day_change, crypto.day_change_partial),
            (None, false)
        );
        let stocks = view.by_type.iter().find(|l| l.label == "Stocks").unwrap();
        assert_eq!(
            (stocks.day_change, stocks.day_change_partial),
            (Some(10.0), false)
        );
    }

    #[test]
    fn a_holding_without_a_price_today_uses_the_last_logged_one() {
        let mut gold = holding(
            "COMEX:GCW00",
            "Gold",
            "USD",
            0.0,
            vec![lot(3.0, Some(6000.0))],
        );
        gold.price = None;
        gold.price_error = Some("refused".into());
        gold.change = Some(5.0);
        let ok = holding("AAPL", "Stocks", "USD", 100.0, vec![lot(1.0, Some(50.0))]);
        let b = book("EUR", vec![gold, ok]);
        let last = LastPrices::from([(
            "h_comex:gcw00".to_string(),
            LastPrice {
                price: 3668.5,
                currency: "USD".into(),
                date: "2026-11-27".into(),
            },
        )]);
        let view = value_with(&b, &last);
        let g = &view.holdings[0];
        assert!(close(g.value.unwrap(), 3.0 * 3668.5 / 1.10));
        assert_eq!(g.price_date.as_deref(), Some("2026-11-27"));
        assert_eq!(
            g.problem.as_deref(),
            Some("refused"),
            "the reason is still reported"
        );
        assert_eq!(g.day_change, None, "no day change from an old price");
        assert!(g.gain.is_some());
        assert_eq!(view.unvalued, 0);
        // A live price is never replaced by the fallback.
        assert_eq!(view.holdings[1].price_date, None);
        // Without a fallback the holding is left out, as before.
        assert_eq!(value(&b).unvalued, 1);
    }

    #[test]
    fn holdings_without_a_price_or_rate_are_left_out_and_explained() {
        let mut broken = holding("TYO:7203", "Stocks", "USD", 0.0, vec![lot(1.0, Some(10.0))]);
        broken.price = None;
        broken.price_error = Some("not authorized to access data for exchange: 'TYO'".into());
        let yen = holding(
            "Yen fund",
            "Stocks",
            "JPY",
            1000.0,
            vec![lot(1.0, Some(900.0))],
        );
        let mut empty = holding("Empty", "Stocks", "USD", 0.0, vec![]);
        empty.price = None;
        empty.price_source = None;
        let ok = holding("OK", "Stocks", "USD", 10.0, vec![lot(1.0, None)]);
        let view = value(&book("USD", vec![broken, yen, empty, ok]));
        assert_eq!(view.unvalued, 3);
        assert_eq!(view.total.value, 10.0);
        assert_eq!(
            view.holdings[0].problem.as_deref(),
            Some("not authorized to access data for exchange: 'TYO'")
        );
        assert_eq!(
            view.holdings[1].problem.as_deref(),
            Some("no exchange rate for JPY")
        );
        assert_eq!(view.holdings[2].problem.as_deref(), Some("no price"));
        // A lot without a cost basis means no gain, but the value still counts.
        assert_eq!(
            (view.holdings[3].value, view.holdings[3].gain),
            (Some(10.0), None)
        );
        assert_eq!(view.total.gain, None);
    }
}
