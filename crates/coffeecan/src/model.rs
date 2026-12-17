//! Holdings and lots as the app understands them, built from the raw sheet.
//!
//! Building never fails. Anything the user needs to look at becomes a
//! [`Notice`], and the affected value is left out instead of guessed.

use crate::dates;
use crate::formulas;
use crate::layout::{self, meta, setting, tab};
use crate::raw::{Cell, Computed, Entered, Row, Spreadsheet, Tab, EMPTY_CELL};
use crate::repair::{Plan, Repair};
use crate::valuation::Pieces;
use std::collections::{BTreeMap, HashMap};

/// Where a holding's price comes from, inferred from its price cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PriceSource {
    /// The app's own GOOGLEFINANCE formula.
    Ticker,
    /// A number the user typed.
    Manual,
    /// Any other formula the user wrote.
    Formula,
    /// A bond with an empty price cell: worked out by the app from what each
    /// lot cost and the face value paid at maturity.
    Estimated,
}

/// The value of [`Holding::kind`] cell that marks a bond.
pub const KIND_BOND: &str = "bond";

/// The terms of a bond, bill, note or anything else that pays its face value
/// on a set date. A lot's quantity is the face amount bought, and the price
/// cell holds the price per 100 of face, as brokers quote it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Bond {
    /// ISO date. `None` when the cell is empty or not a date.
    pub maturity_date: Option<String>,
    /// Annual coupon as a percent of face. `None` for bills.
    pub coupon_pct: Option<f64>,
    /// Coupon payments per year.
    pub coupon_frequency: Option<f64>,
    /// CUSIP, ISIN or whatever identifies the issue. May be empty.
    pub identifier: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Lot {
    pub id: String,
    /// 1-based row in the Lots tab.
    pub row: usize,
    pub quantity: Option<f64>,
    /// ISO date, `YYYY-MM-DD`.
    pub purchase_date: Option<String>,
    /// Total for the lot, in the holding's currency.
    pub cost_basis: Option<f64>,
    /// The account the lot is held in, by name. Empty for lots held outside
    /// any account.
    pub account: String,
    /// Who owns the lot: the account's owner, or the lot's own for lots
    /// outside any account. May be empty.
    pub owner: String,
    /// The account's tax treatment. Empty for lots outside any account.
    pub tax_treatment: String,
    /// Physical gold as it is weighed, when the lot was entered that way.
    pub pieces: Option<Pieces>,
    /// What the lot is, in the user's words. May be empty.
    pub note: String,
    /// Entered ahead of its date and not yet confirmed as made.
    pub planned: bool,
    /// Paid on top of the price of a property under construction: a tax, a
    /// registration or closing fee. It is money in, and buys no part of the
    /// property.
    pub fee: bool,
}

/// Where assets are held: a brokerage account, a bank account, a pension.
#[derive(Debug, Clone, PartialEq)]
pub struct Account {
    pub id: String,
    /// 1-based row in the Accounts tab.
    pub row: usize,
    /// What the user calls it, such as "Schwab brokerage ..123". Unique.
    pub name: String,
    /// The person or entity that owns everything in it. May be empty.
    pub owner: String,
    /// Free text; `Taxable` when the cell is empty.
    pub tax_treatment: String,
}

/// The tax treatment an account has when its cell is empty.
pub const DEFAULT_TAX_TREATMENT: &str = "Taxable";

#[derive(Debug, Clone, PartialEq)]
pub struct Holding {
    pub id: String,
    /// 1-based row in the Holdings tab.
    pub row: usize,
    /// Symbol for ticker holdings, a name for others. May be empty.
    pub key: String,
    pub name: String,
    pub asset_type: String,
    pub subtype: String,
    pub theme: String,
    /// What the user keeps with the holding, in their own words.
    pub notes: String,
    /// True when the holding is a liability and counts negative.
    pub debt: bool,
    /// ISO code as entered or detected. Cost basis is in this currency.
    pub currency: String,
    /// `None` when the price cell is empty.
    pub price_source: Option<PriceSource>,
    /// Per unit, in the unit Google quotes (pence for London listings). For
    /// a bond, per 1 of face: the cell's per-100 price divided by 100, or the
    /// app's estimate when the cell is empty.
    pub price: Option<f64>,
    pub price_error: Option<String>,
    /// Day change per unit, same unit as `price`.
    pub change: Option<f64>,
    /// What Google says the quote is in, such as `GBX`.
    pub quote_currency: Option<String>,
    /// Time of the last trade, `YYYY-MM-DD HH:MM` in the spreadsheet's zone.
    pub as_of: Option<String>,
    /// Annual yield as a percent of value.
    pub yield_pct: Option<f64>,
    /// Net income per month, in the holding's currency.
    pub income_monthly: Option<f64>,
    /// What one unit pays over a year, in the holding's currency.
    pub dividend: Option<f64>,
    /// The months income is paid in, 1 to 12. Empty means every month.
    pub pay_months: Vec<u32>,
    /// How its income is taxed: `qualified`, `ordinary`, `exempt`, or empty
    /// to let the app decide.
    pub tax_kind: String,
    /// Left out of target allocations.
    pub not_investable: bool,
    /// What a fund that spans several kinds of asset is made of.
    pub counts_as: Vec<crate::allocation::CountsAs>,
    /// The day its value was last typed or confirmed, `YYYY-MM-DD`.
    pub reviewed: Option<String>,
    /// For a private fund: what was committed in all.
    pub commitment: Option<f64>,
    /// Set when the holding is a property still being built and paid for.
    pub off_plan: Option<OffPlan>,
    /// For a property under construction or a private fund: instalments or
    /// calls dated after today, soonest first. They count from their date on.
    pub scheduled: Vec<Lot>,
    /// Set when the holding is a bond.
    pub bond: Option<Bond>,
    /// For a debt: the key of the holding it is secured by. Empty for none.
    pub secured_by: String,
    pub lots: Vec<Lot>,
}

/// A property bought before it is built and paid for in instalments. Each
/// lot is an instalment: its quantity is its share of the contract price,
/// and its date is when it is due. An instalment counts from its date on, so
/// the schedule can be entered ahead of time.
#[derive(Debug, Clone, PartialEq)]
pub struct OffPlan {
    /// The agreed price of the whole property, in the holding's currency.
    pub contract_price: f64,
    /// What the whole property is worth today, as typed. The holding's own
    /// price is this less what is still to pay.
    pub full_value: Option<f64>,
}

impl Holding {
    /// Every row of the Lots tab that belongs to the holding: what it holds,
    /// and the instalments or calls still to come.
    pub fn all_lots(&self) -> impl Iterator<Item = &Lot> {
        self.lots.iter().chain(self.scheduled.iter())
    }

    pub fn quantity(&self) -> f64 {
        self.lots.iter().filter_map(|l| l.quantity).sum()
    }

    pub fn cost_basis(&self) -> f64 {
        self.lots.iter().filter_map(|l| l.cost_basis).sum()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Rate {
    pub currency: String,
    pub to_usd: Option<f64>,
}

/// A lot whose holding could not be found.
#[derive(Debug, Clone, PartialEq)]
pub struct OrphanLot {
    /// What the lot's holding cell says.
    pub holding: String,
    pub lot: Lot,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Book {
    /// Value of the Settings `now` cell (`=NOW()`), as a date serial. It
    /// changes whenever the sheet recalculates.
    pub sheet_now: Option<f64>,
    pub view_currency: String,
    /// True once history before first use has been reconstructed from
    /// purchase dates. That is done once.
    pub history_estimated: bool,
    /// What the user typed for the tax estimate.
    pub tax: crate::tax::TaxInputs,
    /// Target allocations, from the Targets tab.
    pub plans: Vec<crate::allocation::TargetPlan>,
    /// How files from banks and brokers were read before, from a Settings
    /// row: where their columns are, never what they held.
    pub import_setups: Vec<crate::import::ImportSetup>,
    /// Income received, from the Distributions tab, in the order of its
    /// rows. Includes payments by holdings that are gone.
    pub distributions: Vec<DistributionRow>,
    /// What has been sold, from the Closed tab, in the order of its rows.
    pub closed: Vec<crate::closed::ClosedLot>,
    pub holdings: Vec<Holding>,
    pub accounts: Vec<Account>,
    pub orphan_lots: Vec<OrphanLot>,
    pub rates: Vec<Rate>,
}

/// Something in the sheet the user should look at. Rows are 1-based.
#[derive(Debug, Clone, PartialEq)]
pub enum Notice {
    /// Two or more holdings share a symbol or name.
    DuplicateKey { key: String, rows: Vec<usize> },
    /// A holding has no symbol or name.
    MissingKey { row: usize },
    /// A lot names a holding that does not exist.
    OrphanLot { row: usize, holding: String },
    /// A cell that should hold a number holds something else.
    NotANumber {
        tab: &'static str,
        row: usize,
        column: &'static str,
        found: String,
    },
    /// A purchase date that is neither a date nor `YYYY-MM-DD` text.
    BadDate { row: usize, found: String },
    /// A currency that is not a three-letter code.
    BadCurrency { row: usize, found: String },
    /// The price cell evaluates to an error; `message` is Google's.
    PriceError {
        row: usize,
        key: String,
        message: String,
    },
    /// The price cell is empty.
    NoPrice { row: usize, key: String },
    /// A lot names an account that is not in the Accounts tab.
    UnknownAccount { row: usize, account: String },
    /// Two or more accounts share a name.
    DuplicateAccount { name: String, rows: Vec<usize> },
    /// A row of the Accounts tab has no name.
    UnnamedAccount { row: usize },
    /// A bond has no maturity date, or one that is not a date.
    NoMaturity { row: usize, key: String },
    /// A bond's maturity date has passed. `date` is ISO.
    Matured { key: String, date: String },
}

impl std::fmt::Display for Notice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Notice::DuplicateKey { key, rows } => {
                let rows: Vec<String> = rows.iter().map(usize::to_string).collect();
                write!(
                    f,
                    "\"{key}\" appears more than once in Holdings (rows {}).",
                    rows.join(", ")
                )
            }
            Notice::MissingKey { row } => {
                write!(f, "The holding on row {row} has no symbol or name.")
            }
            Notice::OrphanLot { row, holding } => {
                write!(
                    f,
                    "The lot on row {row} names \"{holding}\", which is not a holding."
                )
            }
            Notice::NotANumber {
                tab,
                row,
                column,
                found,
            } => {
                write!(
                    f,
                    "Row {row} of {tab}: {column} should be a number but is \"{found}\"."
                )
            }
            Notice::BadDate { row, found } => {
                write!(
                    f,
                    "The lot on row {row} has a purchase date that is not a date: \"{found}\"."
                )
            }
            Notice::BadCurrency { row, found } => {
                write!(f, "The holding on row {row} has \"{found}\" as its currency; use a three-letter code.")
            }
            Notice::PriceError { key, message, .. } => write!(f, "No price for {key}: {message}"),
            Notice::NoPrice { row, key } => write!(f, "{key} (row {row}) has no price."),
            Notice::UnknownAccount { row, account } => {
                write!(f, "The lot on row {row} names the account \"{account}\", which is not in Accounts.")
            }
            Notice::DuplicateAccount { name, rows } => {
                let rows: Vec<String> = rows.iter().map(usize::to_string).collect();
                write!(
                    f,
                    "\"{name}\" appears more than once in Accounts (rows {}).",
                    rows.join(", ")
                )
            }
            Notice::UnnamedAccount { row } => write!(f, "The account on row {row} has no name."),
            Notice::NoMaturity { row, key } => {
                write!(f, "{key} (row {row}) is a bond but has no maturity date.")
            }
            Notice::Matured { key, date } => write!(
                f,
                "{key} matured on {date}. If it has been paid out, remove it or move it to cash."
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Built {
    pub book: Book,
    pub notices: Vec<Notice>,
    /// Writes that keep lots attached to their holdings.
    pub plan: Plan,
}

/// Case- and space-insensitive form of a key, for matching lots to holdings.
/// Why a price cell has no price, in a line for the user. A symbol Google
/// does not know comes back from the sheet as "When evaluating
/// GOOGLEFINANCE, the query for the symbol: 'ONT' returned no data.", which
/// says neither what to do nor that the exchange may be what is missing
/// (Isaac, 2026-12-05: a London share needed LON:VOD).
fn plain_price_error(message: &str, key: &str, source: Option<PriceSource>) -> String {
    let lower = message.to_lowercase();
    let unknown = lower.contains("no data") || lower.contains("not found");
    if source == Some(PriceSource::Ticker) && unknown {
        format!(
            "Google Finance has no price for {key}. Check the symbol, and put its exchange before it, as in LON:VOD."
        )
    } else if lower.contains("allow access") && lower.contains("external") {
        // IMPORTDATA and its like fetch nothing until the spreadsheet's
        // owner has agreed to it, once, in Google Sheets itself.
        "Google Sheets has not been allowed to fetch this formula's data yet. Open the spreadsheet in a browser on a computer and choose Allow access, once.".to_string()
    } else {
        // Anything else Google says is kept as it said it.
        message.to_string()
    }
}

pub fn normalize_key(key: &str) -> String {
    key.trim().to_uppercase()
}

pub(crate) fn is_currency_code(text: &str) -> bool {
    text.len() == 3 && text.bytes().all(|b| b.is_ascii_alphabetic())
}

/// Sheets date serial to an ISO date. Serial 0 is 1899-12-30.
/// Sheets date-time serial to `YYYY-MM-DD HH:MM`.
pub fn datetime_from_serial(serial: f64) -> Option<String> {
    let date = date_from_serial(serial)?;
    let minutes = (serial.fract() * 1440.0).round() as u32;
    Some(format!(
        "{date} {:02}:{:02}",
        (minutes / 60).min(23),
        minutes % 60
    ))
}

pub fn date_from_serial(serial: f64) -> Option<String> {
    if !(1.0..=2_958_465.0).contains(&serial) {
        return None;
    }
    // Days since 1970-01-01, then the civil-from-days algorithm.
    let z = serial.floor() as i64 - 25_569 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    Some(format!("{year:04}-{month:02}-{day:02}"))
}

pub(crate) fn is_iso_date(text: &str) -> bool {
    let b = text.as_bytes();
    let digits = |range: std::ops::Range<usize>| b[range].iter().all(u8::is_ascii_digit);
    let parse = |range: std::ops::Range<usize>| text[range].parse::<u32>().unwrap_or(0);
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && digits(0..4)
        && digits(5..7)
        && digits(8..10)
        && (1..=12).contains(&parse(5..7))
        && (1..=31).contains(&parse(8..10))
}

/// Reads cells of one tab by column key, collecting notices as it goes.
struct Reader {
    name: &'static str,
    columns: HashMap<&'static str, usize>,
}

impl Reader {
    fn new(tab: &Tab, name: &'static str) -> Self {
        let spec = layout::tab_spec(name).expect("known tab");
        let columns = spec
            .columns
            .iter()
            .filter_map(|c| Some((c.key, tab.column(c.key)?)))
            .collect();
        Self { name, columns }
    }

    fn column(&self, key: &str) -> Option<usize> {
        self.columns.get(key).copied()
    }

    fn cell<'r>(&self, row: &'r Row, key: &str) -> &'r Cell {
        self.column(key).map_or(&EMPTY_CELL, |c| row.cell(c))
    }

    fn text(&self, row: &Row, key: &str) -> String {
        self.cell(row, key).text().unwrap_or_default()
    }

    fn number(&self, row: &Row, key: &'static str, notices: &mut Vec<Notice>) -> Option<f64> {
        let cell = self.cell(row, key);
        let found = match &cell.computed {
            Computed::Number(n) => return Some(*n),
            Computed::Empty => return None,
            Computed::Error(message) => message.clone(),
            _ => cell.text().unwrap_or_default(),
        };
        notices.push(Notice::NotANumber {
            tab: self.name,
            row: row.index + 1,
            column: key,
            found,
        });
        None
    }
}

fn key_value_rows(tab: &Tab, key_column: &str, value_column: &str) -> Vec<(String, Cell)> {
    let (Some(k), Some(v)) = (tab.column(key_column), tab.column(value_column)) else {
        return Vec::new();
    };
    tab.data_rows()
        .filter_map(|r| Some((r.cell(k).text()?, r.cell(v).clone())))
        .collect()
}

fn build_holding(reader: &Reader, row: &Row, id: &str, notices: &mut Vec<Notice>) -> Holding {
    let at = row.index + 1;
    let key = reader.text(row, "key");
    if key.is_empty() {
        notices.push(Notice::MissingKey { row: at });
    }

    let price_cell = reader.cell(row, "price");
    let price_source = match &price_cell.entered {
        Entered::Empty => None,
        Entered::Formula(formula) => {
            let key_cell = reader.column("key").map(|c| formulas::a1(c, row.index));
            Some(match key_cell {
                Some(cell) if formulas::is_app_price(formula, &cell) => PriceSource::Ticker,
                _ => PriceSource::Formula,
            })
        }
        _ => Some(PriceSource::Manual),
    };
    let bond = build_bond(reader, row, &key, notices);
    // A bond's price is entered per 100 of face. An empty cell is not a
    // missing price for a bond: the app estimates it once the lots are known.
    let price = price_cell
        .number()
        .map(|p| if bond.is_some() { p / 100.0 } else { p });
    let price_error = match (&price_cell.computed, price_source) {
        (_, None) => {
            if bond.is_none() {
                notices.push(Notice::NoPrice {
                    row: at,
                    key: key.clone(),
                });
            }
            None
        }
        (Computed::Number(_), _) => None,
        (Computed::Error(message), source) => Some(plain_price_error(message, &key, source)),
        (_, _) => Some(format!(
            "'{}' is not a number",
            price_cell.text().unwrap_or_default()
        )),
    };
    if let Some(message) = &price_error {
        notices.push(Notice::PriceError {
            row: at,
            key: key.clone(),
            message: message.clone(),
        });
    }

    let quote_currency =
        Some(reader.text(row, "quote_currency").to_uppercase()).filter(|c| is_currency_code(c));
    // Google now and then gives a price and leaves out what it is quoted in.
    // On an exchange that quotes in a minor unit, taking that price as
    // pounds would count the holding a hundred times over: it is a missing
    // price instead, and the holding stands at the last price seen.
    let price_error = match price_error {
        None if price_source == Some(PriceSource::Ticker)
            && price.is_some()
            && quote_currency.is_none()
            // Asked and not answered. A cell with no formula yet is filled
            // in by the upkeep that follows the first read.
            && matches!(reader.cell(row, "quote_currency").entered, Entered::Formula(_))
            && crate::valuation::quotes_in_minor_unit(&key) =>
        {
            let message = format!(
                "Google gave a price for {key} without saying whether it is in pence. It is shown at its last price until Google does."
            );
            notices.push(Notice::PriceError {
                row: at,
                key: key.clone(),
                message: message.clone(),
            });
            Some(message)
        }
        other => other,
    };
    let entered_currency = reader.text(row, "currency").to_uppercase();
    let currency = if is_currency_code(&entered_currency) {
        entered_currency
    } else {
        if !entered_currency.is_empty() {
            notices.push(Notice::BadCurrency {
                row: at,
                found: entered_currency,
            });
        }
        // London quotes are in pence (GBX); the holding itself is in pounds.
        match quote_currency.as_deref() {
            Some("GBX") => "GBP".to_string(),
            Some(code) => code.to_string(),
            None => "USD".to_string(),
        }
    };

    let debt = truthy(&reader.cell(row, "debt").computed);
    let not_investable = truthy(&reader.cell(row, "not_investable").computed);
    let name = Some(reader.text(row, "name"))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| key.clone());

    Holding {
        id: id.to_string(),
        row: at,
        name,
        asset_type: reader.text(row, "type"),
        subtype: reader.text(row, "subtype"),
        theme: reader.text(row, "theme"),
        notes: reader.text(row, "notes").trim().to_string(),
        debt,
        currency,
        price_source,
        price,
        price_error,
        // An empty or failing change formula is normal (manual holdings).
        change: reader.cell(row, "change").number(),
        quote_currency,
        as_of: reader
            .cell(row, "as_of")
            .number()
            .and_then(datetime_from_serial),
        secured_by: reader.text(row, "secured_by").trim().to_string(),
        yield_pct: reader.number(row, "yield_pct", notices),
        income_monthly: reader.number(row, "income_monthly", notices),
        dividend: reader.number(row, "dividend", notices),
        pay_months: parse_months(&reader.text(row, "pay_months")),
        not_investable,
        counts_as: crate::allocation::parse_counts(&reader.text(row, "counts_as")),
        reviewed: date_of(reader.cell(row, "reviewed")).ok().flatten(),
        commitment: reader.number(row, "commitment", notices),
        off_plan: reader
            .number(row, "contract_price", notices)
            .filter(|price| *price > 0.0 && !debt)
            .map(|contract_price| OffPlan {
                contract_price,
                full_value: None,
            }),
        scheduled: Vec::new(),
        tax_kind: Some(reader.text(row, "tax_kind").trim().to_ascii_lowercase())
            .filter(|kind| crate::tax::TAX_KINDS.contains(&kind.as_str()))
            .unwrap_or_default(),
        bond,
        lots: Vec::new(),
        key,
    }
}

/// A date cell: a real date, or ISO text. `Err` holds what was found instead.
fn date_of(cell: &Cell) -> std::result::Result<Option<String>, String> {
    let date = match &cell.computed {
        Computed::Empty => return Ok(None),
        Computed::Number(serial) => date_from_serial(*serial),
        _ => cell.text().filter(|t| is_iso_date(t)),
    };
    date.map(Some).ok_or_else(|| {
        cell.text()
            .or(cell.error().map(str::to_string))
            .unwrap_or_default()
    })
}

fn build_bond(reader: &Reader, row: &Row, key: &str, notices: &mut Vec<Notice>) -> Option<Bond> {
    if !reader
        .text(row, "kind")
        .trim()
        .eq_ignore_ascii_case(KIND_BOND)
    {
        return None;
    }
    let maturity_date = date_of(reader.cell(row, "maturity_date")).unwrap_or(None);
    if maturity_date.is_none() {
        notices.push(Notice::NoMaturity {
            row: row.index + 1,
            key: key.to_string(),
        });
    }
    Some(Bond {
        maturity_date,
        coupon_pct: reader.number(row, "coupon_pct", notices),
        coupon_frequency: reader.number(row, "coupon_frequency", notices),
        identifier: reader.text(row, "identifier"),
    })
}

/// What a bond is worth per 1 of face on `today`, from its lots: each lot
/// moves in a straight line from what it cost on its purchase date to its
/// face value at maturity. A lot with no cost counts at face; one with a cost
/// but no date stays at cost until maturity.
pub fn accreted_price(lots: &[Lot], maturity: i64, today: i64) -> f64 {
    let mut face = 0.0;
    let mut value = 0.0;
    for lot in lots {
        let Some(quantity) = lot.quantity.filter(|q| *q != 0.0) else {
            continue;
        };
        let bought = lot.purchase_date.as_deref().and_then(dates::parse_iso);
        face += quantity;
        value += match (lot.cost_basis, bought) {
            _ if today >= maturity => quantity,
            (Some(cost), Some(bought)) if bought < maturity => {
                let done = (today - bought) as f64 / (maturity - bought) as f64;
                cost + (quantity - cost) * done.clamp(0.0, 1.0)
            }
            (Some(cost), _) => cost,
            (None, _) => quantity,
        };
    }
    if face == 0.0 {
        1.0
    } else {
        value / face
    }
}

/// Gives bonds with an empty price cell their estimated price, and notes the
/// ones that have matured.
fn settle_bonds(holdings: &mut [Holding], today: i64, notices: &mut Vec<Notice>) {
    for holding in holdings {
        let Some(maturity) = holding.bond.as_ref().and_then(|b| b.maturity_date.clone()) else {
            continue;
        };
        let Some(day) = dates::parse_iso(&maturity) else {
            continue;
        };
        if holding.price_source.is_none() {
            holding.price = Some(accreted_price(&holding.lots, day, today));
            holding.price_source = Some(PriceSource::Estimated);
        }
        if today >= day {
            notices.push(Notice::Matured {
                key: holding.key.clone(),
                date: maturity,
            });
        }
    }
}

/// The weight columns of a lot, when it has a weight and a purity. A missing
/// count is one piece; a missing unit is grams.
/// One payment received, as the Distributions tab holds it.
#[derive(Debug, Clone, PartialEq)]
pub struct DistributionRow {
    /// The holding that paid, by its symbol or name as written.
    pub holding: String,
    /// `YYYY-MM-DD`.
    pub date: String,
    /// The whole payment, in the holding's currency.
    pub amount: f64,
    pub kind: String,
    pub note: String,
}

/// The payments in the Distributions tab. A row with no holding, no
/// readable date or no amount is passed over.
/// Sets aside what is dated after `today` for the two kinds of holding that
/// are paid for over time, so a schedule can be entered ahead: a property
/// under construction and a private fund. What is due counts; the rest waits.
///
/// A property under construction then gets its price: with a share `f` of
/// the contract price `P` paid and the whole property worth `V`, what is
/// owned is `V` less the `(1 - f) * P` still to pay, so each unit of `f` is
/// worth that over `f`.
///
/// A private fund is one thing worth its latest value, and each call owns
/// the part of it that it paid for: the calls' quantities are made to add up
/// to one again when a call has fallen due since they were written.
fn settle_scheduled(holdings: &mut [Holding], today: i64) {
    for holding in holdings {
        if holding.debt || (holding.off_plan.is_none() && holding.commitment.is_none()) {
            continue;
        }
        if let Some(plan) = &holding.off_plan {
            let price = plan.contract_price;
            for lot in &mut holding.lots {
                // A fee or tax is money in that pays off none of the price.
                if lot.fee {
                    lot.quantity = Some(0.0);
                    continue;
                }
                // The amount is what counts, and the share follows from it. A
                // row with only a share (0.1 of the price) gets its amount.
                match (lot.quantity, lot.cost_basis) {
                    (Some(share), None) => lot.cost_basis = Some(share * price),
                    (_, Some(amount)) => lot.quantity = Some(amount / price),
                    _ => {}
                }
            }
        }
        let due = |lot: &Lot| {
            lot.purchase_date
                .as_deref()
                .and_then(dates::parse_iso)
                .is_none_or(|day| day <= today)
        };
        let (paid, mut scheduled): (Vec<Lot>, Vec<Lot>) =
            std::mem::take(&mut holding.lots).into_iter().partition(due);
        scheduled.sort_by(|a, b| a.purchase_date.cmp(&b.purchase_date));
        holding.lots = paid;
        holding.scheduled = scheduled;

        if let Some(plan) = holding.off_plan.as_mut() {
            plan.full_value = holding.price;
            let share: f64 = holding.lots.iter().filter_map(|l| l.quantity).sum();
            if let (Some(value), true) = (holding.price, share > 0.0) {
                let unpaid = (plan.contract_price * (1.0 - share)).max(0.0);
                holding.price = Some((value - unpaid) / share);
            }
        } else {
            // Each call owns the part of the fund that it paid for.
            let total: f64 = holding.lots.iter().filter_map(|l| l.cost_basis).sum();
            let costed = holding
                .lots
                .iter()
                .all(|l| l.cost_basis.is_some_and(|c| c > 0.0));
            if costed && total > 0.0 {
                for lot in &mut holding.lots {
                    lot.quantity = lot.cost_basis.map(|cost| cost / total);
                }
            }
        }
    }
}

fn build_distributions(sheet: &Spreadsheet) -> Vec<DistributionRow> {
    let Some(tab) = sheet.tab(tab::DISTRIBUTIONS) else {
        return Vec::new();
    };
    let reader = Reader::new(tab, tab::DISTRIBUTIONS);
    tab.data_rows()
        .filter_map(|row| {
            let holding = reader.text(row, "holding");
            let date = date_of(reader.cell(row, "date")).ok().flatten()?;
            let amount = reader
                .cell(row, "amount")
                .number()
                .filter(|a| a.is_finite())?;
            (!holding.is_empty()).then(|| DistributionRow {
                holding,
                date,
                amount,
                kind: reader.text(row, "kind"),
                note: reader.text(row, "note"),
            })
        })
        .collect()
}

/// The sold lots in the Closed tab. A row with no holding, no readable sale
/// date or no proceeds is passed over.
fn build_closed(sheet: &Spreadsheet) -> Vec<crate::closed::ClosedLot> {
    let Some(tab) = sheet.tab(tab::CLOSED) else {
        return Vec::new();
    };
    let reader = Reader::new(tab, tab::CLOSED);
    tab.data_rows()
        .filter_map(|row| {
            let number = |key: &str| reader.cell(row, key).number().filter(|n| n.is_finite());
            let holding = reader.text(row, "holding");
            let sale_date = date_of(reader.cell(row, "sale_date")).ok().flatten()?;
            let proceeds = number("proceeds")?;
            let payments = crate::closed::parse_payments(&reader.text(row, "payments"));
            let currency = Some(reader.text(row, "currency").to_uppercase())
                .filter(|code| is_currency_code(code))
                .unwrap_or_else(|| "USD".to_string());
            (!holding.is_empty()).then(|| crate::closed::ClosedLot {
                name: reader.text(row, "name"),
                asset_type: reader.text(row, "type"),
                subtype: reader.text(row, "subtype"),
                theme: reader.text(row, "theme"),
                account: reader.text(row, "account"),
                owner: reader.text(row, "owner"),
                tax_treatment: reader.text(row, "tax_treatment"),
                quantity: number("quantity").unwrap_or(0.0),
                purchase_date: date_of(reader.cell(row, "purchase_date")).ok().flatten(),
                cost: number("cost_basis"),
                // The sum typed in the sheet wins: the user may have corrected it.
                income: number("income").unwrap_or_else(|| payments.iter().map(|p| p.amount).sum()),
                payments,
                sale_date,
                proceeds,
                currency,
                note: reader.text(row, "note"),
                holding,
                to_view: None,
                tax_kind: {
                    let said = reader.text(row, "tax_kind").trim().to_ascii_lowercase();
                    if matches!(said.as_str(), "short" | "long" | "exempt") {
                        said
                    } else {
                        String::new()
                    }
                },
                row: row.index as u32,
            })
        })
        .collect()
}

/// A cell that says yes: TRUE, a number other than zero, or a word for it.
/// A label as it is compared: no space at its ends, one space between its
/// words (a no-break space, a tab or a line break typed in the sheet is a
/// space), and nothing that cannot be seen.
pub fn tidy_label(label: &str) -> String {
    label
        .chars()
        .filter(|c| !matches!(c, '\u{200B}'..='\u{200D}' | '\u{2060}' | '\u{FEFF}'))
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Labels typed by hand in the sheet that read the same are the same: the
/// asset type, subtype and theme of holdings and of what was sold are tidied,
/// and those that differ only in their capitals take the spelling met first.
/// Without this "Business ownership" and "Business ownership " were two
/// groups, two filters and two choices in a target plan.
fn settle_labels(holdings: &mut [Holding], closed: &mut [crate::closed::ClosedLot]) {
    let mut spelled: [HashMap<String, String>; 3] = Default::default();
    let mut settle = |kind: usize, label: &mut String| {
        let tidy = tidy_label(label);
        *label = spelled[kind]
            .entry(tidy.to_lowercase())
            .or_insert(tidy)
            .clone();
    };
    for holding in holdings.iter_mut() {
        settle(0, &mut holding.asset_type);
        settle(1, &mut holding.subtype);
        settle(2, &mut holding.theme);
    }
    for lot in closed.iter_mut() {
        settle(0, &mut lot.asset_type);
        settle(1, &mut lot.subtype);
        settle(2, &mut lot.theme);
    }
}

fn truthy(value: &Computed) -> bool {
    match value {
        Computed::Bool(b) => *b,
        Computed::Number(n) => *n != 0.0,
        Computed::Text(t) => matches!(t.trim().to_lowercase().as_str(), "true" | "yes" | "y" | "x"),
        _ => false,
    }
}

/// The plans in the Targets tab: rows that share a plan name, in the order
/// they come. A row with no plan or no group is passed over.
fn build_plans(sheet: &Spreadsheet) -> Vec<crate::allocation::TargetPlan> {
    use crate::allocation::{parse_includes, TargetGroup, TargetPlan, DEFAULT_BAND};
    let Some(tab) = sheet.tab(tab::TARGETS) else {
        return Vec::new();
    };
    let reader = Reader::new(tab, tab::TARGETS);
    let mut plans: Vec<TargetPlan> = Vec::new();
    for row in tab.data_rows() {
        let (plan, group) = (reader.text(row, "plan"), reader.text(row, "group"));
        if plan.is_empty() || group.is_empty() {
            continue;
        }
        let percent = |key: &str| {
            reader
                .cell(row, key)
                .number()
                .filter(|n| n.is_finite() && *n >= 0.0)
        };
        let entry = TargetGroup {
            name: group,
            target_pct: percent("target_pct").unwrap_or(0.0),
            band_pct: percent("band_pct").unwrap_or(DEFAULT_BAND),
            includes: parse_includes(&reader.text(row, "includes")),
        };
        match plans
            .iter_mut()
            .find(|p| normalize_key(&p.name) == normalize_key(&plan))
        {
            Some(found) => found.groups.push(entry),
            None => plans.push(TargetPlan {
                name: plan,
                groups: vec![entry],
            }),
        }
    }
    plans
}

/// The tax inputs kept in the Settings tab. A row that is missing or
/// unreadable leaves its default.
fn tax_inputs(settings: &[(String, Cell)]) -> crate::tax::TaxInputs {
    use crate::tax::key;
    let cell = |name: &str| settings.iter().find(|(k, _)| k == name).map(|(_, v)| v);
    let number = |name: &str| cell(name).and_then(Cell::number).filter(|n| n.is_finite());
    let flag = |name: &str| {
        cell(name)
            .and_then(Cell::text)
            .is_some_and(|text| text.eq_ignore_ascii_case("true") || text == "1")
    };
    crate::tax::TaxInputs {
        filing_status: crate::tax::clean_status(
            &cell(key::FILING_STATUS)
                .and_then(Cell::text)
                .unwrap_or_default(),
        )
        .to_string(),
        earned: number(key::EARNED).unwrap_or(0.0),
        spouse_earned: number(key::SPOUSE_EARNED).unwrap_or(0.0),
        earned_foreign: flag(key::EARNED_FOREIGN),
        spouse_earned_foreign: flag(key::SPOUSE_EARNED_FOREIGN),
        short_term_gains: number(key::SHORT_TERM_GAINS).unwrap_or(0.0),
        long_term_gains: number(key::LONG_TERM_GAINS).unwrap_or(0.0),
        gains_year: number(key::GAINS_YEAR)
            .filter(|y| (1900.0..3000.0).contains(y))
            .map_or(0, |y| y as u32),
        deduction: number(key::DEDUCTION).filter(|d| *d > 0.0),
    }
}

/// The months in a cell such as `3, 6, 9, 12`, in order, each once.
/// Anything that is not a month from 1 to 12 is passed over.
pub fn parse_months(text: &str) -> Vec<u32> {
    let mut months: Vec<u32> = text
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|part| part.parse().ok())
        .filter(|month| (1..=12).contains(month))
        .collect();
    months.sort_unstable();
    months.dedup();
    months
}

fn build_pieces(reader: &Reader, row: &Row, notices: &mut Vec<Notice>) -> Option<Pieces> {
    let weight = reader.number(row, "unit_weight", notices)?;
    let karat = reader.number(row, "karat", notices)?;
    let unit = reader.text(row, "weight_unit").trim().to_string();
    Some(Pieces {
        count: reader.number(row, "pieces", notices).unwrap_or(1.0),
        weight,
        unit: if unit.is_empty() { "g".into() } else { unit },
        karat,
    })
}

fn build_lot(
    reader: &Reader,
    row: &Row,
    id: &str,
    accounts: &[Account],
    notices: &mut Vec<Notice>,
) -> Lot {
    let purchase_date = match date_of(reader.cell(row, "purchase_date")) {
        Ok(date) => date,
        Err(found) => {
            notices.push(Notice::BadDate {
                row: row.index + 1,
                found,
            });
            None
        }
    };
    // A lot in an account takes the account's owner and tax treatment. A lot
    // naming an account that does not exist keeps the name as a label.
    let named = reader.text(row, "account");
    let own = reader.text(row, "owner");
    let found = accounts
        .iter()
        .find(|a| normalize_key(&a.name) == normalize_key(&named));
    let (account, owner, tax_treatment) = match found {
        Some(account) => {
            let owner = if account.owner.is_empty() {
                own
            } else {
                account.owner.clone()
            };
            (account.name.clone(), owner, account.tax_treatment.clone())
        }
        None => {
            if !named.is_empty() {
                notices.push(Notice::UnknownAccount {
                    row: row.index + 1,
                    account: named.clone(),
                });
            }
            (named, own, String::new())
        }
    };
    Lot {
        id: id.to_string(),
        row: row.index + 1,
        quantity: reader.number(row, "quantity", notices),
        purchase_date,
        cost_basis: reader.number(row, "cost_basis", notices),
        account,
        owner,
        tax_treatment,
        pieces: build_pieces(reader, row, notices),
        note: reader.text(row, "note").trim().to_string(),
        planned: truthy(&reader.cell(row, "planned").computed),
        fee: truthy(&reader.cell(row, "fee").computed),
    }
}

fn build_accounts(
    sheet: &Spreadsheet,
    ids: &BTreeMap<usize, String>,
    notices: &mut Vec<Notice>,
) -> Vec<Account> {
    let Some(tab) = sheet.tab(tab::ACCOUNTS) else {
        return Vec::new();
    };
    let reader = Reader::new(tab, tab::ACCOUNTS);
    let mut accounts = Vec::new();
    let mut rows_by_name: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for row in tab.data_rows() {
        let Some(id) = ids.get(&row.index) else {
            continue;
        };
        let name = reader.text(row, "name");
        if name.is_empty() {
            notices.push(Notice::UnnamedAccount { row: row.index + 1 });
            continue;
        }
        rows_by_name
            .entry(normalize_key(&name))
            .or_default()
            .push(row.index + 1);
        let tax = reader.text(row, "tax_treatment");
        accounts.push(Account {
            id: id.clone(),
            row: row.index + 1,
            name,
            owner: reader.text(row, "owner"),
            tax_treatment: if tax.is_empty() {
                DEFAULT_TAX_TREATMENT.to_string()
            } else {
                tax
            },
        });
    }
    for (_, rows) in rows_by_name.into_iter().filter(|(_, rows)| rows.len() > 1) {
        let name = accounts
            .iter()
            .find(|a| a.row == rows[0])
            .map(|a| a.name.clone())
            .unwrap_or_default();
        notices.push(Notice::DuplicateAccount { name, rows });
    }
    accounts
}

/// Builds the book from a spreadsheet whose layout is sound.
///
/// `holding_ids`, `lot_ids` and `account_ids` map zero-based row indexes to
/// ids, as decided by [`crate::repair::plan_identity`].
pub fn build(
    sheet: &Spreadsheet,
    holding_ids: &BTreeMap<usize, String>,
    lot_ids: &BTreeMap<usize, String>,
    account_ids: &BTreeMap<usize, String>,
) -> Built {
    let mut notices = Vec::new();
    let mut plan = Plan::default();
    let accounts = build_accounts(sheet, account_ids, &mut notices);

    let settings = sheet
        .tab(tab::SETTINGS)
        .map(|t| key_value_rows(t, "key", "value"))
        .unwrap_or_default();
    let sheet_now = settings
        .iter()
        .find(|(key, _)| key == setting::NOW)
        .and_then(|(_, value)| value.number());
    let history_estimated = settings
        .iter()
        .any(|(key, value)| key == setting::HISTORY_ESTIMATED && !value.is_empty());
    let view_currency = settings
        .iter()
        .find(|(key, _)| key == setting::VIEW_CURRENCY)
        .and_then(|(_, value)| value.text())
        .map(|code| code.to_uppercase())
        .filter(|code| is_currency_code(code))
        .unwrap_or_else(|| "USD".to_string());

    let rates = sheet
        .tab(tab::RATES)
        .map(|t| key_value_rows(t, "currency", "to_usd"))
        .unwrap_or_default()
        .into_iter()
        .map(|(currency, value)| Rate {
            currency: currency.to_uppercase(),
            to_usd: value.number(),
        })
        .collect();

    let mut holdings: Vec<Holding> = Vec::new();
    if let Some(tab) = sheet.tab(tab::HOLDINGS) {
        let reader = Reader::new(tab, tab::HOLDINGS);
        for row in tab.data_rows() {
            if let Some(id) = holding_ids.get(&row.index) {
                holdings.push(build_holding(&reader, row, id, &mut notices));
            }
        }
    }

    // Lots find their holding by key; the first holding with a key wins.
    let mut by_key: HashMap<String, usize> = HashMap::new();
    let mut rows_by_key: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (index, holding) in holdings
        .iter()
        .enumerate()
        .filter(|(_, h)| !h.key.is_empty())
    {
        by_key.entry(normalize_key(&holding.key)).or_insert(index);
        rows_by_key
            .entry(normalize_key(&holding.key))
            .or_default()
            .push(holding.row);
    }
    for (_, rows) in rows_by_key.into_iter().filter(|(_, rows)| rows.len() > 1) {
        let key = holdings
            .iter()
            .find(|h| h.row == rows[0])
            .map(|h| h.key.clone())
            .unwrap_or_default();
        notices.push(Notice::DuplicateKey { key, rows });
    }
    let by_id: HashMap<String, usize> = holdings
        .iter()
        .enumerate()
        .map(|(i, h)| (h.id.clone(), i))
        .collect();

    let mut orphan_lots = Vec::new();
    if let Some(tab) = sheet.tab(tab::LOTS) {
        let reader = Reader::new(tab, tab::LOTS);
        for row in tab.data_rows() {
            let Some(id) = lot_ids.get(&row.index) else {
                continue;
            };
            let lot = build_lot(&reader, row, id, &accounts, &mut notices);
            let named = reader.text(row, "holding");
            let link = row.meta(meta::LOT_HOLDING);
            let remembered = link
                .and_then(|m| by_id.get(&m.value).copied())
                .filter(|i| !holdings[*i].key.is_empty());

            let target = match (by_key.get(&normalize_key(&named)).copied(), remembered) {
                // The name resolves. Remember which holding it was.
                (Some(index), _) => {
                    let holding_id = holdings[index].id.as_str();
                    match link {
                        Some(m) if m.value == holding_id => {}
                        Some(m) => plan
                            .requests
                            .push(layout::update_metadata_request(m.id, holding_id)),
                        None => plan.requests.push(layout::row_metadata_request(
                            tab.sheet_id,
                            row.index,
                            meta::LOT_HOLDING,
                            holding_id,
                        )),
                    }
                    Some(index)
                }
                // The name does not resolve, but the holding it used to mean
                // still exists: it was renamed in the sheet. Follow it.
                (None, Some(index)) => {
                    if let Some(column) = reader.column("holding") {
                        let key = holdings[index].key.clone();
                        plan.requests.push(layout::set_text_request(
                            tab.sheet_id,
                            row.index,
                            column,
                            &key,
                            false,
                        ));
                        plan.repairs.push(Repair::LotRelinked {
                            row: row.index + 1,
                            holding: key,
                        });
                    }
                    Some(index)
                }
                (None, None) => None,
            };
            match target {
                Some(index) => holdings[index].lots.push(lot),
                None => {
                    notices.push(Notice::OrphanLot {
                        row: row.index + 1,
                        holding: named.clone(),
                    });
                    orphan_lots.push(OrphanLot {
                        holding: named,
                        lot,
                    });
                }
            }
        }
    }

    // Bonds are valued as of the sheet's own "today" when it is known.
    let today = sheet_now.map_or_else(dates::today_utc, |now| now.floor() as i64);
    settle_bonds(&mut holdings, today, &mut notices);
    settle_scheduled(&mut holdings, today);

    let mut closed = build_closed(sheet);
    settle_labels(&mut holdings, &mut closed);
    Built {
        book: Book {
            sheet_now,
            view_currency,
            history_estimated,
            tax: tax_inputs(&settings),
            import_setups: settings
                .iter()
                .find(|(key, _)| key == crate::import::SETTING)
                .and_then(|(_, value)| value.text())
                .map(|text| crate::import::setups_from(&text))
                .unwrap_or_default(),
            plans: build_plans(sheet),
            distributions: build_distributions(sheet),
            closed,
            holdings,
            accounts,
            orphan_lots,
            rates,
        },
        notices,
        plan,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_that_read_the_same_are_one() {
        assert_eq!(
            tidy_label(" Business\u{a0}ownership \n"),
            "Business ownership"
        );
        assert_eq!(
            tidy_label("Business  ownership\u{200b}"),
            "Business ownership"
        );
        let mut spelled = ["Business ownership", "business Ownership ", "Funds"].map(|subtype| {
            crate::closed::ClosedLot {
                subtype: subtype.to_string(),
                ..Default::default()
            }
        });
        settle_labels(&mut [], &mut spelled);
        let read: Vec<&str> = spelled.iter().map(|lot| lot.subtype.as_str()).collect();
        assert_eq!(read, ["Business ownership", "Business ownership", "Funds"]);
    }

    #[test]
    fn a_formula_not_yet_allowed_to_fetch_says_what_to_do() {
        // What Google Sheets puts in a cell whose IMPORTDATA has not been agreed to.
        let said = plain_price_error(
            "Please use a desktop web browser to allow access to fetch data from external urls.",
            "PLAN",
            Some(PriceSource::Formula),
        );
        assert!(said.contains("Allow access"), "{said}");
        assert!(said.starts_with("Google Sheets has not been allowed"));
        // Anything else is kept as Google said it.
        assert_eq!(
            plain_price_error("Some other error", "PLAN", Some(PriceSource::Formula)),
            "Some other error"
        );
    }
    use crate::raw::{self, Meta};
    use crate::repair::{plan_identity, HOLDING_IDS, LOT_IDS};

    /// The recorded sheet with ids assigned the way the engine would.
    fn built_from(mut edit: impl FnMut(&mut Spreadsheet)) -> Built {
        let mut sheet = raw::parse(&raw::testing::seeded_by_hand());
        edit(&mut sheet);
        let mut counter = 0;
        let mut next = |prefix: &str| {
            counter += 1;
            format!("{prefix}t{counter:02}")
        };
        let holding_ids =
            plan_identity(sheet.tab(tab::HOLDINGS).unwrap(), &HOLDING_IDS, &mut || {
                next("h_")
            })
            .ids;
        let lot_ids =
            plan_identity(sheet.tab(tab::LOTS).unwrap(), &LOT_IDS, &mut || next("l_")).ids;
        build(&sheet, &holding_ids, &lot_ids, &Default::default())
    }

    fn holding<'a>(built: &'a Built, key: &str) -> &'a Holding {
        built
            .book
            .holdings
            .iter()
            .find(|h| h.key == key)
            .unwrap_or_else(|| panic!("no holding {key}"))
    }

    #[test]
    fn serial_date_times() {
        assert_eq!(
            datetime_from_serial(46353.54514).as_deref(),
            Some("2026-11-27 13:05")
        );
        assert_eq!(
            datetime_from_serial(46353.0).as_deref(),
            Some("2026-11-27 00:00")
        );
    }

    #[test]
    fn serial_dates() {
        assert_eq!(date_from_serial(45047.0).as_deref(), Some("2023-05-01"));
        assert_eq!(date_from_serial(45332.0).as_deref(), Some("2024-02-10"));
        assert_eq!(date_from_serial(43617.9).as_deref(), Some("2019-06-01"));
        assert_eq!(date_from_serial(60.0).as_deref(), Some("1900-02-28"));
        assert_eq!(date_from_serial(0.0), None);
    }

    #[test]
    fn iso_dates() {
        assert!(is_iso_date("2024-02-10"));
        assert!(!is_iso_date("2024-13-01"));
        assert!(!is_iso_date("10/02/2024"));
        assert!(!is_iso_date("2024-2-10"));
    }

    #[test]
    fn builds_the_recorded_sheet() {
        let built = built_from(|_| {});
        let book = &built.book;
        assert_eq!(book.view_currency, "EUR");
        assert_eq!(book.holdings.len(), 7);
        assert_eq!(
            book.rates
                .iter()
                .map(|r| r.currency.as_str())
                .collect::<Vec<_>>(),
            vec!["USD", "EUR"]
        );
        assert_eq!(book.rates[0].to_usd, Some(1.0));

        let aapl = holding(&built, "AAPL");
        assert_eq!(aapl.price_source, Some(PriceSource::Ticker));
        assert!(aapl.price.unwrap() > 0.0);
        assert_eq!(aapl.lots.len(), 2);
        assert_eq!(aapl.quantity(), 15.0);
        assert_eq!(aapl.cost_basis(), 2400.0);
        assert_eq!(aapl.lots[0].purchase_date.as_deref(), Some("2023-05-01"));
        assert_eq!(aapl.name, "AAPL");
        assert_eq!(
            (
                aapl.asset_type.as_str(),
                aapl.subtype.as_str(),
                aapl.theme.as_str()
            ),
            ("Stocks", "US stocks", "AI")
        );

        let house = holding(&built, "House NJ");
        assert_eq!(house.price_source, Some(PriceSource::Manual));
        assert_eq!(house.price, Some(650000.0));
        assert!(!house.debt);

        let mortgage = holding(&built, "Mortgage");
        assert!(mortgage.debt);

        let plan529 = holding(&built, "529 plan");
        assert_eq!(plan529.price_source, Some(PriceSource::Formula));
        assert_eq!(plan529.price, Some(2469.0));

        assert_eq!(holding(&built, "LON:VOD").currency, "GBP");
        assert_eq!(holding(&built, "LON:VOD").lots[0].purchase_date, None);
    }

    #[test]
    fn reports_the_lot_that_names_no_holding_and_its_bad_cost() {
        let built = built_from(|_| {});
        assert_eq!(built.book.orphan_lots.len(), 1);
        assert_eq!(built.book.orphan_lots[0].holding, "APPL");
        assert_eq!(
            built.notices,
            vec![
                Notice::NotANumber {
                    tab: "lots",
                    row: 10,
                    column: "cost_basis",
                    found: "abc".into()
                },
                Notice::OrphanLot {
                    row: 10,
                    holding: "APPL".into()
                },
            ]
        );
    }

    #[test]
    fn resolved_lots_are_tagged_with_their_holding() {
        let built = built_from(|_| {});
        // Eight lots resolve; each gets a link tag. The orphan gets none.
        assert_eq!(built.plan.requests.len(), 8);
        assert!(built.plan.repairs.is_empty());
        let first = &built.plan.requests[0]["createDeveloperMetadata"]["developerMetadata"];
        assert_eq!(first["metadataKey"], meta::LOT_HOLDING);
        assert_eq!(first["metadataValue"], holding(&built, "AAPL").id.as_str());
    }

    #[test]
    fn a_lot_follows_a_holding_renamed_in_the_sheet() {
        let built = built_from(|sheet| {
            // Rename "House NJ" to "Beach house" in Holdings only. The lot still
            // says "House NJ" but remembers the holding it was linked to.
            let holdings = sheet
                .tabs
                .iter_mut()
                .find(|t| t.key() == Some(tab::HOLDINGS))
                .unwrap();
            let row = holdings
                .rows
                .iter_mut()
                .find(|r| r.cell(1).text().as_deref() == Some("House NJ"))
                .unwrap();
            row.cells[1] = Cell {
                entered: Entered::Text("Beach house".into()),
                computed: Computed::Text("Beach house".into()),
            };
            // Ids are handed out in row order: House NJ is the fifth holding.
            let lots = sheet
                .tabs
                .iter_mut()
                .find(|t| t.key() == Some(tab::LOTS))
                .unwrap();
            let lot = lots
                .rows
                .iter_mut()
                .find(|r| r.cell(1).text().as_deref() == Some("House NJ"))
                .unwrap();
            lot.meta.push(Meta {
                id: 900,
                key: meta::LOT_HOLDING.into(),
                value: "h_t05".into(),
            });
        });
        let house = holding(&built, "Beach house");
        assert_eq!(house.id, "h_t05");
        assert_eq!(house.lots.len(), 1);
        assert_eq!(
            built.plan.repairs,
            vec![Repair::LotRelinked {
                row: 7,
                holding: "Beach house".into()
            }]
        );
        assert!(!built
            .notices
            .iter()
            .any(|n| matches!(n, Notice::OrphanLot { holding, .. } if holding == "House NJ")));
    }

    fn text(s: &str) -> Cell {
        Cell {
            entered: Entered::Text(s.into()),
            computed: Computed::Text(s.into()),
        }
    }

    /// The recorded sheet with two accounts added and some lots put in them.
    fn with_accounts() -> Built {
        let mut sheet = raw::parse(&raw::testing::seeded_by_hand());
        let accounts = sheet
            .tabs
            .iter_mut()
            .find(|t| t.key() == Some(tab::ACCOUNTS))
            .unwrap();
        for (index, (name, owner, tax)) in [
            ("Schwab ..123", "Trust", ""),
            ("Fidelity IRA", "Isaac", "Tax-deferred"),
            ("", "Nobody", ""),
        ]
        .iter()
        .enumerate()
        {
            accounts.rows.push(Row {
                index: index + 1,
                meta: vec![],
                cells: vec![raw::EMPTY_CELL.clone(), text(name), text(owner), text(tax)]
                    .into_iter()
                    .map(|c| {
                        if c.computed == Computed::Text(String::new()) {
                            raw::EMPTY_CELL.clone()
                        } else {
                            c
                        }
                    })
                    .collect(),
            });
        }
        let lots = sheet
            .tabs
            .iter_mut()
            .find(|t| t.key() == Some(tab::LOTS))
            .unwrap();
        // Columns: id, holding, quantity, purchase date, cost, account, owner.
        let mut place = |row: usize, account: &str, owner: &str| {
            let cells = &mut lots.rows[row].cells;
            cells.resize(7, raw::EMPTY_CELL.clone());
            if !account.is_empty() {
                cells[5] = text(account);
            }
            if !owner.is_empty() {
                cells[6] = text(owner);
            }
        };
        place(1, "schwab ..123", "");
        place(2, "Fidelity IRA", "Someone else");
        place(4, "Nope", "Isaac");
        place(6, "", "Isaac");

        let mut counter = 0;
        let mut next = |prefix: &str| {
            counter += 1;
            format!("{prefix}t{counter:02}")
        };
        let holding_ids =
            plan_identity(sheet.tab(tab::HOLDINGS).unwrap(), &HOLDING_IDS, &mut || {
                next("h_")
            })
            .ids;
        let lot_ids =
            plan_identity(sheet.tab(tab::LOTS).unwrap(), &LOT_IDS, &mut || next("l_")).ids;
        let account_ids = plan_identity(
            sheet.tab(tab::ACCOUNTS).unwrap(),
            &crate::repair::ACCOUNT_IDS,
            &mut || next("a_"),
        )
        .ids;
        build(&sheet, &holding_ids, &lot_ids, &account_ids)
    }

    #[test]
    fn accounts_give_their_lots_an_owner_and_a_tax_treatment() {
        let built = with_accounts();
        let accounts = &built.book.accounts;
        assert_eq!(accounts.len(), 2, "the unnamed row is not an account");
        assert_eq!(
            (
                accounts[0].name.as_str(),
                accounts[0].tax_treatment.as_str()
            ),
            ("Schwab ..123", "Taxable")
        );
        assert_eq!(accounts[1].tax_treatment, "Tax-deferred");

        let aapl = holding(&built, "AAPL");
        // Matched whatever the case, and spelled the way the Accounts tab has it.
        assert_eq!(
            (
                aapl.lots[0].account.as_str(),
                aapl.lots[0].owner.as_str(),
                aapl.lots[0].tax_treatment.as_str()
            ),
            ("Schwab ..123", "Trust", "Taxable")
        );
        // The account's owner wins over one typed on the lot.
        assert_eq!(
            (aapl.lots[1].account.as_str(), aapl.lots[1].owner.as_str()),
            ("Fidelity IRA", "Isaac")
        );
        // No account: the lot's own owner, and no tax treatment.
        let house = &holding(&built, "House NJ").lots[0];
        assert_eq!(
            (
                house.account.as_str(),
                house.owner.as_str(),
                house.tax_treatment.as_str()
            ),
            ("", "Isaac", "")
        );
        // An account that is not in the tab stays as a label and is noticed.
        let btc = &holding(&built, "BTCUSD").lots[0];
        assert_eq!(
            (btc.account.as_str(), btc.owner.as_str()),
            ("Nope", "Isaac")
        );
        assert!(built.notices.contains(&Notice::UnknownAccount {
            row: 5,
            account: "Nope".into()
        }));
        assert!(built.notices.contains(&Notice::UnnamedAccount { row: 4 }));
    }

    #[test]
    fn a_london_price_with_no_unit_is_not_taken_as_pounds() {
        let built = built_from(|sheet| {
            let holdings = sheet
                .tabs
                .iter_mut()
                .find(|t| t.key() == Some(tab::HOLDINGS))
                .unwrap();
            // Row 3 (LON:VOD): the price came, what it is quoted in did not.
            holdings.rows[2].cells.resize(11, EMPTY_CELL.clone());
            holdings.rows[2].cells[10] = Cell {
                entered: Entered::Formula("=IFERROR(GOOGLEFINANCE(B3,\"currency\"),\"\")".into()),
                computed: Computed::Text(String::new()),
            };
        });
        let vod = holding(&built, "LON:VOD");
        assert!(vod
            .price_error
            .as_deref()
            .is_some_and(|m| m.contains("pence")));
        // A New York price with no unit is in dollars, as before.
        assert!(holding(&built, "AAPL").price_error.is_none());
    }

    #[test]
    fn duplicate_keys_and_price_problems_are_noticed() {
        let built = built_from(|sheet| {
            let holdings = sheet
                .tabs
                .iter_mut()
                .find(|t| t.key() == Some(tab::HOLDINGS))
                .unwrap();
            // Row 3 (LON:VOD) becomes a second AAPL with a failing price; row 8 loses its price.
            holdings.rows[2].cells[1] = Cell {
                entered: Entered::Text("aapl ".into()),
                computed: Computed::Text("aapl ".into()),
            };
            holdings.rows[2].cells[8].computed = Computed::Error("no data".into());
            holdings.rows[7].cells[8] = EMPTY_CELL.clone();
        });
        assert!(built.notices.contains(&Notice::DuplicateKey {
            key: "AAPL".into(),
            rows: vec![2, 3]
        }));
        assert!(built.notices.contains(&Notice::PriceError {
            row: 3,
            key: "aapl".into(),
            message: "Google Finance has no price for aapl. Check the symbol, and put its exchange before it, as in LON:VOD.".into()
        }));
        assert!(built.notices.contains(&Notice::NoPrice {
            row: 8,
            key: "529 plan".into()
        }));
        // Lots named AAPL go to the first AAPL.
        assert_eq!(built.book.holdings[0].lots.len(), 2);
        assert!(built.book.holdings[1].lots.is_empty());
    }

    fn bond_lot(quantity: f64, date: Option<&str>, cost: Option<f64>) -> Lot {
        Lot {
            quantity: Some(quantity),
            purchase_date: date.map(str::to_string),
            cost_basis: cost,
            ..Lot::default()
        }
    }

    #[test]
    fn a_property_under_construction_counts_what_is_paid_and_waits_for_the_rest() {
        let today = dates::parse_iso("2026-12-01").unwrap();
        let instalment = |share: f64, date: &str, owner: &str| Lot {
            owner: owner.into(),
            ..bond_lot(share, Some(date), None)
        };
        let mut holdings = vec![Holding {
            key: "Tower flat".into(),
            // The whole flat is worth a little more than its price of 1,000,000.
            price: Some(1_050_000.0),
            price_source: Some(PriceSource::Manual),
            off_plan: Some(OffPlan {
                contract_price: 1_000_000.0,
                full_value: None,
            }),
            lots: vec![
                instalment(0.5, "2028-03-01", "Ann"),
                instalment(0.1, "2026-01-15", "Ann"),
                instalment(0.1, "2026-01-15", "Ben"),
                instalment(0.3, "2027-06-01", "Ann"),
            ],
            ..built_from(|_| {}).book.holdings[0].clone()
        }];
        settle_scheduled(&mut holdings, today);
        let flat = &holdings[0];
        // A fifth is paid: the two instalments that are due.
        assert_eq!(flat.lots.len(), 2);
        assert!((flat.quantity() - 0.2).abs() < 1e-12);
        assert_eq!(flat.lots[0].cost_basis, Some(100_000.0));
        // 1,050,000 less the 800,000 still to pay is 250,000, for 0.2 held.
        let value = flat.quantity() * flat.price.unwrap();
        assert!((value - 250_000.0).abs() < 1e-6);
        let plan = flat.off_plan.as_ref().unwrap();
        assert_eq!(plan.full_value, Some(1_050_000.0));
        let dates: Vec<&str> = flat
            .scheduled
            .iter()
            .filter_map(|l| l.purchase_date.as_deref())
            .collect();
        assert_eq!(dates, vec!["2027-06-01", "2028-03-01"], "soonest first");
        assert_eq!(flat.all_lots().count(), 4);

        // The day the next one falls due it counts, with nothing to edit.
        let mut later = vec![Holding {
            lots: flat.all_lots().cloned().collect(),
            scheduled: Vec::new(),
            price: plan.full_value,
            ..flat.clone()
        }];
        settle_scheduled(&mut later, dates::parse_iso("2027-06-01").unwrap());
        assert!((later[0].quantity() - 0.5).abs() < 1e-12);
        let value = later[0].quantity() * later[0].price.unwrap();
        assert!((value - 550_000.0).abs() < 1e-6);
    }

    #[test]
    fn a_fee_on_a_property_under_construction_pays_off_none_of_the_price() {
        let today = dates::parse_iso("2026-12-01").unwrap();
        let fee = |amount: f64, date: &str| Lot {
            fee: true,
            ..bond_lot(0.0, Some(date), Some(amount))
        };
        let mut holdings = vec![Holding {
            key: "Tower flat".into(),
            price: Some(1_050_000.0),
            price_source: Some(PriceSource::Manual),
            off_plan: Some(OffPlan {
                contract_price: 1_000_000.0,
                full_value: None,
            }),
            lots: vec![
                bond_lot(0.0, Some("2026-01-15"), Some(200_000.0)),
                // A registration fee, and a closing fee still to come. One
                // has a share typed beside it, which is not believed.
                Lot {
                    quantity: Some(0.04),
                    ..fee(40_000.0, "2026-01-15")
                },
                fee(15_000.0, "2028-03-01"),
            ],
            ..built_from(|_| {}).book.holdings[0].clone()
        }];
        settle_scheduled(&mut holdings, today);
        let flat = &holdings[0];
        // Still a fifth paid, and 800,000 to pay: worth 250,000.
        assert!((flat.quantity() - 0.2).abs() < 1e-12);
        let value = flat.quantity() * flat.price.unwrap();
        assert!((value - 250_000.0).abs() < 1e-6);
        // What went in is the instalment and the fee paid so far.
        let paid: f64 = flat.lots.iter().filter_map(|l| l.cost_basis).sum();
        assert_eq!(paid, 240_000.0);
        assert_eq!(flat.scheduled.len(), 1);
        assert!(flat.scheduled[0].fee);
    }

    #[test]
    fn a_private_fund_call_dated_ahead_waits_and_then_takes_its_share() {
        let call = |share: f64, date: &str, paid: f64| bond_lot(share, Some(date), Some(paid));
        let fund = Holding {
            key: "Buyout fund".into(),
            price: Some(260_000.0),
            price_source: Some(PriceSource::Manual),
            commitment: Some(500_000.0),
            // As the form writes them: each call's share of what was paid
            // when it was saved, the one still to come included.
            lots: vec![
                call(0.4, "2025-01-10", 100_000.0),
                call(0.4, "2026-02-01", 100_000.0),
                call(0.2, "2027-03-01", 50_000.0),
            ],
            ..built_from(|_| {}).book.holdings[0].clone()
        };
        let mut holdings = vec![fund.clone()];
        settle_scheduled(&mut holdings, dates::parse_iso("2026-12-01").unwrap());
        let now = &holdings[0];
        assert_eq!((now.lots.len(), now.scheduled.len()), (2, 1));
        // The fund is still one thing, shared by the two calls that are paid.
        assert!((now.quantity() - 1.0).abs() < 1e-12);
        assert_eq!(now.lots[0].quantity, Some(0.5));
        assert_eq!(now.price, Some(260_000.0), "a fund's value is its own");

        let mut holdings = vec![fund];
        settle_scheduled(&mut holdings, dates::parse_iso("2027-03-01").unwrap());
        assert_eq!(holdings[0].scheduled.len(), 0);
        assert!((holdings[0].quantity() - 1.0).abs() < 1e-12);
        assert_eq!(holdings[0].lots[2].quantity, Some(0.2));
    }

    #[test]
    fn a_bond_moves_from_cost_to_face_in_a_straight_line() {
        let day = |text| dates::parse_iso(text).unwrap();
        let maturity = day("2027-01-01");
        // Bought at 96 per 100, 100 days before maturity.
        let lots = [bond_lot(10_000.0, Some("2026-09-23"), Some(9_600.0))];
        let at = |today| accreted_price(&lots, maturity, day(today));
        assert!((at("2026-09-23") - 0.96).abs() < 1e-9);
        assert!((at("2026-11-12") - 0.98).abs() < 1e-9);
        assert_eq!(at("2027-01-01"), 1.0);
        assert_eq!(at("2028-06-01"), 1.0);
        // Before the purchase it is not worth less than it cost.
        assert!((at("2026-01-01") - 0.96).abs() < 1e-9);

        // A premium bond comes down to face the same way.
        let premium = [bond_lot(1_000.0, Some("2026-09-23"), Some(1_040.0))];
        assert!((accreted_price(&premium, maturity, day("2026-11-12")) - 1.02).abs() < 1e-9);

        // No cost counts at face; a cost without a date stays at cost. The
        // price is the average over the face amount of all lots.
        let mixed = [
            bond_lot(1_000.0, None, None),
            bond_lot(1_000.0, None, Some(900.0)),
        ];
        assert!((accreted_price(&mixed, maturity, day("2026-11-12")) - 0.95).abs() < 1e-9);
        assert_eq!(accreted_price(&[], maturity, day("2026-11-12")), 1.0);
    }

    #[test]
    fn bonds_without_a_typed_price_are_estimated_and_matured_ones_are_noted() {
        let today = dates::parse_iso("2026-11-12").unwrap();
        let bond = |key: &str, maturity: &str, price: Option<f64>| Holding {
            key: key.into(),
            price,
            price_source: price.map(|_| PriceSource::Manual),
            bond: Some(Bond {
                maturity_date: Some(maturity.into()),
                ..Bond::default()
            }),
            lots: vec![bond_lot(10_000.0, Some("2026-09-23"), Some(9_600.0))],
            ..built_from(|_| {}).book.holdings[0].clone()
        };
        let mut holdings = vec![
            bond("Bill", "2027-01-01", None),
            bond("Typed", "2027-01-01", Some(0.9925)),
            bond("Old", "2026-10-01", None),
        ];
        let mut notices = Vec::new();
        settle_bonds(&mut holdings, today, &mut notices);
        assert_eq!(holdings[0].price_source, Some(PriceSource::Estimated));
        assert!((holdings[0].price.unwrap() - 0.98).abs() < 1e-9);
        // A typed price is left alone.
        assert_eq!(holdings[1].price_source, Some(PriceSource::Manual));
        assert_eq!(holdings[1].price, Some(0.9925));
        assert_eq!(holdings[2].price, Some(1.0));
        assert_eq!(
            notices,
            vec![Notice::Matured {
                key: "Old".into(),
                date: "2026-10-01".into()
            }]
        );
    }
}
