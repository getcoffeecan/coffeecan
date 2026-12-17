//! Turns the book into what the apps display: values in one currency,
//! gains, day change, and totals by group. Pure arithmetic, no I/O.

use crate::dates;
use crate::model::{Book, Holding, Lot, PriceSource};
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

/// Whether the symbol is on an exchange that quotes in a minor unit, by its
/// prefix: London, Johannesburg, Tel Aviv. A price from one of these means
/// nothing until Google says which unit it is in.
pub fn quotes_in_minor_unit(key: &str) -> bool {
    key.split_once(':').is_some_and(|(exchange, _)| {
        ["LON", "JSE", "TLV"].contains(&exchange.trim().to_uppercase().as_str())
    })
}

/// Physical gold as it is weighed: so many pieces of a weight and purity.
/// A lot that has this takes its quantity from it, in troy ounces of pure
/// gold, which is what the gold price is quoted for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Pieces {
    pub count: f64,
    /// The weight of one piece, in `unit`.
    pub weight: f64,
    /// `g`, `oz` (troy ounces), `tola` or `kg`.
    pub unit: String,
    /// Purity out of 24.
    pub karat: f64,
}

pub const GRAMS_PER_TROY_OUNCE: f64 = 31.103_476_8;

impl Pieces {
    /// Grams in one of `unit`, or `None` for a unit that is not known.
    pub fn grams_per(unit: &str) -> Option<f64> {
        match unit.trim().to_ascii_lowercase().as_str() {
            "" | "g" | "gram" | "grams" => Some(1.0),
            "oz" | "ozt" | "oz t" | "troy oz" | "troy ounce" | "troy ounces" => {
                Some(GRAMS_PER_TROY_OUNCE)
            }
            "tola" | "tolas" => Some(11.663_803_8),
            "kg" | "kilo" | "kilogram" | "kilograms" => Some(1000.0),
            _ => None,
        }
    }

    /// The pure metal in troy ounces, or `None` when the unit is not known.
    pub fn fine_troy_ounces(&self) -> Option<f64> {
        let grams = Self::grams_per(&self.unit)?;
        Some(self.count * self.weight * grams * self.karat / 24.0 / GRAMS_PER_TROY_OUNCE)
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
    /// The account the lot is held in; empty for none.
    #[serde(default)]
    pub account: String,
    #[serde(default)]
    pub owner: String,
    #[serde(default)]
    pub tax_treatment: String,
    /// Set for physical gold entered by weight.
    #[serde(default)]
    pub pieces: Option<Pieces>,
    /// What the lot is, in the user's words. May be empty.
    #[serde(default)]
    pub note: String,
    /// Entered ahead of its date and not yet confirmed as made.
    #[serde(default)]
    pub planned: bool,
    /// A cost on top of the price of a property under construction.
    #[serde(default)]
    pub fee: bool,
}

/// The part of a holding that sits in one account under one owner. A holding
/// in a single account has one position; Apple shares at two brokers have two.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Position {
    pub holding_id: String,
    /// Empty for lots held outside any account.
    pub account: String,
    /// Empty when no owner is recorded.
    pub owner: String,
    /// Empty for lots held outside any account.
    pub tax_treatment: String,
    pub debt: bool,
    pub quantity: f64,
    /// In the view currency. Positive for debts too.
    pub value: Option<f64>,
    pub cost: Option<f64>,
    pub gain: Option<f64>,
    pub gain_pct: Option<f64>,
    pub day_change: Option<f64>,
    pub day_change_pct: Option<f64>,
}

/// An account, for pickers and for the accounts screen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct AccountView {
    pub id: String,
    pub name: String,
    pub owner: String,
    pub tax_treatment: String,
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
    /// What the user keeps with the holding, in their own words.
    #[serde(default)]
    pub notes: String,
    pub debt: bool,
    /// The holding's own currency: what its cost basis is in.
    pub currency: String,
    /// `ticker`, `manual`, `formula`, `estimated` (a bond valued from its
    /// cost and maturity), or `None` when there is no price.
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
    /// Annual yield as a percent of value. For a debt, its interest rate.
    #[serde(default)]
    pub yield_pct: Option<f64>,
    /// Net income per month, in the holding's currency.
    #[serde(default)]
    pub income_monthly: Option<f64>,
    /// What one unit pays over a year, in the holding's currency.
    #[serde(default)]
    pub dividend: Option<f64>,
    /// The months income is paid in, 1 to 12. Empty means every month.
    #[serde(default)]
    pub pay_months: Vec<u32>,
    /// View currency per unit of the holding's currency, today.
    #[serde(default)]
    pub currency_rate: Option<f64>,
    /// How its income is taxed: `qualified`, `ordinary`, `exempt`, or empty
    /// to let the app decide.
    #[serde(default)]
    pub tax_kind: String,
    /// Left out of target allocations.
    #[serde(default)]
    pub not_investable: bool,
    /// What a fund that spans several kinds of asset is made of. Each part
    /// is placed in target plans as if it were that subtype or type.
    #[serde(default)]
    pub counts_as: Vec<crate::allocation::CountsAs>,
    /// The day its value was last typed or confirmed, `YYYY-MM-DD`.
    #[serde(default)]
    pub reviewed: Option<String>,
    /// For a private fund: what was committed in all, in the holding's
    /// currency. Each capital call is a lot.
    #[serde(default)]
    pub commitment: Option<f64>,
    /// Set when the holding is a property still being built and paid for in
    /// instalments. Its lots are the instalments due so far.
    #[serde(default)]
    pub off_plan: Option<OffPlanView>,
    /// For a property under construction or a private fund: instalments or
    /// calls dated after today, soonest first. They are not in `lots`, and
    /// count from their date on.
    #[serde(default)]
    pub scheduled: Vec<LotView>,
    /// Income actually received from it, oldest first.
    #[serde(default)]
    pub distributions: Vec<Distribution>,
    /// Parts of it that have been sold, for sharing out what it paid while
    /// they were still held.
    #[serde(default)]
    pub sold: Vec<SoldPart>,
    /// Set when the holding is a bond. Its quantity is then a face amount
    /// and `price` is per 1 of face.
    #[serde(default)]
    pub bond: Option<BondView>,
    /// For a debt: the id of the holding it is secured by, when that holding
    /// exists. A mortgage names the property.
    #[serde(default)]
    pub secured_by: Option<String>,
    pub lots: Vec<LotView>,
}

/// Where a property under construction stands. Amounts are in the holding's
/// currency.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct OffPlanView {
    /// The agreed price of the whole property.
    pub contract_price: f64,
    /// What the whole property is worth today, as typed. The holding's
    /// value is this less `unpaid`.
    pub full_value: Option<f64>,
    /// The instalments due so far.
    pub paid: f64,
    /// What is still to pay.
    pub unpaid: f64,
}

/// A part of a holding that was sold.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct SoldPart {
    pub quantity: f64,
    /// The account it was held in; empty for none.
    #[serde(default)]
    pub account: String,
    /// `YYYY-MM-DD`, when it is known.
    pub bought: Option<String>,
    /// `YYYY-MM-DD`.
    pub sold: String,
}

/// One payment of income received from a holding.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Distribution {
    /// `YYYY-MM-DD`.
    pub date: String,
    /// The whole payment, in the holding's currency.
    pub amount: f64,
    /// Free text: dividend, interest, rent and so on. May be empty.
    pub kind: String,
    /// The account that was paid, by its name, or empty: the payment is
    /// then shared between everything held that day. (The column was a free
    /// note once; text that names no account counts as empty.)
    pub note: String,
}

/// Every account the portfolio knows by name, in lower case: those on the
/// Accounts tab, and those lots held or sold are written against.
pub(crate) fn account_names(view: &PortfolioView) -> std::collections::HashSet<String> {
    let lower = |name: &str| name.trim().to_lowercase();
    view.accounts
        .iter()
        .map(|a| lower(&a.name))
        .chain(view.holdings.iter().flat_map(|h| {
            h.lots
                .iter()
                .map(|l| lower(&l.account))
                .chain(h.sold.iter().map(|s| lower(&s.account)))
        }))
        .filter(|name| !name.is_empty())
        .collect()
}

/// The account a payment names, in lower case, when it names one.
pub(crate) fn paid_to(
    paid: &Distribution,
    accounts: &std::collections::HashSet<String>,
) -> Option<String> {
    Some(paid.note.trim().to_lowercase()).filter(|name| accounts.contains(name))
}

/// A bond's terms, for the editor and the holding row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct BondView {
    /// `YYYY-MM-DD`, or `None` when the sheet has none.
    pub maturity_date: Option<String>,
    /// Annual coupon as a percent of face.
    pub coupon_pct: Option<f64>,
    pub coupon_frequency: Option<f64>,
    /// CUSIP or ISIN; may be empty.
    pub identifier: String,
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
    /// Totals by where things are held, who owns them and how they are taxed.
    /// These add up positions, so a holding can count in several lines.
    #[serde(default)]
    pub by_account: Vec<Line>,
    #[serde(default)]
    pub by_owner: Vec<Line>,
    #[serde(default)]
    pub by_tax: Vec<Line>,
    #[serde(default)]
    pub positions: Vec<Position>,
    #[serde(default)]
    pub accounts: Vec<AccountView>,
    /// Every owner that owns something, for the owner filter.
    #[serde(default)]
    pub owners: Vec<String>,
    /// What the user typed for the tax estimate, from the Settings tab.
    #[serde(default)]
    pub tax_inputs: crate::tax::TaxInputs,
    /// Target allocations, from the Targets tab.
    #[serde(default)]
    pub plans: Vec<crate::allocation::TargetPlan>,
    /// How files from banks and brokers were read before (CSV import).
    #[serde(default)]
    pub import_setups: Vec<crate::import::ImportSetup>,
    /// What has been sold, from the Closed tab. Not narrowed to an owner.
    #[serde(default)]
    pub closed: Vec<crate::closed::ClosedLot>,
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

fn lot_view(lot: &crate::model::Lot) -> LotView {
    LotView {
        id: lot.id.clone(),
        quantity: lot.quantity,
        purchase_date: lot.purchase_date.clone(),
        cost_basis: lot.cost_basis,
        account: lot.account.clone(),
        owner: lot.owner.clone(),
        tax_treatment: lot.tax_treatment.clone(),
        pieces: lot.pieces.clone(),
        note: lot.note.clone(),
        planned: lot.planned,
        fee: lot.fee,
    }
}

fn value_holding(
    book: &Book,
    holding: &Holding,
    last: Option<&LastPrice>,
) -> (HoldingView, Vec<Position>) {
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
    let cost_fx = convert(&holding.currency);
    let unit_value = value.map(|_| price.unwrap_or(0.0) * fx.unwrap_or(0.0));
    let unit_day = match (value.filter(|_| price_date.is_none()), holding.change, fx) {
        (Some(_), Some(change), Some(fx)) => Some(change * scale * fx),
        _ => None,
    };
    // The quote's change is from the last close. What was bought since then
    // never stood at that close: its change for the day is from what was
    // paid. The day is the quote's own (its last trade), which on a weekend
    // is not today.
    let quote_day = holding
        .as_of
        .as_deref()
        .and_then(|at| at.get(..10))
        .map(str::to_string)
        .unwrap_or_else(|| {
            dates::iso(
                book.sheet_now
                    .map_or_else(dates::today_utc, |now| now.floor() as i64),
            )
        });
    let lot_day = |lot: &Lot| -> Option<f64> {
        let quantity = lot.quantity.unwrap_or(0.0);
        let by_quote = unit_day? * quantity;
        let bought_since = lot
            .purchase_date
            .as_deref()
            .is_some_and(|date| date >= quote_day.as_str());
        match (bought_since && quantity > 0.0, lot.cost_basis, cost_fx) {
            (true, Some(cost), Some(cost_fx)) => Some(unit_value? * quantity - cost * cost_fx),
            _ => Some(by_quote),
        }
    };
    let day_change = unit_day.map(|unit| {
        // The holding's own quantity, corrected for the lots bought since.
        let corrections: f64 = holding
            .lots
            .iter()
            .filter_map(|lot| Some(lot_day(lot)? - unit * lot.quantity.unwrap_or(0.0)))
            .sum();
        unit * quantity + corrections
    });
    let previous = value.zip(day_change).map(|(value, change)| value - change);

    let view = HoldingView {
        id: holding.id.clone(),
        key: holding.key.clone(),
        name: holding.name.clone(),
        asset_type: holding.asset_type.clone(),
        subtype: holding.subtype.clone(),
        theme: holding.theme.clone(),
        notes: holding.notes.clone(),
        debt: holding.debt,
        currency: holding.currency.clone(),
        price_source: holding.price_source.map(|source| {
            match source {
                PriceSource::Ticker => "ticker",
                PriceSource::Manual => "manual",
                PriceSource::Formula => "formula",
                PriceSource::Estimated => "estimated",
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
        yield_pct: holding.yield_pct,
        // Resolved to an id once every holding is known.
        secured_by: Some(holding.secured_by.clone()).filter(|key| !key.is_empty()),
        income_monthly: holding.income_monthly,
        dividend: holding.dividend,
        pay_months: holding.pay_months.clone(),
        currency_rate: convert(&holding.currency),
        tax_kind: holding.tax_kind.clone(),
        not_investable: holding.not_investable,
        counts_as: holding.counts_as.clone(),
        reviewed: holding.reviewed.clone(),
        commitment: holding.commitment,
        off_plan: holding.off_plan.as_ref().map(|plan| {
            let share: f64 = holding.lots.iter().filter_map(|l| l.quantity).sum();
            OffPlanView {
                contract_price: plan.contract_price,
                full_value: plan.full_value,
                paid: plan.contract_price * share,
                unpaid: (plan.contract_price * (1.0 - share)).max(0.0),
            }
        }),
        scheduled: holding.scheduled.iter().map(lot_view).collect(),
        distributions: {
            let key = crate::model::normalize_key(&holding.key);
            let mut paid: Vec<Distribution> = book
                .distributions
                .iter()
                .filter(|d| crate::model::normalize_key(&d.holding) == key)
                .map(|d| Distribution {
                    date: d.date.clone(),
                    amount: d.amount,
                    kind: d.kind.clone(),
                    note: d.note.clone(),
                })
                .collect();
            paid.sort_by(|a, b| a.date.cmp(&b.date));
            paid
        },
        sold: {
            let key = crate::model::normalize_key(&holding.key);
            book.closed
                .iter()
                .filter(|c| crate::model::normalize_key(&c.holding) == key)
                .map(|c| SoldPart {
                    quantity: c.quantity,
                    account: c.account.clone(),
                    bought: c.purchase_date.clone(),
                    sold: c.sale_date.clone(),
                })
                .collect()
        },
        bond: holding.bond.as_ref().map(|b| BondView {
            maturity_date: b.maturity_date.clone(),
            coupon_pct: b.coupon_pct,
            coupon_frequency: b.coupon_frequency,
            identifier: b.identifier.clone(),
        }),
        lots: holding.lots.iter().map(lot_view).collect(),
    };

    // Split the holding by where its lots are held and who owns them.
    let mut positions: Vec<Position> = Vec::new();
    let mut complete_cost: Vec<bool> = Vec::new();
    for lot in &holding.lots {
        let quantity = lot.quantity.unwrap_or(0.0);
        let index = positions
            .iter()
            .position(|p| {
                (p.account.as_str(), p.owner.as_str()) == (lot.account.as_str(), lot.owner.as_str())
            })
            .unwrap_or_else(|| {
                positions.push(Position {
                    holding_id: holding.id.clone(),
                    account: lot.account.clone(),
                    owner: lot.owner.clone(),
                    tax_treatment: lot.tax_treatment.clone(),
                    debt: holding.debt,
                    quantity: 0.0,
                    value: None,
                    cost: Some(0.0),
                    gain: None,
                    gain_pct: None,
                    day_change: None,
                    day_change_pct: None,
                });
                complete_cost.push(true);
                positions.len() - 1
            });
        let position = &mut positions[index];
        position.quantity += quantity;
        if let Some(change) = lot_day(lot) {
            position.day_change = Some(position.day_change.unwrap_or(0.0) + change);
        }
        match (lot.cost_basis, cost_fx) {
            (Some(cost), Some(fx)) => position.cost = position.cost.map(|total| total + cost * fx),
            _ if quantity != 0.0 => complete_cost[index] = false,
            _ => {}
        }
    }
    for (position, complete) in positions.iter_mut().zip(complete_cost) {
        if !complete {
            position.cost = None;
        }
        position.value = unit_value.map(|unit| unit * position.quantity);
        position.gain = match (position.value, position.cost, holding.debt) {
            (Some(value), Some(cost), false) => Some(value - cost),
            _ => None,
        };
        position.gain_pct = position
            .gain
            .zip(position.cost)
            .filter(|(_, cost)| *cost > 0.0)
            .map(|(gain, cost)| gain / cost * 100.0);
        let before = position
            .value
            .zip(position.day_change)
            .map(|(value, change)| value - change);
        position.day_change_pct = position
            .day_change
            .zip(before)
            .filter(|(_, b)| *b > 0.0)
            .map(|(change, b)| change / b * 100.0);
    }
    (view, positions)
}

/// What a line adds up: a holding, or one position of a holding.
struct Item {
    debt: bool,
    value: Option<f64>,
    cost: Option<f64>,
    gain: Option<f64>,
    day_change: Option<f64>,
}

impl From<&HoldingView> for Item {
    fn from(h: &HoldingView) -> Self {
        Item {
            debt: h.debt,
            value: h.value,
            cost: h.cost,
            gain: h.gain,
            day_change: h.day_change,
        }
    }
}

impl From<&Position> for Item {
    fn from(p: &Position) -> Self {
        Item {
            debt: p.debt,
            value: p.value,
            cost: p.cost,
            gain: p.gain,
            day_change: p.day_change,
        }
    }
}

/// Adds up the valued items.
fn line(label: &str, items: impl Iterator<Item = Item>) -> Line {
    let mut out = Line {
        label: label.to_string(),
        ..Line::default()
    };
    let (mut gain, mut gain_cost, mut gains) = (0.0, 0.0, 0);
    let (mut change, mut previous, mut changes) = (0.0, 0.0, 0);
    for item in items {
        let Some(value) = item.value else {
            continue;
        };
        let sign = if item.debt { -1.0 } else { 1.0 };
        out.holdings += 1;
        out.value += sign * value;
        if let (Some(g), Some(cost)) = (item.gain, item.cost) {
            gain += g;
            gain_cost += cost;
            gains += 1;
        }
        match item.day_change {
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

/// One line per distinct label, largest first.
fn grouped<'a, T: 'a>(items: &'a [T], label: impl Fn(&T) -> &str) -> Vec<Line>
where
    Item: From<&'a T>,
{
    let mut groups: BTreeMap<&str, Vec<&T>> = BTreeMap::new();
    for item in items.iter().filter(|i| Item::from(*i).value.is_some()) {
        groups.entry(label(item).trim()).or_default().push(item);
    }
    let mut lines: Vec<Line> = groups
        .into_iter()
        .map(|(name, members)| line(name, members.into_iter().map(Item::from)))
        .collect();
    lines.sort_by(|a, b| {
        b.value
            .abs()
            .total_cmp(&a.value.abs())
            .then_with(|| a.label.cmp(&b.label))
    });
    lines
}

/// Totals a set of valued holdings and their positions.
fn assemble(
    view_currency: &str,
    holdings: Vec<HoldingView>,
    positions: Vec<Position>,
    accounts: Vec<AccountView>,
) -> PortfolioView {
    let sum = |debt: bool| {
        holdings
            .iter()
            .filter(|h| h.debt == debt)
            .filter_map(|h| h.value)
            .sum::<f64>()
    };
    let mut owners: Vec<String> = positions
        .iter()
        .map(|p| p.owner.trim().to_string())
        .filter(|o| !o.is_empty())
        .collect();
    owners.sort();
    owners.dedup();
    PortfolioView {
        view_currency: view_currency.to_string(),
        assets: sum(false),
        debts: sum(true),
        total: line("", holdings.iter().map(Item::from)),
        by_type: grouped(&holdings, |h| &h.asset_type),
        by_subtype: grouped(&holdings, |h| &h.subtype),
        by_theme: grouped(&holdings, |h| &h.theme),
        by_account: grouped(&positions, |p| &p.account),
        by_owner: grouped(&positions, |p| &p.owner),
        by_tax: grouped(&positions, |p| &p.tax_treatment),
        unvalued: holdings.iter().filter(|h| h.value.is_none()).count() as u32,
        positions,
        accounts,
        owners,
        tax_inputs: Default::default(),
        plans: Vec::new(),
        import_setups: Vec::new(),
        closed: Vec::new(),
        holdings,
    }
}

/// Values every holding in the book's view currency and totals them.
pub fn value(book: &Book) -> PortfolioView {
    value_with(book, &LastPrices::new())
}

/// [`value`], using the last known price for holdings with none today.
pub fn value_with(book: &Book, last: &LastPrices) -> PortfolioView {
    let mut holdings = Vec::new();
    let mut positions = Vec::new();
    for holding in &book.holdings {
        let (view, parts) = value_holding(book, holding, last.get(&holding.id));
        holdings.push(view);
        positions.extend(parts);
    }
    // A debt names what secures it by key; the view gives the id, and
    // nothing when the name matches no other holding.
    for view in &mut holdings {
        let Some(key) = view.secured_by.take() else {
            continue;
        };
        let wanted = crate::model::normalize_key(&key);
        view.secured_by = book
            .holdings
            .iter()
            .find(|h| crate::model::normalize_key(&h.key) == wanted && h.id != view.id)
            .map(|h| h.id.clone());
    }
    let accounts = book
        .accounts
        .iter()
        .map(|a| AccountView {
            id: a.id.clone(),
            name: a.name.clone(),
            owner: a.owner.clone(),
            tax_treatment: a.tax_treatment.clone(),
        })
        .collect();
    let mut view = assemble(&book.view_currency, holdings, positions, accounts);
    view.tax_inputs = book.tax.clone();
    view.plans = book.plans.clone();
    view.import_setups = book.import_setups.clone();
    view.closed = book
        .closed
        .iter()
        .map(|lot| crate::closed::ClosedLot {
            to_view: convert(book, &lot.currency, &book.view_currency),
            ..lot.clone()
        })
        .collect();
    view
}

/// The same portfolio seen as one owner's: only what that owner holds, with
/// every figure and total recomputed. Holdings the owner has no part of drop
/// out; a holding shared with another owner shows this owner's share.
pub fn scope_to_owner(view: &PortfolioView, owner: &str) -> PortfolioView {
    let positions: Vec<Position> = view
        .positions
        .iter()
        .filter(|p| p.owner.trim() == owner.trim())
        .cloned()
        .collect();
    let known = account_names(view);
    let holdings = view
        .holdings
        .iter()
        .filter_map(|holding| {
            let parts: Vec<&Position> = positions
                .iter()
                .filter(|p| p.holding_id == holding.id)
                .collect();
            if parts.is_empty() {
                return None;
            }
            // A sum is only known when every part is.
            let total = |pick: fn(&Position) -> Option<f64>| {
                parts.iter().map(|p| pick(p)).sum::<Option<f64>>()
            };
            let value = total(|p| p.value);
            let cost = total(|p| p.cost);
            let gain = if holding.debt {
                None
            } else {
                value.zip(cost).map(|(v, c)| v - c)
            };
            let day_change = total(|p| p.day_change);
            let before = value.zip(day_change).map(|(v, d)| v - d);
            Some(HoldingView {
                quantity: parts.iter().map(|p| p.quantity).sum(),
                value,
                cost,
                gain,
                gain_pct: gain
                    .zip(cost)
                    .filter(|(_, c)| *c > 0.0)
                    .map(|(g, c)| g / c * 100.0),
                day_change,
                day_change_pct: day_change
                    .zip(before)
                    .filter(|(_, b)| *b > 0.0)
                    .map(|(d, b)| d / b * 100.0),
                lots: holding
                    .lots
                    .iter()
                    .filter(|l| l.owner.trim() == owner.trim())
                    .cloned()
                    .collect(),
                // The owner's part of what was paid: all of a payment to an
                // account of theirs and none of one to somebody else's; of a
                // payment to no account, a share by what they hold now.
                distributions: {
                    let part: f64 = parts.iter().map(|p| p.quantity).sum();
                    let share = if holding.quantity != 0.0 {
                        part / holding.quantity
                    } else {
                        0.0
                    };
                    let theirs = |account: &str| {
                        let same = |name: &str| name.trim().to_lowercase() == account;
                        view.accounts
                            .iter()
                            .any(|a| same(&a.name) && a.owner.trim() == owner.trim())
                            || holding
                                .lots
                                .iter()
                                .any(|l| same(&l.account) && l.owner.trim() == owner.trim())
                    };
                    holding
                        .distributions
                        .iter()
                        .filter_map(|d| match paid_to(d, &known) {
                            Some(account) => theirs(&account).then(|| d.clone()),
                            None => Some(Distribution {
                                amount: d.amount * share,
                                ..d.clone()
                            }),
                        })
                        .collect()
                },
                ..holding.clone()
            })
        })
        .collect();
    let mut scoped = assemble(
        &view.view_currency,
        holdings,
        positions,
        view.accounts.clone(),
    );
    // The filter still offers every owner.
    scoped.owners = view.owners.clone();
    scoped.tax_inputs = view.tax_inputs.clone();
    scoped.plans = view.plans.clone();
    scoped.import_setups = view.import_setups.clone();
    // What that owner sold. The Sold page narrows by owner itself and is given the whole view.
    scoped.closed = view
        .closed
        .iter()
        .filter(|lot| lot.owner.trim() == owner.trim())
        .cloned()
        .collect();
    scoped
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Lot, Rate};

    fn lot(quantity: f64, cost: Option<f64>) -> Lot {
        Lot {
            planned: false,
            fee: false,
            pieces: None,
            note: String::new(),
            account: String::new(),
            owner: String::new(),
            tax_treatment: String::new(),
            id: "l_x".into(),
            row: 2,
            quantity: Some(quantity),
            purchase_date: None,
            cost_basis: cost,
        }
    }

    fn holding(key: &str, asset_type: &str, currency: &str, price: f64, lots: Vec<Lot>) -> Holding {
        Holding {
            notes: String::new(),
            secured_by: String::new(),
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

    fn book(view: &str, holdings: Vec<Holding>) -> Book {
        Book {
            import_setups: Vec::new(),
            sheet_now: None,
            view_currency: view.into(),
            history_estimated: false,
            tax: Default::default(),
            plans: Vec::new(),
            distributions: Vec::new(),
            closed: Vec::new(),
            holdings,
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
        }
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn what_was_bought_today_changes_from_what_was_paid_not_from_the_last_close() {
        // Bought at 74.40 on a day the quote is up 1.74 from the close: the
        // buyer is down, not up.
        let mut bought = lot(10.0, Some(744.0));
        bought.purchase_date = Some("2026-12-04".into());
        let mut fund = holding("GOLDX", "Gold", "USD", 74.15, vec![bought]);
        fund.change = Some(1.74);
        fund.as_of = Some("2026-12-04 13:05".into());
        let view = value(&book("USD", vec![fund.clone()]));
        let h = &view.holdings[0];
        assert!(close(h.day_change.unwrap(), -2.5));
        assert!(close(h.day_change_pct.unwrap(), -2.5 / 744.0 * 100.0));
        assert!(close(view.positions[0].day_change.unwrap(), -2.5));
        assert!(close(view.total.day_change.unwrap(), -2.5));

        // With an older lot beside it, each counts its own way.
        let mut old = lot(10.0, Some(600.0));
        old.purchase_date = Some("2026-11-02".into());
        fund.lots.push(old);
        let view = value(&book("USD", vec![fund.clone()]));
        assert!(close(view.holdings[0].day_change.unwrap(), -2.5 + 17.4));

        // The next day the quote has moved on, and the lot goes by it.
        fund.as_of = Some("2026-12-05 10:00".into());
        let view = value(&book("USD", vec![fund]));
        assert!(close(view.holdings[0].day_change.unwrap(), 34.8));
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

    fn held(quantity: f64, cost: f64, account: &str, owner: &str, tax: &str) -> Lot {
        Lot {
            planned: false,
            fee: false,
            pieces: None,
            note: String::new(),
            id: format!("l_{account}"),
            row: 2,
            quantity: Some(quantity),
            purchase_date: None,
            cost_basis: Some(cost),
            account: account.into(),
            owner: owner.into(),
            tax_treatment: tax.into(),
        }
    }

    /// Apple at two brokers under two owners, a house held directly by the
    /// trust, and a mortgage in Isaac's name.
    fn household() -> Book {
        let mut aapl = holding(
            "AAPL",
            "Stocks",
            "USD",
            100.0,
            vec![
                held(10.0, 500.0, "Schwab", "Isaac", "Taxable"),
                held(5.0, 400.0, "Schwab", "Isaac", "Taxable"),
                held(30.0, 2400.0, "Fidelity IRA", "Trust", "Tax-deferred"),
            ],
        );
        aapl.change = Some(1.0);
        let house = holding(
            "House",
            "Real estate",
            "USD",
            500_000.0,
            vec![held(1.0, 400_000.0, "", "Trust", "")],
        );
        let mut loan = holding(
            "Loan",
            "Debt",
            "USD",
            100_000.0,
            vec![held(1.0, 150_000.0, "", "Isaac", "")],
        );
        loan.debt = true;
        book("USD", vec![aapl, house, loan])
    }

    #[test]
    fn a_holding_is_split_into_a_position_per_account() {
        let view = value(&household());
        let apple: Vec<&Position> = view
            .positions
            .iter()
            .filter(|p| p.holding_id == "h_aapl")
            .collect();
        assert_eq!(apple.len(), 2);
        let schwab = apple[0];
        assert_eq!(
            (
                schwab.account.as_str(),
                schwab.owner.as_str(),
                schwab.tax_treatment.as_str()
            ),
            ("Schwab", "Isaac", "Taxable")
        );
        assert_eq!(
            (schwab.quantity, schwab.value, schwab.cost, schwab.gain),
            (15.0, Some(1500.0), Some(900.0), Some(600.0))
        );
        assert_eq!(schwab.day_change, Some(15.0));
        assert_eq!(
            (apple[1].quantity, apple[1].value, apple[1].gain),
            (30.0, Some(3000.0), Some(600.0))
        );
        // The positions of a holding add up to the holding.
        assert_eq!(view.holdings[0].value, Some(4500.0));
        assert_eq!(view.holdings[0].lots[2].account, "Fidelity IRA");
    }

    #[test]
    fn totals_by_account_owner_and_tax_treatment() {
        let view = value(&household());
        let find =
            |lines: &[Line], label: &str| lines.iter().find(|l| l.label == label).map(|l| l.value);
        assert_eq!(find(&view.by_account, "Schwab"), Some(1500.0));
        assert_eq!(find(&view.by_account, "Fidelity IRA"), Some(3000.0));
        // The house and the loan are outside any account: 500,000 - 100,000.
        assert_eq!(find(&view.by_account, ""), Some(400_000.0));
        assert_eq!(find(&view.by_owner, "Trust"), Some(503_000.0));
        assert_eq!(find(&view.by_owner, "Isaac"), Some(1500.0 - 100_000.0));
        assert_eq!(find(&view.by_tax, "Tax-deferred"), Some(3000.0));
        assert_eq!(find(&view.by_tax, "Taxable"), Some(1500.0));
        assert_eq!(view.owners, vec!["Isaac", "Trust"]);
        // Every breakdown adds up to net worth.
        for lines in [
            &view.by_account,
            &view.by_owner,
            &view.by_tax,
            &view.by_type,
        ] {
            assert!(close(
                lines.iter().map(|l| l.value).sum::<f64>(),
                view.total.value
            ));
        }
    }

    #[test]
    fn a_portfolio_can_be_seen_as_one_owners() {
        let view = value(&household());
        let isaac = scope_to_owner(&view, "Isaac");
        // Isaac's 15 Apple shares and the loan; not the house, not the IRA.
        assert_eq!(
            isaac
                .holdings
                .iter()
                .map(|h| h.key.as_str())
                .collect::<Vec<_>>(),
            vec!["AAPL", "Loan"]
        );
        let apple = &isaac.holdings[0];
        assert_eq!(
            (apple.quantity, apple.value, apple.gain, apple.lots.len()),
            (15.0, Some(1500.0), Some(600.0), 2)
        );
        assert_eq!(
            (isaac.assets, isaac.debts, isaac.total.value),
            (1500.0, 100_000.0, -98_500.0)
        );
        assert_eq!(
            isaac
                .by_type
                .iter()
                .map(|l| l.label.as_str())
                .collect::<Vec<_>>(),
            vec!["Debt", "Stocks"]
        );
        assert_eq!(isaac.by_account.len(), 2);
        assert_eq!(
            isaac.owners, view.owners,
            "the filter still offers every owner"
        );

        let trust = scope_to_owner(&view, "Trust");
        assert_eq!(trust.total.value, 503_000.0);
        assert!(close(
            isaac.total.value + trust.total.value,
            view.total.value
        ));
        assert!(scope_to_owner(&view, "Nobody").holdings.is_empty());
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
