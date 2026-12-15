//! History the app did not log itself, reconstructed from purchase dates:
//! the time before first use, so a new user sees a chart on day one, and the
//! days since for a holding that was only entered later.
//!
//! It is an estimate and is logged as one. It only knows what is still held
//! today: lots that have a purchase date. Anything sold before it was
//! entered, and any lot without a date, is absent from it.
//!
//! For each past date, a lot counts from its purchase date. A ticker holding
//! is priced from Google's historical data. Anything else (a house, a loan, a
//! ticker whose history Google would not give) is drawn as a straight line
//! from what the lot cost on its purchase date to what it is worth today.
//!
//! The estimate is kept up to date per holding. Whenever a holding's dated
//! lots no longer match what was estimated for it (it is new, a lot was
//! added, a date or quantity changed), that holding alone is estimated
//! again. The log is append-only and its later rows win, so the new rows
//! replace the old ones, and a date the holding no longer covers gets a row
//! with a quantity of zero.

use crate::backfill::{self, Query};
use crate::dates;
use crate::history::{FxRow, Log, SnapshotRow, Source};
use crate::model::{Book, Holding, Lot};
use crate::valuation;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// How far back the estimate reaches at most.
pub const MAX_YEARS: i64 = 10;
/// The most recent stretch gets a point per weekday; before it, one per week.
pub const DAILY_DAYS: i64 = 365;

#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// Every date that gets rows, oldest first.
    pub dates: Vec<i64>,
    pub queries: Vec<Query>,
    /// The holdings to estimate again, by id, each with its dates.
    pub holdings: Vec<(String, Vec<i64>)>,
}

/// A lot that has a purchase date and holds something.
struct Dated<'a> {
    bought: i64,
    quantity: f64,
    lot: &'a Lot,
}

fn dated(holding: &Holding) -> Vec<Dated<'_>> {
    holding
        .lots
        .iter()
        .filter_map(|lot| {
            Some(Dated {
                bought: lot.purchase_date.as_deref().and_then(dates::parse_iso)?,
                quantity: lot.quantity.filter(|q| *q != 0.0)?,
                lot,
            })
        })
        .collect()
}

/// A row's place in the log: date, account, owner.
type Place = (i64, String, String);

fn place(day: i64, lot: &Lot) -> Place {
    (day, lot.account.clone(), lot.owner.clone())
}

/// The dates the log's own rows cover, and the ones an estimate may fill.
struct Calendar {
    /// The first date the app logged itself.
    first_real: i64,
    horizon: i64,
    daily_from: i64,
    /// Dates from `first_real` to yesterday that have rows of the app's own.
    real: Vec<i64>,
}

impl Calendar {
    /// `None` when the app has logged nothing yet: the first snapshot comes
    /// first.
    fn new(log: &Log, today: i64) -> Option<Self> {
        let own = || log.rows.iter().filter(|r| r.source != Source::Estimate);
        let first_real = own().map(|r| r.date).min()?;
        let real: BTreeSet<i64> = own().map(|r| r.date).filter(|d| *d < today).collect();
        Some(Self {
            first_real,
            horizon: first_real - MAX_YEARS * 365,
            daily_from: first_real - DAILY_DAYS,
            real: real.into_iter().collect(),
        })
    }

    /// The dates to estimate for something first bought on `from`: one a
    /// week (Fridays) for the distant past, every weekday for the year
    /// before first use, and after that the dates the log already has.
    fn dates(&self, from: i64) -> Vec<i64> {
        let start = from.max(self.horizon);
        let mut days: Vec<i64> = (start..self.daily_from)
            .filter(|d| dates::weekday(*d) == 4)
            .collect();
        days.extend(
            (start.max(self.daily_from)..self.first_real).filter(|d| dates::is_weekday(*d)),
        );
        days.extend(self.real.iter().filter(|d| **d >= from));
        days
    }
}

/// The dates a holding should have estimated rows for: every date of the
/// calendar from its first purchase, less the ones it has rows of the app's
/// own for.
fn dates_for(log: &Log, calendar: &Calendar, holding: &Holding, lots: &[Dated]) -> Vec<i64> {
    let Some(from) = lots.iter().map(|d| d.bought).min() else {
        return Vec::new();
    };
    let logged: BTreeSet<i64> = log
        .rows
        .iter()
        .filter(|r| r.holding_id == holding.id && r.source != Source::Estimate)
        .map(|r| r.date)
        .collect();
    calendar
        .dates(from)
        .into_iter()
        .filter(|d| !logged.contains(d))
        .collect()
}

/// The quantity each place should show, signed, and what it cost in the
/// holding's own currency: `None` when a lot there has no cost.
fn expected(
    holding: &Holding,
    lots: &[Dated],
    days: &[i64],
) -> BTreeMap<Place, (f64, Option<f64>)> {
    let sign = if holding.debt { -1.0 } else { 1.0 };
    let mut out: BTreeMap<Place, (f64, Option<f64>)> = BTreeMap::new();
    for day in days {
        for lot in lots.iter().filter(|d| d.bought <= *day) {
            let entry = out.entry(place(*day, lot.lot)).or_insert((0.0, Some(0.0)));
            entry.0 += sign * lot.quantity;
            entry.1 = entry
                .1
                .zip(lot.lot.cost_basis)
                .map(|(sum, cost)| sum + cost);
        }
    }
    out
}

/// Whether an estimated row still says what its lots cost. The cost is where
/// a holding without market prices has its line start, so a cost corrected
/// later must draw the line again. Compared only when the row is in the
/// holding's own currency: converted, it would differ with every day's rate.
fn cost_stands(row: &SnapshotRow, cost: Option<f64>, same_currency: bool) -> bool {
    match (row.cost_basis, cost) {
        (Some(logged), Some(now)) => {
            !same_currency || (logged - now).abs() <= 1e-6 * logged.abs().max(now.abs()).max(1.0)
        }
        (None, None) => true,
        _ => false,
    }
}

fn differs(a: f64, b: f64) -> bool {
    (a - b).abs() > 1e-9 * a.abs().max(b.abs()).max(1.0)
}

/// The holdings that are gone because they were sold: their estimate
/// stands, as the days they were held.
fn sold(log: &Log, book: &Book) -> HashMap<String, i64> {
    let held = book.holdings.iter().map(|h| h.id.clone()).collect();
    crate::history::sold_until(log.rows.iter(), &held, &book.closed)
}

/// Decides which holdings need estimating and what that needs. `None` when
/// the estimate matches the lots as they are.
pub fn plan(log: &Log, book: &Book, today: i64) -> Option<Plan> {
    let calendar = Calendar::new(log, today)?;
    let mut estimated: HashMap<&str, BTreeMap<Place, &SnapshotRow>> = HashMap::new();
    for row in log.rows.iter().filter(|r| r.source == Source::Estimate) {
        estimated
            .entry(row.holding_id.as_str())
            .or_default()
            .insert((row.date, row.account.clone(), row.owner.clone()), row);
    }

    let mut holdings = Vec::new();
    let mut queries = Vec::new();
    let mut currencies: BTreeMap<String, i64> = BTreeMap::new();
    let mut earliest = None;
    for holding in &book.holdings {
        let quote = valuation::quote(book, holding);
        // Without a price today there is nothing to draw towards. It waits.
        if quote.price.is_none() {
            continue;
        }
        let lots = dated(holding);
        let days = dates_for(log, &calendar, holding, &lots);
        let want = expected(holding, &lots, &days);
        let none = BTreeMap::new();
        let have = estimated.get(holding.id.as_str()).unwrap_or(&none);
        let same_currency = holding.currency == quote.currency;
        let current = want.iter().all(|(place, (quantity, cost))| {
            have.get(place).is_some_and(|row| {
                !differs(row.quantity, *quantity) && cost_stands(row, *cost, same_currency)
            })
        }) && have
            .iter()
            .all(|(place, row)| row.quantity == 0.0 || want.contains_key(place));
        if current {
            continue;
        }

        let from = lots
            .iter()
            .map(|d| d.bought)
            .min()
            .unwrap_or(calendar.first_real)
            .max(calendar.horizon);
        earliest = Some(earliest.map_or(from, |e: i64| e.min(from)));
        let until = days.last().map_or(calendar.first_real, |last| {
            (last + 1).max(calendar.first_real)
        });
        if !days.is_empty() {
            if backfill::ticker(book, &holding.id).is_some() {
                let scale = holding
                    .quote_currency
                    .as_deref()
                    .map_or(1.0, |q| valuation::quote_unit(q).1);
                queries.extend(ranges(&calendar, from, until, holding.key.clone(), scale));
            }
            let since = currencies.entry(quote.currency.clone()).or_insert(from);
            *since = (*since).min(from);
        }
        holdings.push((holding.id.clone(), days));
    }
    // Estimated rows of holdings that are gone are taken back out as well.
    // Not of what was sold: it was held until its sale.
    let sold = sold(log, book);
    let orphans = estimated.iter().any(|(id, rows)| {
        !book.holdings.iter().any(|h| h.id == *id)
            && !sold.contains_key(*id)
            && rows.values().any(|r| r.quantity != 0.0)
    });
    if holdings.is_empty() && !orphans {
        return None;
    }

    if let Some(earliest) = earliest {
        currencies.insert(book.view_currency.clone(), earliest);
    }
    currencies.remove("USD");
    let last = holdings
        .iter()
        .filter_map(|(_, days)| days.last().copied())
        .max();
    for (currency, from) in currencies {
        if let Some(last) = last {
            let until = (last + 1).max(calendar.first_real);
            queries.extend(ranges(
                &calendar,
                from,
                until,
                backfill::fx_symbol(&currency),
                1.0,
            ));
        }
    }
    let dates: BTreeSet<i64> = holdings
        .iter()
        .flat_map(|(_, days)| days.iter().copied())
        .collect();
    Some(Plan {
        dates: dates.into_iter().collect(),
        queries,
        holdings,
    })
}

/// A series from just before `from` up to `until`: weekly for the distant
/// past when it reaches that far, then daily.
fn ranges(calendar: &Calendar, from: i64, until: i64, symbol: String, scale: f64) -> Vec<Query> {
    let mut out = Vec::new();
    if from < calendar.daily_from {
        out.push(Query {
            symbol: symbol.clone(),
            scale,
            start: from - 14,
            end: calendar.daily_from + 7,
            weekly: true,
        });
    }
    out.push(Query {
        symbol,
        scale,
        start: from.max(calendar.daily_from) - 7,
        end: until,
        weekly: false,
    });
    out
}

/// Builds the estimated rows for the holdings in the plan, plus a zero row
/// for every estimated row they replace without covering. `prices` holds
/// the series that came back.
pub fn rows(
    log: &Log,
    book: &Book,
    plan: &Plan,
    prices: &HashMap<String, BTreeMap<i64, f64>>,
    today: i64,
) -> (Vec<SnapshotRow>, Vec<FxRow>) {
    let mut out = Vec::new();
    for (id, days) in &plan.holdings {
        let Some(holding) = book.holdings.iter().find(|h| h.id == *id) else {
            continue;
        };
        let quote = valuation::quote(book, holding);
        let to_row = valuation::convert(book, &holding.currency, &quote.currency);
        let series = backfill::ticker(book, &holding.id).and_then(|h| prices.get(&h.key));
        let rates = prices.get(&backfill::fx_symbol(&quote.currency));
        let sign = if holding.debt { -1.0 } else { 1.0 };
        let lots = dated(holding);
        // In the row's currency.
        let cost_of = |d: &Dated| d.lot.cost_basis.zip(to_row).map(|(cost, fx)| cost * fx);
        // The accounts and owners this holding is spread over, in lot order.
        let mut slots: Vec<(&str, &str)> = Vec::new();
        for dated in &lots {
            let slot = (dated.lot.account.as_str(), dated.lot.owner.as_str());
            if !slots.contains(&slot) {
                slots.push(slot);
            }
        }

        for day in days {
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
                        let unit = match (market, quote.price, cost_of(d)) {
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
                let costs: Vec<f64> = held.iter().filter_map(|d| cost_of(d)).collect();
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
    // Rates only for the dates that ended up with rows.
    let used: BTreeSet<i64> = out.iter().map(|r| r.date).collect();
    let days: Vec<i64> = used.into_iter().collect();

    // What was estimated before and is not any more: holdings estimated again
    // whose lots no longer cover a date, and holdings that are gone.
    let written: BTreeSet<(i64, &str, &str, &str)> = out
        .iter()
        .map(|r| {
            let (holding, account, owner) = r.slot();
            (r.date, holding, account, owner)
        })
        .collect();
    let again = |id: &str| plan.holdings.iter().any(|(planned, _)| planned == id);
    let sold = sold(log, book);
    let gone = |id: &str| !book.holdings.iter().any(|h| h.id == id) && !sold.contains_key(id);
    let zeroed: Vec<SnapshotRow> = log
        .rows
        .iter()
        .filter(|r| r.source == Source::Estimate && r.quantity != 0.0)
        .filter(|r| again(&r.holding_id) || gone(&r.holding_id))
        .filter(|r| {
            let (holding, account, owner) = r.slot();
            !written.contains(&(r.date, holding, account, owner))
        })
        .map(|r| SnapshotRow {
            quantity: 0.0,
            ..r.clone()
        })
        .collect();
    drop(written);
    out.extend(zeroed);
    out.sort_by_key(|row| row.date);
    (out, backfill::fx_rows(log, &days, prices))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{PriceSource, Rate};

    fn day(text: &str) -> i64 {
        dates::parse_iso(text).unwrap()
    }

    fn lot(quantity: f64, date: Option<&str>, cost: Option<f64>) -> Lot {
        Lot {
            planned: false,
            fee: false,
            pieces: None,
            note: String::new(),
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
            notes: String::new(),
            secured_by: String::new(),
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
            dividend: None,
            pay_months: Vec::new(),
            tax_kind: Default::default(),
            not_investable: false,
            counts_as: Vec::new(),
            reviewed: None,
            commitment: None,
            off_plan: None,
            scheduled: Vec::new(),
            bond: None,
            lots,
        }
    }

    const TODAY: &str = "2026-11-06";

    /// First logged date is Mon 2 Nov 2026, when everything but MSFT was
    /// logged; today is Fri 6 Nov 2026.
    fn scene() -> (Log, Book) {
        let logged = |id: &str| SnapshotRow {
            holding_id: id.into(),
            ..first_row()
        };
        let (log, book) = bare_scene();
        let rows = ["h_house", "h_loan", "h_vod", "h_cash"]
            .into_iter()
            .map(logged)
            .chain(log.rows)
            .collect();
        (Log { rows, fx: log.fx }, book)
    }

    fn first_row() -> SnapshotRow {
        SnapshotRow {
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
        }
    }

    /// The same, with only Apple logged on the first day.
    fn bare_scene() -> (Log, Book) {
        let first = first_row();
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
            import_setups: Vec::new(),
            sheet_now: None,
            view_currency: "EUR".into(),
            history_estimated: false,
            tax: Default::default(),
            plans: Vec::new(),
            distributions: Vec::new(),
            closed: Vec::new(),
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
        let plan = plan(&log, &book, day(TODAY)).unwrap();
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
        let today = day(TODAY);
        assert_eq!(
            plan(&Log::default(), &book, today),
            None,
            "the first snapshot comes first"
        );
        // Once its rows are in the log there is nothing left to do.
        let first = plan(&log, &book, today).unwrap();
        let (rows, fx) = rows(&log, &book, &first, &HashMap::new(), today);
        let mut done = log.clone();
        done.merge(rows, fx);
        assert_eq!(plan(&done, &book, today), None);

        for holding in &mut book.holdings {
            for lot in &mut holding.lots {
                lot.purchase_date = None;
            }
        }
        assert_eq!(plan(&log, &book, today), None);
    }

    #[test]
    fn the_estimate_reaches_back_ten_years_at_most() {
        let (log, mut book) = scene();
        book.holdings[1].lots[0].purchase_date = Some("1995-03-01".into());
        let plan = plan(&log, &book, day(TODAY)).unwrap();
        let horizon = day("2026-11-02") - MAX_YEARS * 365;
        assert!(*plan.dates.first().unwrap() >= horizon);
        assert!(plan.queries.iter().all(|q| q.start >= horizon - 14));
    }

    #[test]
    fn rows_price_tickers_from_history_and_draw_a_line_for_the_rest() {
        let (log, book) = scene();
        let plan = plan(&log, &book, day(TODAY)).unwrap();
        let today = day(TODAY);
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

    /// Everything estimated once, as the log has it afterwards.
    fn estimated() -> (Log, Book) {
        let (mut log, book) = scene();
        let today = day(TODAY);
        let first = plan(&log, &book, today).unwrap();
        let (rows, fx) = rows(&log, &book, &first, &HashMap::new(), today);
        log.merge(rows, fx);
        (log, book)
    }

    #[test]
    fn a_holding_added_later_is_estimated_by_itself() {
        let (log, mut book) = estimated();
        let today = day(TODAY);
        // A fund bought a month before first use, entered only now.
        book.holdings.push(holding(
            "h_fund",
            "VTI",
            PriceSource::Ticker,
            200.0,
            vec![lot(10.0, Some("2026-10-05"), Some(1900.0))],
        ));
        let plan = plan(&log, &book, today).unwrap();
        assert_eq!(plan.holdings.len(), 1);
        assert_eq!(plan.holdings[0].0, "h_fund");
        let symbols: Vec<&str> = plan.queries.iter().map(|q| q.symbol.as_str()).collect();
        assert_eq!(symbols, vec!["VTI", "CURRENCY:EURUSD"]);
        // From its purchase, through the day the app first logged (when it
        // was not known yet), up to yesterday at most.
        assert_eq!(*plan.dates.first().unwrap(), day("2026-10-05"));
        assert_eq!(*plan.dates.last().unwrap(), day("2026-11-02"));

        let (rows, _) = rows(&log, &book, &plan, &HashMap::new(), today);
        assert!(rows.iter().all(|r| r.holding_id == "h_fund"));
        assert!(rows.iter().any(|r| r.date == day("2026-11-02")));
        assert!(rows.iter().all(|r| r.quantity == 10.0));
    }

    #[test]
    fn a_changed_lot_replaces_the_estimate_and_takes_back_what_no_longer_holds() {
        let (log, mut book) = estimated();
        let today = day(TODAY);
        // The first Apple lot turns out to have been bought a week later,
        // and was 12 shares, not 10.
        book.holdings[0].lots[0].purchase_date = Some("2026-10-22".into());
        book.holdings[0].lots[0].quantity = Some(12.0);
        let plan = plan(&log, &book, today).unwrap();
        assert_eq!(plan.holdings.len(), 1);
        assert_eq!(plan.holdings[0].0, "h_aapl");

        let (rows, _) = rows(&log, &book, &plan, &HashMap::new(), today);
        let on = |date: &str| rows.iter().find(|r| r.date == day(date)).unwrap();
        // The week it was not held yet is zeroed, not left as it was.
        assert_eq!(on("2026-10-16").quantity, 0.0);
        assert_eq!(on("2026-10-23").quantity, 12.0);
        assert_eq!(on("2026-10-28").quantity, 17.0);

        let mut after = log.clone();
        after.merge(rows, Vec::new());
        assert_eq!(super::plan(&after, &book, today), None);
    }

    #[test]
    fn a_corrected_cost_draws_the_line_again() {
        let (log, mut book) = estimated();
        let today = day(TODAY);
        // The house cost 400,000, not 500,000: its line started too high.
        let house = book
            .holdings
            .iter()
            .position(|h| h.id == "h_house")
            .unwrap();
        book.holdings[house].lots[0].cost_basis = Some(400_000.0);
        let plan = plan(&log, &book, today).unwrap();
        assert_eq!(plan.holdings.len(), 1);
        assert_eq!(plan.holdings[0].0, "h_house");

        let (rows, _) = rows(&log, &book, &plan, &HashMap::new(), today);
        let first = rows.iter().min_by_key(|r| r.date).unwrap();
        assert_eq!(first.cost_basis, Some(400_000.0));
        assert!(
            first.price.unwrap() < 410_000.0,
            "the line starts at the new cost"
        );

        let mut after = log.clone();
        after.merge(rows, Vec::new());
        assert_eq!(super::plan(&after, &book, today), None);
    }

    #[test]
    fn a_deleted_holding_leaves_the_estimate() {
        let (log, mut book) = estimated();
        let today = day(TODAY);
        book.holdings.retain(|h| h.id != "h_house");
        let plan = plan(&log, &book, today).unwrap();
        assert!(plan.holdings.is_empty());
        assert!(plan.queries.is_empty());
        let (rows, _) = rows(&log, &book, &plan, &HashMap::new(), today);
        assert!(!rows.is_empty());
        assert!(rows
            .iter()
            .all(|r| r.holding_id == "h_house" && r.quantity == 0.0));

        let mut after = log.clone();
        after.merge(rows, Vec::new());
        assert_eq!(super::plan(&after, &book, today), None);
    }
}
