//! History for the time before the app was first used, reconstructed once
//! from purchase dates so a new user sees a chart on day one.
//!
//! It is an estimate and is logged as one. It only knows what is still held
//! today: lots that have a purchase date. Anything sold before first use,
//! and any lot without a date, is absent from it.
//!
//! For each past date, a lot counts from its purchase date. A ticker holding
//! is priced from Google's historical data. Anything else (a house, a loan, a
//! ticker whose history Google would not give) is drawn as a straight line
//! from what the lot cost on its purchase date to what it is worth today.

use crate::backfill::{self, Query};
use crate::dates;
use crate::history::{FxRow, Log, SnapshotRow, Source};
use crate::model::{Book, Holding};
use crate::valuation;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// How far back the estimate reaches at most.
pub const MAX_YEARS: i64 = 10;
/// The most recent stretch gets a point per weekday; before it, one per week.
pub const DAILY_DAYS: i64 = 365;

#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// Dates to reconstruct, oldest first. All are before the first logged date.
    pub dates: Vec<i64>,
    pub queries: Vec<Query>,
}

/// A lot's purchase date, if it has one before `limit`.
fn purchased_before(holding: &Holding, limit: i64) -> impl Iterator<Item = i64> + '_ {
    holding.lots.iter().filter_map(move |lot| {
        lot.purchase_date
            .as_deref()
            .and_then(dates::parse_iso)
            .filter(|p| *p < limit)
    })
}

/// Decides whether there is a past to reconstruct and what it needs.
///
/// `None` when the estimate was already made, when nothing is logged yet
/// (the first snapshot comes first), or when no lot was bought before the
/// first logged date.
pub fn plan(log: &Log, book: &Book) -> Option<Plan> {
    if book.history_estimated {
        return None;
    }
    let first_logged = log.rows.iter().map(|r| r.date).min()?;
    let horizon = first_logged - MAX_YEARS * 365;
    let earliest = book
        .holdings
        .iter()
        .flat_map(|h| purchased_before(h, first_logged))
        .min()?
        .max(horizon);
    let daily_from = (first_logged - DAILY_DAYS).max(earliest);

    // One point a week (Fridays) for the distant past, then every weekday.
    let mut days: Vec<i64> = (earliest..daily_from)
        .filter(|d| dates::weekday(*d) == 4)
        .collect();
    days.extend((daily_from..first_logged).filter(|d| dates::is_weekday(*d)));
    if days.is_empty() {
        return None;
    }

    // Each series is asked for from just before the point it is first needed.
    let ranges = |from: i64, symbol: String, scale: f64| {
        let from = from.max(horizon);
        let mut out = Vec::new();
        if from < daily_from {
            out.push(Query {
                symbol: symbol.clone(),
                scale,
                start: from - 14,
                end: daily_from + 7,
                weekly: true,
            });
        }
        out.push(Query {
            symbol,
            scale,
            start: from.max(daily_from) - 7,
            end: first_logged,
            weekly: false,
        });
        out
    };
    let mut queries = Vec::new();
    let mut currencies: BTreeMap<String, i64> = BTreeMap::new();
    for holding in &book.holdings {
        let Some(from) = purchased_before(holding, first_logged).min() else {
            continue;
        };
        let (currency, scale) = holding
            .quote_currency
            .as_deref()
            .map(valuation::quote_unit)
            .unwrap_or((holding.currency.as_str(), 1.0));
        if backfill::ticker(book, &holding.id).is_some() {
            queries.extend(ranges(from, holding.key.clone(), scale));
        }
        let since = currencies.entry(currency.to_string()).or_insert(from);
        *since = (*since).min(from);
    }
    currencies.insert(book.view_currency.clone(), earliest);
    currencies.remove("USD");
    for (currency, from) in currencies {
        queries.extend(ranges(from, backfill::fx_symbol(&currency), 1.0));
    }
    Some(Plan {
        dates: days,
        queries,
    })
}

/// Builds the estimated rows. `prices` holds the series that came back.
pub fn rows(
    log: &Log,
    book: &Book,
    plan: &Plan,
    prices: &HashMap<String, BTreeMap<i64, f64>>,
    today: i64,
) -> (Vec<SnapshotRow>, Vec<FxRow>) {
    let mut out = Vec::new();
    for holding in &book.holdings {
        let quote = valuation::quote(book, holding);
        let to_row = valuation::convert(book, &holding.currency, &quote.currency);
        let series = backfill::ticker(book, &holding.id).and_then(|h| prices.get(&h.key));
        let rates = prices.get(&backfill::fx_symbol(&quote.currency));
        let sign = if holding.debt { -1.0 } else { 1.0 };
        struct Dated<'a> {
            bought: i64,
            quantity: f64,
            /// In the row's currency.
            cost: Option<f64>,
            lot: &'a crate::model::Lot,
        }
        let lots: Vec<Dated> = holding
            .lots
            .iter()
            .filter_map(|lot| {
                Some(Dated {
                    bought: lot.purchase_date.as_deref().and_then(dates::parse_iso)?,
                    quantity: lot.quantity.filter(|q| *q != 0.0)?,
                    cost: lot.cost_basis.zip(to_row).map(|(cost, fx)| cost * fx),
                    lot,
                })
            })
            .collect();
        // The accounts and owners this holding is spread over, in lot order.
        let mut slots: Vec<(&str, &str)> = Vec::new();
        for dated in &lots {
            let slot = (dated.lot.account.as_str(), dated.lot.owner.as_str());
            if !slots.contains(&slot) {
                slots.push(slot);
            }
        }

        for day in &plan.dates {
            let market = series.and_then(|s| backfill::on_or_before(s, *day));
            for slot in &slots {
                let held: Vec<&Dated> = lots
                    .iter()
                    .filter(|d| {
                        d.bought <= *day && (d.lot.account.as_str(), d.lot.owner.as_str()) == *slot
                    })
                    .collect();
                let Some(first) = held.first() else {
                    continue;
                };
                let quantity: f64 = held.iter().map(|d| d.quantity).sum();
                // Without a market price, each lot moves in a straight line
                // from its cost to today's value.
                let value: Option<f64> = held
                    .iter()
                    .map(|d| {
                        let unit = match (market, quote.price, d.cost) {
                            (Some(price), _, _) => price,
                            (None, Some(now), Some(cost)) => {
                                let then = cost / d.quantity;
                                let elapsed =
                                    (day - d.bought) as f64 / (today - d.bought).max(1) as f64;
                                then + (now - then) * elapsed.clamp(0.0, 1.0)
                            }
                            (None, Some(now), None) => now,
                            (None, None, _) => return None,
                        };
                        Some(unit * d.quantity)
                    })
                    .sum();
                let Some(value) = value else {
                    continue;
                };
                let costs: Vec<f64> = held.iter().filter_map(|d| d.cost).collect();
                out.push(SnapshotRow {
                    date: *day,
                    holding_id: holding.id.clone(),
                    key: holding.key.clone(),
                    asset_type: holding.asset_type.clone(),
                    subtype: holding.subtype.clone(),
                    theme: holding.theme.clone(),
                    quantity: sign * quantity,
                    price: Some(value / quantity),
                    currency: quote.currency.clone(),
                    fx_to_usd: if quote.currency == "USD" {
                        Some(1.0)
                    } else {
                        rates
                            .and_then(|s| backfill::on_or_before(s, *day))
                            .or(quote.to_usd)
                    },
                    cost_basis: (costs.len() == held.len()).then(|| costs.iter().sum()),
                    income_rate: None,
                    source: Source::Estimate,
                    account: first.lot.account.clone(),
                    owner: first.lot.owner.clone(),
                    tax_treatment: first.lot.tax_treatment.clone(),
                });
            }
        }
    }
    out.sort_by_key(|row| row.date);
    // Rates only for the dates that ended up with rows.
    let used: BTreeSet<i64> = out.iter().map(|r| r.date).collect();
    let days: Vec<i64> = used.into_iter().collect();
    (out, backfill::fx_rows(log, &days, prices))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Lot, PriceSource, Rate};

    fn day(text: &str) -> i64 {
        dates::parse_iso(text).unwrap()
    }

    fn lot(quantity: f64, date: Option<&str>, cost: Option<f64>) -> Lot {
        Lot {
            account: String::new(),
            owner: String::new(),
            tax_treatment: String::new(),
            id: "l_1".into(),
            row: 2,
            quantity: Some(quantity),
            purchase_date: date.map(str::to_string),
            cost_basis: cost,
        }
    }

    fn holding(id: &str, key: &str, source: PriceSource, price: f64, lots: Vec<Lot>) -> Holding {
        Holding {
            id: id.into(),
            row: 2,
            key: key.into(),
            name: key.into(),
            asset_type: "Stocks".into(),
            subtype: String::new(),
            theme: String::new(),
            debt: false,
            currency: "USD".into(),
            price_source: Some(source),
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

    /// First logged date is Mon 2 Nov 2026; today is Fri 6 Nov 2026.
    fn scene() -> (Log, Book) {
        let first = SnapshotRow {
            account: String::new(),
            owner: String::new(),
            tax_treatment: String::new(),
            date: day("2026-11-02"),
            holding_id: "h_aapl".into(),
            key: "AAPL".into(),
            asset_type: "Stocks".into(),
            subtype: String::new(),
            theme: String::new(),
            quantity: 15.0,
            price: Some(350.0),
            currency: "USD".into(),
            fx_to_usd: Some(1.0),
            cost_basis: None,
            income_rate: None,
            source: Source::App,
        };
        let mut house = holding(
            "h_house",
            "House",
            PriceSource::Manual,
            600_000.0,
            vec![lot(1.0, Some("2024-11-06"), Some(500_000.0))],
        );
        house.asset_type = "Real estate".into();
        let mut loan = holding(
            "h_loan",
            "Loan",
            PriceSource::Manual,
            300_000.0,
            vec![lot(1.0, Some("2024-11-06"), Some(400_000.0))],
        );
        loan.debt = true;
        let mut vod = holding(
            "h_vod",
            "LON:VOD",
            PriceSource::Ticker,
            104.0,
            vec![lot(100.0, Some("2026-10-01"), Some(90.0))],
        );
        vod.quote_currency = Some("GBX".into());
        vod.currency = "GBP".into();
        let book = Book {
            sheet_now: None,
            view_currency: "EUR".into(),
            history_estimated: false,
            holdings: vec![
                holding(
                    "h_aapl",
                    "AAPL",
                    PriceSource::Ticker,
                    350.0,
                    vec![
                        lot(10.0, Some("2026-10-15"), Some(3000.0)),
                        lot(5.0, Some("2026-10-26"), Some(1700.0)),
                        lot(7.0, None, Some(1.0)),
                    ],
                ),
                house,
                loan,
                vod,
                // Bought after first use: not part of the estimate.
                holding(
                    "h_new",
                    "MSFT",
                    PriceSource::Ticker,
                    400.0,
                    vec![lot(1.0, Some("2026-11-04"), Some(400.0))],
                ),
                // No dated lot at all.
                holding(
                    "h_cash",
                    "Cash",
                    PriceSource::Manual,
                    1.0,
                    vec![lot(5000.0, None, None)],
                ),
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
            ],
        };
        (
            Log {
                rows: vec![first],
                fx: vec![],
            },
            book,
        )
    }

    #[test]
    fn plans_weekly_points_for_the_distant_past_and_daily_for_the_last_year() {
        let (log, book) = scene();
        let plan = plan(&log, &book).unwrap();
        let first_logged = day("2026-11-02");
        let daily_from = first_logged - DAILY_DAYS;
        assert_eq!(
            *plan.dates.first().unwrap(),
            day("2024-11-08"),
            "the first Friday after the house was bought"
        );
        assert_eq!(
            *plan.dates.last().unwrap(),
            day("2026-10-30"),
            "the last weekday before first use"
        );
        assert!(plan
            .dates
            .iter()
            .filter(|d| **d < daily_from)
            .all(|d| dates::weekday(*d) == 4));
        assert!(plan
            .dates
            .iter()
            .filter(|d| **d >= daily_from)
            .all(|d| dates::is_weekday(*d)));
        assert!(plan.dates.windows(2).all(|pair| pair[0] < pair[1]));

        let wanted: Vec<(&str, bool)> = plan
            .queries
            .iter()
            .map(|q| (q.symbol.as_str(), q.weekly))
            .collect();
        // Apple and Vodafone were bought within the last year: daily only. The
        // view currency is needed from the start: weekly, then daily. MSFT
        // was bought after first use and the manual holdings have no series.
        assert_eq!(
            wanted,
            vec![
                ("AAPL", false),
                ("LON:VOD", false),
                ("CURRENCY:EURUSD", true),
                ("CURRENCY:EURUSD", false),
                ("CURRENCY:GBPUSD", false),
            ]
        );
        let aapl = &plan.queries[0];
        assert_eq!((aapl.start, aapl.end), (day("2026-10-08"), first_logged));
        assert_eq!(plan.queries[1].scale, 0.01);
    }

    #[test]
    fn there_is_nothing_to_estimate_twice_or_without_a_dated_lot() {
        let (log, mut book) = scene();
        assert_eq!(
            plan(&Log::default(), &book),
            None,
            "the first snapshot comes first"
        );
        book.history_estimated = true;
        assert_eq!(plan(&log, &book), None);
        book.history_estimated = false;
        for holding in &mut book.holdings {
            for lot in &mut holding.lots {
                lot.purchase_date = None;
            }
        }
        assert_eq!(plan(&log, &book), None);
    }

    #[test]
    fn the_estimate_reaches_back_ten_years_at_most() {
        let (log, mut book) = scene();
        book.holdings[1].lots[0].purchase_date = Some("1995-03-01".into());
        let plan = plan(&log, &book).unwrap();
        let horizon = day("2026-11-02") - MAX_YEARS * 365;
        assert!(*plan.dates.first().unwrap() >= horizon);
        assert!(plan.queries.iter().all(|q| q.start >= horizon - 14));
    }

    #[test]
    fn rows_price_tickers_from_history_and_draw_a_line_for_the_rest() {
        let (log, book) = scene();
        let plan = plan(&log, &book).unwrap();
        let today = day("2026-11-06");
        let prices = HashMap::from([
            (
                "AAPL".to_string(),
                BTreeMap::from([
                    (day("2026-10-14"), 300.0),
                    (day("2026-10-20"), 310.0),
                    (day("2026-10-27"), 340.0),
                ]),
            ),
            (
                "CURRENCY:GBPUSD".to_string(),
                BTreeMap::from([(day("2026-09-30"), 1.30)]),
            ),
            (
                "CURRENCY:EURUSD".to_string(),
                BTreeMap::from([(day("2024-11-01"), 1.05), (day("2026-10-01"), 1.08)]),
            ),
        ]);
        let (rows, fx) = rows(&log, &book, &plan, &prices, today);
        let find = |date: &str, id: &str| {
            rows.iter()
                .find(|r| r.date == day(date) && r.holding_id == id)
        };
        assert!(rows.iter().all(|r| r.source == Source::Estimate));
        assert!(rows.windows(2).all(|pair| pair[0].date <= pair[1].date));

        // Apple: nothing before the first lot, 10 shares from the 15th, 15 from the 26th.
        assert!(find("2026-10-14", "h_aapl").is_none());
        let early = find("2026-10-16", "h_aapl").unwrap();
        assert_eq!(
            (early.quantity, early.price, early.cost_basis),
            (10.0, Some(300.0), Some(3000.0))
        );
        let later = find("2026-10-28", "h_aapl").unwrap();
        assert_eq!(
            (later.quantity, later.price, later.cost_basis),
            (15.0, Some(340.0), Some(4700.0))
        );

        // The house is halfway between its cost and today's value a year in.
        let house = find("2025-11-07", "h_house").unwrap();
        assert!(
            (house.price.unwrap() - 550_068.5).abs() < 100.0,
            "{:?}",
            house.price
        );
        assert_eq!(house.quantity, 1.0);
        // The loan is a debt: negative quantity, and it shrinks toward today.
        let loan = find("2025-11-07", "h_loan").unwrap();
        assert_eq!(loan.quantity, -1.0);
        assert!(
            (loan.price.unwrap() - 349_931.5).abs() < 100.0,
            "{:?}",
            loan.price
        );

        // Vodafone's own series did not come back, so it is drawn as a line from
        // cost (0.90 a share) to today's price (1.04 pounds), with the rate
        // that did come back.
        let vod = find("2026-10-16", "h_vod").unwrap();
        assert_eq!((vod.currency.as_str(), vod.fx_to_usd), ("GBP", Some(1.30)));
        assert!(vod.price.unwrap() > 0.90 && vod.price.unwrap() < 1.04);

        // Holdings bought after first use or without dates are absent.
        assert!(!rows
            .iter()
            .any(|r| r.holding_id == "h_new" || r.holding_id == "h_cash"));
        // The undated Apple lot of 7 shares never counts.
        assert!(rows
            .iter()
            .filter(|r| r.holding_id == "h_aapl")
            .all(|r| r.quantity <= 15.0));

        // Rates are logged for the dates that have rows.
        assert!(fx
            .iter()
            .any(|r| r.currency == "EUR" && r.date == day("2024-11-08") && r.to_usd == 1.05));
        assert!(fx
            .iter()
            .any(|r| r.currency == "GBP" && r.date == day("2026-10-30") && r.to_usd == 1.30));
        assert!(fx.iter().all(|r| r.date < day("2026-11-02")));
    }
}
