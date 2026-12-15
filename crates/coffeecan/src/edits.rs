//! Planning the writes behind every edit the app offers: adding, changing
//! and deleting holdings and lots, and changing the view currency.
//!
//! Each function looks at the sheet as it was just read and returns the
//! requests for one atomic `batchUpdate`. Cells are written with their exact
//! type, so nothing the user types is ever interpreted as a formula unless
//! it was given as one.
//!
//! Rows are addressed by the position found in the read made immediately
//! before. If the user sorts or moves rows in the browser in the fraction of
//! a second between that read and the write, the write lands on the wrong
//! row. The Sheets API has no typed, metadata-addressed cell write, and the
//! window is small enough for a single-user sheet to accept.

use crate::dates;
use crate::error::{Error, Result};
use crate::formulas;
use crate::layout::{self, meta, setting, tab, Cell};
use crate::model::{self, Book, Holding, Lot};
use crate::raw::{Spreadsheet, Tab};
use crate::valuation::Pieces;
use serde_json::Value;

/// Where a holding's price comes from.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum PriceInput {
    /// The holding's key is a Google Finance symbol; the app writes the formula.
    Ticker,
    /// A value the user maintains by hand, per unit.
    Manual(f64),
    /// The user's own formula, starting with `=`.
    Formula(String),
    /// Bonds only: leave the price empty and let the app work the value out
    /// from what each lot cost and the face value paid at maturity.
    Estimated,
}

/// The terms of a bond, bill, note or CD. A holding with terms is a bond:
/// its lots' quantities are face amounts and a typed price is per 100 of face.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct BondTerms {
    /// `YYYY-MM-DD`.
    pub maturity_date: String,
    /// Annual coupon as a percent of face. `None` for bills.
    pub coupon_pct: Option<f64>,
    /// Coupon payments per year.
    pub coupon_frequency: Option<f64>,
    /// CUSIP or ISIN. May be empty.
    pub identifier: String,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct NewHolding {
    /// Symbol for ticker holdings, a name for anything else. Must be unique.
    pub key: String,
    /// Display name. `None` lets ticker holdings take Google's name.
    pub name: Option<String>,
    pub asset_type: String,
    pub subtype: String,
    pub theme: String,
    /// What the user keeps with the holding. May be empty.
    #[cfg_attr(feature = "ffi", uniffi(default = ""))]
    pub notes: String,
    pub debt: bool,
    /// ISO code. `None` lets a ticker holding take the currency it is quoted in.
    pub currency: Option<String>,
    pub price: PriceInput,
    pub yield_pct: Option<f64>,
    pub income_monthly: Option<f64>,
    /// What one unit pays over a year, in the holding's currency.
    pub dividend: Option<f64>,
    /// The months income is paid in, 1 to 12. Empty means every month.
    pub pay_months: Vec<u32>,
    /// How its income is taxed: `qualified`, `ordinary` or `exempt`. `None`
    /// lets the app decide.
    pub tax_kind: Option<String>,
    /// Left out of target allocations.
    pub not_investable: bool,
    /// For a private fund: what was committed in all.
    pub commitment: Option<f64>,
    /// For a property still being built: the agreed price of the whole of it.
    pub contract_price: Option<f64>,
    /// What a fund that spans several kinds of asset is made of.
    pub counts_as: Vec<crate::allocation::CountsAs>,
    /// Set to make the holding a bond.
    pub bond: Option<BondTerms>,
    /// For a debt: the key of the holding it is secured by.
    pub secured_by: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct NewLot {
    pub quantity: f64,
    /// `YYYY-MM-DD`.
    pub purchase_date: Option<String>,
    /// Total for the lot, in the holding's currency.
    pub cost_basis: Option<f64>,
    /// The account the lot is held in, by name. `None` for a lot held
    /// outside any account.
    pub account: Option<String>,
    /// Who owns the lot, when it is held outside any account. A lot in an
    /// account takes the account's owner.
    pub owner: Option<String>,
    /// Physical gold by weight. When set, the quantity written is the pure
    /// gold in troy ounces, whatever `quantity` says.
    pub pieces: Option<Pieces>,
    /// What the lot is, in the user's words.
    pub note: Option<String>,
    /// A payment entered ahead of its date, to be confirmed when it comes.
    #[cfg_attr(feature = "ffi", uniffi(default = false))]
    pub planned: bool,
    /// A cost on top of the price of a property under construction.
    #[cfg_attr(feature = "ffi", uniffi(default = false))]
    pub fee: bool,
}

/// Changes to a holding. `None` leaves a field alone. For the two optional
/// numbers, `Some(None)` clears the cell.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HoldingPatch {
    pub key: Option<String>,
    /// An empty name clears the cell; a ticker holding then gets Google's name back.
    pub name: Option<String>,
    pub asset_type: Option<String>,
    pub subtype: Option<String>,
    pub theme: Option<String>,
    /// What the user keeps with the holding; an empty string clears it.
    pub notes: Option<String>,
    pub debt: Option<bool>,
    pub currency: Option<String>,
    pub price: Option<PriceInput>,
    pub yield_pct: Option<Option<f64>>,
    pub income_monthly: Option<Option<f64>>,
    pub dividend: Option<Option<f64>>,
    /// The months income is paid in; an empty list clears them.
    pub pay_months: Option<Vec<u32>>,
    /// How its income is taxed; an empty string lets the app decide again.
    pub tax_kind: Option<String>,
    pub not_investable: Option<bool>,
    pub commitment: Option<Option<f64>>,
    pub contract_price: Option<Option<f64>>,
    /// What the holding is made of; an empty list clears it.
    pub counts_as: Option<Vec<crate::allocation::CountsAs>>,
    /// `Some(Some(terms))` makes the holding a bond or replaces its terms;
    /// `Some(None)` makes it a plain holding again.
    pub bond: Option<Option<BondTerms>>,
    /// The key of the holding a debt is secured by; an empty string clears it.
    pub secured_by: Option<String>,
}

/// Changes to a lot. `None` leaves a field alone; `Some(None)` clears it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LotPatch {
    pub quantity: Option<f64>,
    pub purchase_date: Option<Option<String>>,
    pub cost_basis: Option<Option<f64>>,
    /// The account's name; an empty string moves the lot out of any account.
    pub account: Option<String>,
    /// An empty string clears it.
    pub owner: Option<String>,
    /// `Some(Some(pieces))` sets the weight and, from it, the quantity;
    /// `Some(None)` clears the weight and leaves the quantity alone.
    pub pieces: Option<Option<Pieces>>,
    /// An empty string clears it.
    pub note: Option<String>,
    /// Whether it is still a payment to be confirmed.
    pub planned: Option<bool>,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct NewAccount {
    /// What the user calls it, such as "Schwab brokerage ..123". Must be unique.
    pub name: String,
    /// The person or entity that owns everything in it. May be empty.
    pub owner: String,
    /// Free text. Empty means `Taxable`.
    pub tax_treatment: String,
}

/// Changes to an account. `None` leaves a field alone.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AccountPatch {
    pub name: Option<String>,
    pub owner: Option<String>,
    pub tax_treatment: Option<String>,
}

fn invalid<T>(message: impl Into<String>) -> Result<T> {
    Err(Error::InvalidInput(message.into()))
}

fn the_tab<'a>(sheet: &'a Spreadsheet, key: &str) -> Result<&'a Tab> {
    sheet
        .tab(key)
        .ok_or_else(|| Error::Unexpected(format!("the {key} tab is missing")))
}

fn clean_key(key: &str, book: &Book, except_id: Option<&str>) -> Result<String> {
    let key = key.trim();
    if key.is_empty() {
        return invalid("a holding needs a symbol or a name");
    }
    let taken = book.holdings.iter().any(|h| {
        Some(h.id.as_str()) != except_id
            && model::normalize_key(&h.key) == model::normalize_key(key)
    });
    if taken {
        return invalid(format!("there is already a holding called {key}"));
    }
    Ok(key.to_string())
}

fn clean_currency(code: &str) -> Result<String> {
    let code = code.trim().to_uppercase();
    if !model::is_currency_code(&code) {
        return invalid(format!("'{code}' is not a three-letter currency code"));
    }
    Ok(code)
}

fn check_number(name: &str, value: f64) -> Result<f64> {
    if value.is_finite() {
        Ok(value)
    } else {
        invalid(format!("{name} must be a number"))
    }
}

/// What a lot cost is what was paid for it: nothing at the least. Money
/// taken out later against it (a refinancing) is a debt, not a lower cost,
/// and a cost below nothing gives no return to work out.
fn check_cost(cost: f64) -> Result<f64> {
    if check_number("cost basis", cost)? < 0.0 {
        return invalid(
            "the cost cannot be below zero: enter what was paid, and money borrowed against it as a debt",
        );
    }
    Ok(cost)
}

/// The account as the sheet spells it, for a name the user gave. An empty
/// name means no account.
fn known_account(book: &Book, name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        return Ok(String::new());
    }
    book.accounts
        .iter()
        .find(|a| model::normalize_key(&a.name) == model::normalize_key(name))
        .map(|a| a.name.clone())
        .ok_or_else(|| Error::InvalidInput(format!("there is no account called {name}")))
}

/// The pure gold in troy ounces, for pieces that make sense.
fn fine_ounces(pieces: &Pieces) -> Result<f64> {
    let positive = |n: f64| n.is_finite() && n > 0.0;
    if !positive(pieces.count) || !positive(pieces.weight) {
        return invalid("the count and the weight must be positive numbers");
    }
    if !positive(pieces.karat) || pieces.karat > 24.0 {
        return invalid("the karat is a number up to 24");
    }
    pieces.fine_troy_ounces().ok_or_else(|| {
        Error::InvalidInput(format!(
            "'{}' is not a weight unit; use g, oz, tola or kg",
            pieces.unit
        ))
    })
}

fn check_lot(lot: &NewLot) -> Result<()> {
    check_number("quantity", lot.quantity)?;
    if let Some(pieces) = &lot.pieces {
        fine_ounces(pieces)?;
    }
    if let Some(cost) = lot.cost_basis {
        check_cost(cost)?;
    }
    check_date(lot.purchase_date.as_deref())
}

fn check_date(date: Option<&str>) -> Result<()> {
    match date {
        Some(date) if !model::is_iso_date(date) => {
            invalid(format!("'{date}' is not a date in YYYY-MM-DD form"))
        }
        _ => Ok(()),
    }
}

/// The key of the holding a debt is secured by, as the sheet spells it.
/// `own` is the id of the debt itself, which cannot secure itself.
fn security_key(book: &Book, key: &str, own: Option<&str>) -> Result<String> {
    let wanted = model::normalize_key(key);
    book.holdings
        .iter()
        .find(|h| model::normalize_key(&h.key) == wanted && Some(h.id.as_str()) != own)
        .map(|h| h.key.clone())
        .ok_or_else(|| Error::InvalidInput(format!("there is no holding called {}", key.trim())))
}

fn check_bond(terms: &BondTerms) -> Result<()> {
    if !model::is_iso_date(&terms.maturity_date) {
        return invalid(format!(
            "'{}' is not a maturity date in YYYY-MM-DD form",
            terms.maturity_date
        ));
    }
    if let Some(coupon) = terms.coupon_pct {
        if !coupon.is_finite() || !(0.0..=100.0).contains(&coupon) {
            return invalid("the coupon is a percent between 0 and 100");
        }
    }
    if let Some(frequency) = terms.coupon_frequency {
        if !frequency.is_finite() || frequency <= 0.0 || frequency > 366.0 {
            return invalid("coupons per year must be a positive number");
        }
    }
    Ok(())
}

/// What a holding is made of, as the sheet holds it. The parts must be
/// named, above zero, and add up to no more than the whole.
fn counts_cell(parts: &[crate::allocation::CountsAs]) -> Result<String> {
    let mut total = 0.0;
    for part in parts {
        if part.label.trim().is_empty() {
            return invalid("each part a holding counts as needs a name");
        }
        if !part.pct.is_finite() || part.pct <= 0.0 {
            return invalid(format!(
                "the share that counts as {} must be above zero",
                part.label.trim()
            ));
        }
        total += part.pct;
    }
    if total > 100.0 + 1e-6 {
        return invalid("the parts a holding counts as add up to more than 100%");
    }
    Ok(crate::allocation::counts_cell(parts))
}

/// The most a holding's notes can run to, in characters. A cell holds more;
/// this keeps a page of notes a page.
pub const NOTES_LIMIT: usize = 5_000;

/// A holding's notes as the sheet holds them: the user's words with the
/// ends trimmed and line ends made one kind.
pub(crate) fn clean_notes(notes: &str) -> Result<String> {
    let notes = notes.replace("\r\n", "\n").replace('\r', "\n");
    let notes = notes.trim();
    if notes.chars().count() > NOTES_LIMIT {
        return invalid("notes can be up to 5,000 characters");
    }
    Ok(notes.to_string())
}

/// How income is taxed, as the sheet holds it: one of the known kinds.
fn clean_tax_kind(kind: &str) -> Result<String> {
    let kind = kind.trim().to_ascii_lowercase();
    if crate::tax::TAX_KINDS.contains(&kind.as_str()) {
        Ok(kind)
    } else {
        invalid("income is taxed as qualified, ordinary or exempt")
    }
}

/// The months as the sheet holds them: `3, 6, 9, 12`.
fn months_cell(months: &[u32]) -> Result<String> {
    if months.iter().any(|month| !(1..=12).contains(month)) {
        return invalid("a month must be from 1 to 12");
    }
    let mut months = months.to_vec();
    months.sort_unstable();
    months.dedup();
    Ok(months
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(", "))
}

fn optional_number(value: Option<f64>) -> Cell<'static> {
    value.map_or(Cell::Blank, Cell::Number)
}

/// Collects single-cell writes for one row, addressed by column key.
struct RowWriter<'a> {
    tab: &'a Tab,
    row: usize,
    requests: Vec<Value>,
}

impl<'a> RowWriter<'a> {
    fn new(tab: &'a Tab, row: usize) -> Self {
        Self {
            tab,
            row,
            requests: Vec::new(),
        }
    }

    /// Writes one cell. A column the sheet does not have is skipped: layout
    /// repair adds missing columns before any edit runs.
    fn set(&mut self, column_key: &str, cell: Cell) {
        if let Some(column) = self.tab.column(column_key) {
            self.requests.push(layout::set_cells_request(
                self.tab.sheet_id,
                self.row,
                column,
                &[cell],
            ));
        }
    }

    fn key_cell(&self) -> Option<String> {
        self.tab
            .column("key")
            .map(|column| formulas::a1(column, self.row))
    }

    /// Writes the bond columns, or clears them for a plain holding.
    fn set_pieces(&mut self, pieces: Option<&Pieces>) {
        match pieces {
            Some(pieces) => {
                self.set("pieces", Cell::Number(pieces.count));
                self.set("unit_weight", Cell::Number(pieces.weight));
                self.set("weight_unit", Cell::Text(pieces.unit.trim()));
                self.set("karat", Cell::Number(pieces.karat));
            }
            None => {
                for column in ["pieces", "unit_weight", "weight_unit", "karat"] {
                    self.set(column, Cell::Blank);
                }
            }
        }
    }

    fn set_bond(&mut self, terms: Option<&BondTerms>) -> Result<()> {
        match terms {
            Some(terms) => {
                check_bond(terms)?;
                self.set("kind", Cell::Text(model::KIND_BOND));
                self.set("maturity_date", Cell::Text(&terms.maturity_date));
                self.set("coupon_pct", optional_number(terms.coupon_pct));
                self.set("coupon_frequency", optional_number(terms.coupon_frequency));
                let identifier = terms.identifier.trim();
                self.set(
                    "identifier",
                    if identifier.is_empty() {
                        Cell::Blank
                    } else {
                        Cell::Text(identifier)
                    },
                );
            }
            None => {
                for column in [
                    "kind",
                    "maturity_date",
                    "coupon_pct",
                    "coupon_frequency",
                    "identifier",
                ] {
                    self.set(column, Cell::Blank);
                }
            }
        }
        Ok(())
    }

    /// Writes the price cell and, for a ticker, the quote formulas beside it.
    fn set_price(&mut self, price: &PriceInput) -> Result<()> {
        match price {
            PriceInput::Estimated => {
                for column in ["price", "change", "quote_currency", "as_of"] {
                    self.set(column, Cell::Blank);
                }
            }
            PriceInput::Manual(value) => {
                self.set("price", Cell::Number(check_number("price", *value)?))
            }
            PriceInput::Formula(formula) => {
                if !formula.trim_start().starts_with('=') {
                    return invalid("a price formula must start with '='");
                }
                self.set("price", Cell::Formula(formula.trim()));
            }
            PriceInput::Ticker => {
                let Some(key_cell) = self.key_cell() else {
                    return Err(Error::Unexpected(
                        "the Holdings tab has no key column".into(),
                    ));
                };
                self.set("price", Cell::Formula(&formulas::price(&key_cell)));
                self.set("change", Cell::Formula(&formulas::change(&key_cell)));
                self.set(
                    "quote_currency",
                    Cell::Formula(&formulas::quote_currency(&key_cell)),
                );
                self.set("as_of", Cell::Formula(&formulas::as_of(&key_cell)));
            }
        }
        Ok(())
    }
}

/// First row below everything in the tab, plus a request to grow the tab if
/// `count` new rows would not fit.
fn room_for(tab: &Tab, count: usize, requests: &mut Vec<Value>) -> usize {
    let first = tab
        .rows
        .iter()
        .map(|r| r.index + 1)
        .max()
        .unwrap_or(1)
        .max(1);
    if first + count > tab.row_count {
        requests.push(layout::append_rows_request(
            tab.sheet_id,
            first + count - tab.row_count,
        ));
    }
    first
}

fn lot_row(
    tab: &Tab,
    book: &Book,
    row: usize,
    id: &str,
    holding: &Holding,
    lot: &NewLot,
) -> Result<Vec<Value>> {
    let account = known_account(book, lot.account.as_deref().unwrap_or(""))?;
    let mut writer = RowWriter::new(tab, row);
    if !account.is_empty() {
        writer.set("account", Cell::Text(&account));
    }
    if let Some(owner) = lot
        .owner
        .as_deref()
        .map(str::trim)
        .filter(|o| !o.is_empty())
    {
        writer.set("owner", Cell::Text(owner));
    }
    writer.set("id", Cell::Text(id));
    writer.set("holding", Cell::Text(&holding.key));
    match &lot.pieces {
        Some(pieces) => {
            writer.set("quantity", Cell::Number(fine_ounces(pieces)?));
            writer.set_pieces(Some(pieces));
        }
        None => writer.set("quantity", Cell::Number(lot.quantity)),
    }
    if let Some(note) = lot.note.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        writer.set("note", Cell::Text(note));
    }
    if lot.planned {
        writer.set("planned", Cell::Bool(true));
    }
    if lot.fee {
        writer.set("fee", Cell::Bool(true));
    }
    writer.set(
        "purchase_date",
        lot.purchase_date.as_deref().map_or(Cell::Blank, Cell::Text),
    );
    writer.set("cost_basis", optional_number(lot.cost_basis));
    let mut requests = writer.requests;
    requests.push(layout::row_metadata_request(
        tab.sheet_id,
        row,
        meta::LOT_ROW,
        id,
    ));
    requests.push(layout::row_metadata_request(
        tab.sheet_id,
        row,
        meta::LOT_HOLDING,
        &holding.id,
    ));
    Ok(requests)
}

fn find_holding<'a>(book: &'a Book, id: &str) -> Result<&'a Holding> {
    book.holdings
        .iter()
        .find(|h| h.id == id)
        .ok_or_else(|| Error::InvalidInput(format!("no holding with id {id}")))
}

/// A lot and, when it is attached to one, its holding.
fn find_lot<'a>(book: &'a Book, id: &str) -> Result<&'a Lot> {
    book.holdings
        .iter()
        .flat_map(|h| h.all_lots())
        .chain(book.orphan_lots.iter().map(|o| &o.lot))
        .find(|l| l.id == id)
        .ok_or_else(|| Error::InvalidInput(format!("no lot with id {id}")))
}

/// Adds a holding with its first lots. `holding_id` and `lot_ids` are fresh
/// ids, one per lot.
pub fn add_holding(
    sheet: &Spreadsheet,
    book: &Book,
    new: &NewHolding,
    lots: &[NewLot],
    holding_id: &str,
    lot_ids: &[String],
) -> Result<Vec<Value>> {
    let key = clean_key(&new.key, book, None)?;
    let currency = new.currency.as_deref().map(clean_currency).transpose()?;
    lots.iter().try_for_each(check_lot)?;
    for (name, value) in [
        ("yield", new.yield_pct),
        ("monthly income", new.income_monthly),
        ("dividend", new.dividend),
        ("commitment", new.commitment),
        ("contract price", new.contract_price),
    ] {
        if let Some(value) = value {
            check_number(name, value)?;
        }
    }

    let holdings = the_tab(sheet, tab::HOLDINGS)?;
    let mut requests = Vec::new();
    let row = room_for(holdings, 1, &mut requests);
    let mut writer = RowWriter::new(holdings, row);
    writer.set("id", Cell::Text(holding_id));
    writer.set("key", Cell::Text(&key));
    let name_formula = writer.key_cell().map(|cell| formulas::name(&cell));
    match (
        new.name.as_deref().map(str::trim).filter(|n| !n.is_empty()),
        &new.price,
        &name_formula,
    ) {
        (Some(name), _, _) => writer.set("name", Cell::Text(name)),
        (None, PriceInput::Ticker, Some(formula)) => writer.set("name", Cell::Formula(formula)),
        _ => {}
    }
    writer.set("type", Cell::Text(new.asset_type.trim()));
    writer.set("subtype", Cell::Text(new.subtype.trim()));
    writer.set("theme", Cell::Text(new.theme.trim()));
    if new.debt {
        writer.set("debt", Cell::Bool(true));
    }
    if new.not_investable {
        writer.set("not_investable", Cell::Bool(true));
    }
    if !new.counts_as.is_empty() {
        writer.set("counts_as", Cell::Text(&counts_cell(&new.counts_as)?));
    }
    if let Some(code) = &currency {
        writer.set("currency", Cell::Text(code));
    }
    if new.price == PriceInput::Estimated && new.bond.is_none() {
        return invalid("only a bond can have its value estimated");
    }
    writer.set_price(&new.price)?;
    // A value typed by hand is as fresh as the day it is typed.
    if matches!(new.price, PriceInput::Manual(_)) {
        writer.set("reviewed", Cell::Text(&dates::iso(dates::today_utc())));
    }
    if let Some(terms) = &new.bond {
        writer.set_bond(Some(terms))?;
    }
    writer.set("yield_pct", optional_number(new.yield_pct));
    if let Some(security) = new.secured_by.as_deref().filter(|s| !s.trim().is_empty()) {
        let security = security_key(book, security, None)?;
        writer.set("secured_by", Cell::Text(&security));
    }
    writer.set("income_monthly", optional_number(new.income_monthly));
    writer.set("dividend", optional_number(new.dividend));
    writer.set("commitment", optional_number(new.commitment));
    writer.set("contract_price", optional_number(new.contract_price));
    if !new.pay_months.is_empty() {
        writer.set("pay_months", Cell::Text(&months_cell(&new.pay_months)?));
    }
    if let Some(kind) = &new.tax_kind {
        let kind = clean_tax_kind(kind)?;
        if !kind.is_empty() {
            writer.set("tax_kind", Cell::Text(&kind));
        }
    }
    let notes = clean_notes(&new.notes)?;
    if !notes.is_empty() {
        writer.set("notes", Cell::Text(&notes));
    }
    requests.extend(writer.requests);
    requests.push(layout::row_metadata_request(
        holdings.sheet_id,
        row,
        meta::HOLDING_ROW,
        holding_id,
    ));

    if !lots.is_empty() {
        let lots_tab = the_tab(sheet, tab::LOTS)?;
        let first = room_for(lots_tab, lots.len(), &mut requests);
        // Only the key and id matter for linking the new lots.
        let stub = Holding {
            id: holding_id.to_string(),
            key,
            ..blank_holding()
        };
        for (offset, (lot, id)) in lots.iter().zip(lot_ids).enumerate() {
            requests.extend(lot_row(lots_tab, book, first + offset, id, &stub, lot)?);
        }
    }
    Ok(requests)
}

fn blank_holding() -> Holding {
    Holding {
        notes: String::new(),
        secured_by: String::new(),
        id: String::new(),
        row: 0,
        key: String::new(),
        name: String::new(),
        asset_type: String::new(),
        subtype: String::new(),
        theme: String::new(),
        debt: false,
        currency: String::new(),
        price_source: None,
        price: None,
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
        lots: Vec::new(),
    }
}

/// Changes fields of a holding. Renaming it renames it on its lots too.
pub fn update_holding(
    sheet: &Spreadsheet,
    book: &Book,
    id: &str,
    patch: &HoldingPatch,
) -> Result<Vec<Value>> {
    let holding = find_holding(book, id)?;
    let holdings = the_tab(sheet, tab::HOLDINGS)?;
    let mut writer = RowWriter::new(holdings, holding.row - 1);
    let mut requests = Vec::new();

    if let Some(security) = &patch.secured_by {
        if security.trim().is_empty() {
            writer.set("secured_by", Cell::Blank);
        } else {
            let security = security_key(book, security, Some(id))?;
            writer.set("secured_by", Cell::Text(&security));
        }
    }
    if let Some(key) = &patch.key {
        let key = clean_key(key, book, Some(id))?;
        writer.set("key", Cell::Text(&key));
        // Debts secured by this holding follow its new name.
        if let Some(column) = holdings.column("secured_by") {
            let old = model::normalize_key(&holding.key);
            for other in &book.holdings {
                if other.id != holding.id
                    && !other.secured_by.is_empty()
                    && model::normalize_key(&other.secured_by) == old
                {
                    requests.push(layout::set_cells_request(
                        holdings.sheet_id,
                        other.row - 1,
                        column,
                        &[Cell::Text(&key)],
                    ));
                }
            }
        }
        // What it has paid follows its new name too.
        if let Some(paid) = sheet.tab(tab::DISTRIBUTIONS) {
            if let Some(column) = paid.column("holding") {
                let old = model::normalize_key(&holding.key);
                for row in paid.data_rows() {
                    let named = row.cell(column).text().unwrap_or_default();
                    if !named.is_empty() && model::normalize_key(&named) == old {
                        requests.push(layout::set_cells_request(
                            paid.sheet_id,
                            row.index,
                            column,
                            &[Cell::Text(&key)],
                        ));
                    }
                }
            }
        }
        let lots_tab = the_tab(sheet, tab::LOTS)?;
        if let Some(column) = lots_tab.column("holding") {
            for lot in holding.all_lots() {
                requests.push(layout::set_cells_request(
                    lots_tab.sheet_id,
                    lot.row - 1,
                    column,
                    &[Cell::Text(&key)],
                ));
            }
        }
    }
    if let Some(name) = &patch.name {
        writer.set(
            "name",
            if name.trim().is_empty() {
                Cell::Blank
            } else {
                Cell::Text(name.trim())
            },
        );
    }
    for (column, value) in [
        ("type", &patch.asset_type),
        ("subtype", &patch.subtype),
        ("theme", &patch.theme),
    ] {
        if let Some(value) = value {
            writer.set(column, Cell::Text(value.trim()));
        }
    }
    if let Some(debt) = patch.debt {
        writer.set("debt", if debt { Cell::Bool(true) } else { Cell::Blank });
    }
    if let Some(parts) = &patch.counts_as {
        if parts.is_empty() {
            writer.set("counts_as", Cell::Blank);
        } else {
            writer.set("counts_as", Cell::Text(&counts_cell(parts)?));
        }
    }
    if let Some(out) = patch.not_investable {
        writer.set(
            "not_investable",
            if out { Cell::Bool(true) } else { Cell::Blank },
        );
    }
    if let Some(code) = &patch.currency {
        writer.set("currency", Cell::Text(&clean_currency(code)?));
    }
    let will_be_bond = match &patch.bond {
        Some(terms) => terms.is_some(),
        None => holding.bond.is_some(),
    };
    match &patch.price {
        Some(PriceInput::Estimated) if !will_be_bond => {
            return invalid("only a bond can have its value estimated");
        }
        Some(price) => {
            writer.set_price(price)?;
            if matches!(price, PriceInput::Manual(_)) {
                writer.set("reviewed", Cell::Text(&dates::iso(dates::today_utc())));
            }
        }
        // A bond turned back into a plain holding cannot stay estimated.
        None if !will_be_bond && holding.price_source == Some(model::PriceSource::Estimated) => {
            return invalid("enter a value for the holding");
        }
        None => {}
    }
    if let Some(terms) = &patch.bond {
        writer.set_bond(terms.as_ref())?;
    }
    for (column, name, value) in [
        ("yield_pct", "yield", patch.yield_pct),
        ("income_monthly", "monthly income", patch.income_monthly),
        ("dividend", "dividend", patch.dividend),
        ("commitment", "commitment", patch.commitment),
        ("contract_price", "contract price", patch.contract_price),
    ] {
        if let Some(value) = value {
            if let Some(number) = value {
                check_number(name, number)?;
            }
            writer.set(column, optional_number(value));
        }
    }
    if let Some(kind) = &patch.tax_kind {
        let kind = clean_tax_kind(kind)?;
        if kind.is_empty() {
            writer.set("tax_kind", Cell::Blank);
        } else {
            writer.set("tax_kind", Cell::Text(&kind));
        }
    }
    if let Some(notes) = &patch.notes {
        let notes = clean_notes(notes)?;
        if notes.is_empty() {
            writer.set("notes", Cell::Blank);
        } else {
            writer.set("notes", Cell::Text(&notes));
        }
    }
    if let Some(months) = &patch.pay_months {
        if months.is_empty() {
            writer.set("pay_months", Cell::Blank);
        } else {
            writer.set("pay_months", Cell::Text(&months_cell(months)?));
        }
    }
    requests.extend(writer.requests);
    Ok(requests)
}

/// Deletes a holding's row and the rows of all its lots.
pub fn delete_holding(sheet: &Spreadsheet, book: &Book, id: &str) -> Result<Vec<Value>> {
    let holding = find_holding(book, id)?;
    let holdings = the_tab(sheet, tab::HOLDINGS)?;
    let mut requests = vec![layout::delete_rows_request(
        holdings.sheet_id,
        holding.row - 1,
        holding.row,
    )];
    if holding.all_lots().next().is_some() {
        let lots_tab = the_tab(sheet, tab::LOTS)?;
        // Bottom-up, so earlier deletions do not shift the rows still to go.
        let mut rows: Vec<usize> = holding.all_lots().map(|l| l.row).collect();
        rows.sort_unstable_by(|a, b| b.cmp(a));
        requests.extend(
            rows.into_iter()
                .map(|row| layout::delete_rows_request(lots_tab.sheet_id, row - 1, row)),
        );
    }
    // The payments recorded for it go with it: with the holding gone they
    // are shown nowhere, and a later holding of the same name would take
    // them for its own. What was sold carries its share of them already.
    if let Some(paid) = sheet.tab(tab::DISTRIBUTIONS) {
        if let Some(column) = paid.column("holding") {
            let key = model::normalize_key(&holding.key);
            let mut rows: Vec<usize> = paid
                .data_rows()
                .filter(|row| {
                    row.cell(column)
                        .text()
                        .is_some_and(|name| model::normalize_key(&name) == key)
                })
                .map(|row| row.index)
                .collect();
            rows.sort_unstable_by(|a, b| b.cmp(a));
            requests.extend(
                rows.into_iter()
                    .map(|row| layout::delete_rows_request(paid.sheet_id, row, row + 1)),
            );
        }
    }
    Ok(requests)
}

pub fn add_lot(
    sheet: &Spreadsheet,
    book: &Book,
    holding_id: &str,
    lot: &NewLot,
    lot_id: &str,
) -> Result<Vec<Value>> {
    let holding = find_holding(book, holding_id)?;
    if holding.key.is_empty() {
        return invalid("give the holding a symbol or a name before adding lots to it");
    }
    check_lot(lot)?;
    let lots_tab = the_tab(sheet, tab::LOTS)?;
    let mut requests = Vec::new();
    let row = room_for(lots_tab, 1, &mut requests);
    requests.extend(lot_row(lots_tab, book, row, lot_id, holding, lot)?);
    Ok(requests)
}

pub fn update_lot(
    sheet: &Spreadsheet,
    book: &Book,
    id: &str,
    patch: &LotPatch,
) -> Result<Vec<Value>> {
    let lot = find_lot(book, id)?;
    let mut writer = RowWriter::new(the_tab(sheet, tab::LOTS)?, lot.row - 1);
    if let Some(quantity) = patch.quantity {
        writer.set(
            "quantity",
            Cell::Number(check_number("quantity", quantity)?),
        );
    }
    if let Some(pieces) = &patch.pieces {
        if let Some(pieces) = pieces {
            writer.set("quantity", Cell::Number(fine_ounces(pieces)?));
        }
        writer.set_pieces(pieces.as_ref());
    }
    if let Some(planned) = patch.planned {
        writer.set(
            "planned",
            if planned {
                Cell::Bool(true)
            } else {
                Cell::Blank
            },
        );
    }
    if let Some(note) = &patch.note {
        let note = note.trim();
        writer.set(
            "note",
            if note.is_empty() {
                Cell::Blank
            } else {
                Cell::Text(note)
            },
        );
    }
    if let Some(date) = &patch.purchase_date {
        check_date(date.as_deref())?;
        writer.set(
            "purchase_date",
            date.as_deref().map_or(Cell::Blank, Cell::Text),
        );
    }
    if let Some(cost) = patch.cost_basis {
        if let Some(number) = cost {
            check_cost(number)?;
        }
        writer.set("cost_basis", optional_number(cost));
    }
    if let Some(account) = &patch.account {
        let account = known_account(book, account)?;
        writer.set(
            "account",
            if account.is_empty() {
                Cell::Blank
            } else {
                Cell::Text(&account)
            },
        );
    }
    if let Some(owner) = &patch.owner {
        let owner = owner.trim();
        writer.set(
            "owner",
            if owner.is_empty() {
                Cell::Blank
            } else {
                Cell::Text(owner)
            },
        );
    }
    Ok(writer.requests)
}

pub fn delete_lot(sheet: &Spreadsheet, book: &Book, id: &str) -> Result<Vec<Value>> {
    let lot = find_lot(book, id)?;
    let lots_tab = the_tab(sheet, tab::LOTS)?;
    Ok(vec![layout::delete_rows_request(
        lots_tab.sheet_id,
        lot.row - 1,
        lot.row,
    )])
}

fn find_account<'a>(book: &'a Book, id: &str) -> Result<&'a model::Account> {
    book.accounts
        .iter()
        .find(|a| a.id == id)
        .ok_or_else(|| Error::InvalidInput(format!("no account with id {id}")))
}

fn clean_account_name(name: &str, book: &Book, except_id: Option<&str>) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        return invalid("an account needs a name");
    }
    let taken = book.accounts.iter().any(|a| {
        Some(a.id.as_str()) != except_id
            && model::normalize_key(&a.name) == model::normalize_key(name)
    });
    if taken {
        return invalid(format!("there is already an account called {name}"));
    }
    Ok(name.to_string())
}

/// Every lot held in the account with this name, as 1-based rows of Lots.
fn lot_rows_in(book: &Book, account: &str) -> Vec<usize> {
    book.holdings
        .iter()
        .flat_map(|h| h.all_lots())
        .chain(book.orphan_lots.iter().map(|o| &o.lot))
        .filter(|lot| model::normalize_key(&lot.account) == model::normalize_key(account))
        .map(|lot| lot.row)
        .collect()
}

/// Adds an account. `id` is a fresh id.
pub fn add_account(
    sheet: &Spreadsheet,
    book: &Book,
    new: &NewAccount,
    id: &str,
) -> Result<Vec<Value>> {
    let name = clean_account_name(&new.name, book, None)?;
    let accounts = the_tab(sheet, tab::ACCOUNTS)?;
    let mut requests = Vec::new();
    let row = room_for(accounts, 1, &mut requests);
    let tax = new.tax_treatment.trim();
    let mut writer = RowWriter::new(accounts, row);
    writer.set("id", Cell::Text(id));
    writer.set("name", Cell::Text(&name));
    writer.set("owner", Cell::Text(new.owner.trim()));
    writer.set(
        "tax_treatment",
        Cell::Text(if tax.is_empty() {
            model::DEFAULT_TAX_TREATMENT
        } else {
            tax
        }),
    );
    requests.extend(writer.requests);
    requests.push(layout::row_metadata_request(
        accounts.sheet_id,
        row,
        meta::ACCOUNT_ROW,
        id,
    ));
    Ok(requests)
}

/// Changes an account. Renaming it renames it on every lot held in it, in
/// the notes of the payments recorded for it, and on the columns kept for
/// its files.
pub fn update_account(
    sheet: &Spreadsheet,
    book: &Book,
    id: &str,
    patch: &AccountPatch,
) -> Result<Vec<Value>> {
    let account = find_account(book, id)?;
    let mut writer = RowWriter::new(the_tab(sheet, tab::ACCOUNTS)?, account.row - 1);
    let mut requests = Vec::new();
    if let Some(name) = &patch.name {
        let name = clean_account_name(name, book, Some(id))?;
        writer.set("name", Cell::Text(&name));
        let lots = the_tab(sheet, tab::LOTS)?;
        if let Some(column) = lots.column("account") {
            for row in lot_rows_in(book, &account.name) {
                requests.push(layout::set_cells_request(
                    lots.sheet_id,
                    row - 1,
                    column,
                    &[Cell::Text(&name)],
                ));
            }
        }
        let was = |text: &str| text.trim().eq_ignore_ascii_case(account.name.trim());
        // A payment recorded for the account has its name as the note, which
        // is how Review knows that part of a holding is done: it follows.
        if let Ok(paid) = the_tab(sheet, tab::DISTRIBUTIONS) {
            if let Some(column) = paid.column("note") {
                for row in paid.data_rows() {
                    if row.cell(column).text().as_deref().is_some_and(was) {
                        requests.push(layout::set_cells_request(
                            paid.sheet_id,
                            row.index,
                            column,
                            &[Cell::Text(&name)],
                        ));
                    }
                }
            }
        }
        // The columns kept for the account's files, found again by its name.
        if book.import_setups.iter().any(|s| was(&s.account)) {
            let kept: Vec<crate::import::ImportSetup> = book
                .import_setups
                .iter()
                .cloned()
                .map(|mut setup| {
                    if was(&setup.account) {
                        setup.account = name.clone();
                    }
                    setup
                })
                .collect();
            let text = serde_json::to_string(&kept)
                .map_err(|e| Error::Unexpected(format!("the setups could not be written: {e}")))?;
            requests.extend(set_setting(
                sheet,
                crate::import::SETTING,
                Cell::Text(&text),
            )?);
        }
    }
    if let Some(owner) = &patch.owner {
        writer.set("owner", Cell::Text(owner.trim()));
    }
    if let Some(tax) = &patch.tax_treatment {
        let tax = tax.trim();
        writer.set(
            "tax_treatment",
            Cell::Text(if tax.is_empty() {
                model::DEFAULT_TAX_TREATMENT
            } else {
                tax
            }),
        );
    }
    requests.extend(writer.requests);
    Ok(requests)
}

/// Deletes an account that holds nothing. One that still has lots is
/// refused: the lots would be left naming an account that no longer exists.
pub fn delete_account(sheet: &Spreadsheet, book: &Book, id: &str) -> Result<Vec<Value>> {
    let account = find_account(book, id)?;
    let held = lot_rows_in(book, &account.name).len();
    if held > 0 {
        return invalid(format!(
            "{} still holds {held} lot{}; move or delete {} first",
            account.name,
            if held == 1 { "" } else { "s" },
            if held == 1 { "it" } else { "them" }
        ));
    }
    let accounts = the_tab(sheet, tab::ACCOUNTS)?;
    Ok(vec![layout::delete_rows_request(
        accounts.sheet_id,
        account.row - 1,
        account.row,
    )])
}

/// Everything the holding editor can change in one save.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HoldingSave {
    pub changes: HoldingPatch,
    /// Changes to existing lots, by lot id.
    pub lot_changes: Vec<(String, LotPatch)>,
    pub new_lots: Vec<NewLot>,
    /// Ids of lots to delete.
    pub deleted_lots: Vec<String>,
}

/// Applies a holding's changes and all its lot changes as one atomic write.
/// `new_lot_ids` are fresh ids, one per new lot.
pub fn save_holding(
    sheet: &Spreadsheet,
    book: &Book,
    id: &str,
    save: &HoldingSave,
    new_lot_ids: &[String],
) -> Result<Vec<Value>> {
    let holding = find_holding(book, id)?;
    let owns = |lot_id: &str| holding.all_lots().any(|l| l.id == lot_id);
    let foreign = save
        .lot_changes
        .iter()
        .map(|(lot_id, _)| lot_id)
        .chain(&save.deleted_lots)
        .find(|l| !owns(l));
    if let Some(lot_id) = foreign {
        return invalid(format!("lot {lot_id} does not belong to this holding"));
    }

    let mut requests = update_holding(sheet, book, id, &save.changes)?;
    for (lot_id, patch) in save
        .lot_changes
        .iter()
        .filter(|(lot_id, _)| !save.deleted_lots.contains(lot_id))
    {
        requests.extend(update_lot(sheet, book, lot_id, patch)?);
    }
    if !save.new_lots.is_empty() {
        save.new_lots.iter().try_for_each(check_lot)?;
        // New lots name the holding by the key it will have after this save.
        let key = match &save.changes.key {
            Some(key) => clean_key(key, book, Some(id))?,
            None => holding.key.clone(),
        };
        if key.is_empty() {
            return invalid("give the holding a symbol or a name before adding lots to it");
        }
        let renamed = Holding {
            key,
            lots: Vec::new(),
            ..holding.clone()
        };
        let lots_tab = the_tab(sheet, tab::LOTS)?;
        let first = room_for(lots_tab, save.new_lots.len(), &mut requests);
        for (offset, (lot, lot_id)) in save.new_lots.iter().zip(new_lot_ids).enumerate() {
            requests.extend(lot_row(
                lots_tab,
                book,
                first + offset,
                lot_id,
                &renamed,
                lot,
            )?);
        }
    }
    // Deletions go last and bottom-up, so they do not shift rows written above.
    let lots_tab = the_tab(sheet, tab::LOTS)?;
    let mut rows: Vec<usize> = holding
        .all_lots()
        .filter(|l| save.deleted_lots.contains(&l.id))
        .map(|l| l.row)
        .collect();
    rows.sort_unstable_by(|a, b| b.cmp(a));
    rows.dedup();
    requests.extend(
        rows.into_iter()
            .map(|row| layout::delete_rows_request(lots_tab.sheet_id, row - 1, row)),
    );
    Ok(requests)
}

/// Marks holdings as looked at on `date`: their values stand as they are.
pub fn mark_reviewed(
    sheet: &Spreadsheet,
    book: &Book,
    holding_ids: &[String],
    date: &str,
) -> Result<Vec<Value>> {
    check_date(Some(date))?;
    let holdings = the_tab(sheet, tab::HOLDINGS)?;
    let mut requests = Vec::new();
    for id in holding_ids {
        let holding = find_holding(book, id)?;
        let mut writer = RowWriter::new(holdings, holding.row - 1);
        writer.set("reviewed", Cell::Text(date));
        requests.extend(writer.requests);
    }
    Ok(requests)
}

/// Writes sold lots into the Closed tab, under what is there.
fn write_closed(sheet: &Spreadsheet, rows: &[crate::closed::ClosedLot]) -> Result<Vec<Value>> {
    let closed = the_tab(sheet, tab::CLOSED)?;
    let mut requests = Vec::new();
    let first = closed.rows.iter().map(|r| r.index + 1).max().unwrap_or(1);
    if first + rows.len() > closed.row_count {
        requests.push(layout::append_rows_request(
            closed.sheet_id,
            first + rows.len() - closed.row_count,
        ));
    }
    fn text(value: &str) -> Cell<'_> {
        if value.is_empty() {
            Cell::Blank
        } else {
            Cell::Text(value)
        }
    }
    for (offset, row) in rows.iter().enumerate() {
        let payments = crate::closed::payments_cell(&row.payments);
        let cells = [
            ("holding", text(&row.holding)),
            ("name", text(&row.name)),
            ("type", text(&row.asset_type)),
            ("subtype", text(&row.subtype)),
            ("theme", text(&row.theme)),
            ("account", text(&row.account)),
            ("owner", text(&row.owner)),
            ("tax_treatment", text(&row.tax_treatment)),
            ("quantity", Cell::Number(row.quantity)),
            (
                "purchase_date",
                row.purchase_date.as_deref().map_or(Cell::Blank, Cell::Text),
            ),
            ("cost_basis", optional_number(row.cost)),
            ("sale_date", Cell::Text(&row.sale_date)),
            ("proceeds", Cell::Number(row.proceeds)),
            ("income", Cell::Number(row.income)),
            ("payments", text(&payments)),
            ("currency", text(&row.currency)),
            ("note", text(&row.note)),
        ];
        // Written only where it was said: an older spreadsheet may not have
        // the column until its layout is next repaired.
        if matches!(row.tax_kind.as_str(), "short" | "long" | "exempt") {
            if let Some(column) = closed.column("tax_kind") {
                requests.push(layout::set_cells_request(
                    closed.sheet_id,
                    first + offset,
                    column,
                    &[Cell::Text(&row.tax_kind)],
                ));
            }
        }
        for (key, cell) in cells {
            let column = closed.column(key).ok_or_else(|| {
                Error::Unexpected(format!("the Closed tab has lost its {key} column"))
            })?;
            requests.push(layout::set_cells_request(
                closed.sheet_id,
                first + offset,
                column,
                &[cell],
            ));
        }
    }
    Ok(requests)
}

/// Records something that was bought and sold before the app knew of it:
/// a row of the Closed tab and nothing else. It was never a holding here, so
/// nothing is taken from the portfolio and no history is written for it.
pub fn add_closed(sheet: &Spreadsheet, lot: &crate::closed::ClosedLot) -> Result<Vec<Value>> {
    let name = lot.name.trim();
    if name.is_empty() {
        return invalid("say what was sold");
    }
    check_date(Some(lot.sale_date.as_str()))?;
    check_date(lot.purchase_date.as_deref())?;
    if !lot.quantity.is_finite() || lot.quantity <= 0.0 {
        return invalid("the quantity sold must be above zero");
    }
    if !lot.proceeds.is_finite() || lot.proceeds < 0.0 {
        return invalid("the proceeds must be a number, zero or more");
    }
    if lot.cost.is_some_and(|c| !c.is_finite() || c < 0.0) {
        return invalid("the cost must be a number, zero or more");
    }
    if !lot.income.is_finite() {
        return invalid("the income must be a number");
    }
    if lot
        .purchase_date
        .as_deref()
        .is_some_and(|bought| bought > lot.sale_date.as_str())
    {
        return invalid("the sale date is before it was bought");
    }
    let currency = lot.currency.trim().to_uppercase();
    if !currency.is_empty() && !model::is_currency_code(&currency) {
        return invalid(format!("'{currency}' is not a currency code, such as USD"));
    }
    let holding = if lot.holding.trim().is_empty() {
        name
    } else {
        lot.holding.trim()
    };
    let row = crate::closed::ClosedLot {
        holding: holding.to_string(),
        name: name.to_string(),
        asset_type: lot.asset_type.trim().to_string(),
        subtype: lot.subtype.trim().to_string(),
        theme: lot.theme.trim().to_string(),
        account: lot.account.trim().to_string(),
        owner: lot.owner.trim().to_string(),
        tax_treatment: lot.tax_treatment.trim().to_string(),
        // Only a total is known of what it paid.
        payments: Vec::new(),
        currency,
        note: lot.note.trim().to_string(),
        ..lot.clone()
    };
    write_closed(sheet, &[row])
}

/// The row of the Closed tab a sold lot stands on now, or a refusal in plain
/// words when it is no longer what the app showed.
fn closed_row(book: &Book, was: &crate::closed::ClosedLot) -> Result<usize> {
    match crate::closed::row_of(&book.closed, was) {
        Some(row) => Ok(row as usize),
        None => invalid(
            "This sale has been changed or removed since it was read. Refresh and try again.",
        ),
    }
}

/// Puts right a sold lot: what it was, when, and for how much. Its labels
/// (name, account, owner) stay as they were when it was sold.
pub fn update_closed(
    sheet: &Spreadsheet,
    book: &Book,
    was: &crate::closed::ClosedLot,
    now: &crate::closed::ClosedEdit,
) -> Result<Vec<Value>> {
    let row = closed_row(book, was)?;
    check_date(Some(now.sale_date.as_str()))?;
    check_date(now.purchase_date.as_deref())?;
    if !now.quantity.is_finite() || now.quantity <= 0.0 {
        return invalid("the quantity sold must be above zero");
    }
    if !now.proceeds.is_finite() || now.proceeds < 0.0 {
        return invalid("the proceeds must be a number, zero or more");
    }
    if now.cost.is_some_and(|c| !c.is_finite() || c < 0.0) {
        return invalid("the cost must be a number, zero or more");
    }
    if !now.income.is_finite() {
        return invalid("the income must be a number");
    }
    if now
        .purchase_date
        .as_deref()
        .is_some_and(|bought| bought > now.sale_date.as_str())
    {
        return invalid("the sale date is before the lot was bought");
    }
    let closed = the_tab(sheet, tab::CLOSED)?;
    let mut writer = RowWriter::new(closed, row);
    let note = now.note.trim();
    fn label(value: &str) -> Cell<'_> {
        if value.trim().is_empty() {
            Cell::Blank
        } else {
            Cell::Text(value.trim())
        }
    }
    writer.set("type", label(&now.asset_type));
    writer.set("subtype", label(&now.subtype));
    writer.set("theme", label(&now.theme));
    writer.set("account", label(&now.account));
    writer.set("owner", label(&now.owner));
    // Moved to another account, it is taxed as that account is.
    let account = now.account.trim();
    if account != was.account.trim() {
        let tax = book
            .accounts
            .iter()
            .find(|held| held.name == account)
            .map(|held| held.tax_treatment.as_str())
            .unwrap_or("");
        writer.set("tax_treatment", label(tax));
    }
    writer.set("quantity", Cell::Number(now.quantity));
    writer.set(
        "purchase_date",
        now.purchase_date.as_deref().map_or(Cell::Blank, Cell::Text),
    );
    writer.set("cost_basis", optional_number(now.cost));
    writer.set("sale_date", Cell::Text(&now.sale_date));
    writer.set("proceeds", Cell::Number(now.proceeds));
    writer.set(
        "note",
        if note.is_empty() {
            Cell::Blank
        } else {
            Cell::Text(note)
        },
    );
    // A total typed over takes the place of the payments it was the sum of:
    // they no longer add up to it.
    if (now.income - was.income).abs() > 0.005 {
        writer.set("income", Cell::Number(now.income));
        writer.set("payments", Cell::Blank);
    }
    Ok(writer.requests)
}

/// Takes the record of a sale out of the Closed tab. Nothing else changes:
/// what was sold is not put back.
pub fn delete_closed(
    sheet: &Spreadsheet,
    book: &Book,
    was: &crate::closed::ClosedLot,
) -> Result<Vec<Value>> {
    let row = closed_row(book, was)?;
    let closed = the_tab(sheet, tab::CLOSED)?;
    Ok(vec![layout::delete_rows_request(
        closed.sheet_id,
        row,
        row + 1,
    )])
}

/// Says how a sold lot's gain or loss is taxed: `short`, `long`, `exempt`
/// (not counted), or empty to hand it back to the app's own reading.
pub fn set_closed_tax(
    sheet: &Spreadsheet,
    book: &Book,
    was: &crate::closed::ClosedLot,
    counts: &str,
) -> Result<Vec<Value>> {
    if !matches!(counts, "" | "short" | "long" | "exempt") {
        return invalid("a sale is taxed as short, long, exempt or empty");
    }
    let row = closed_row(book, was)?;
    let closed = the_tab(sheet, tab::CLOSED)?;
    if closed.column("tax_kind").is_none() {
        return invalid("This spreadsheet has no column for that yet. Refresh and try again.");
    }
    let mut writer = RowWriter::new(closed, row);
    writer.set(
        "tax_kind",
        if counts.is_empty() {
            Cell::Blank
        } else {
            Cell::Text(counts)
        },
    );
    Ok(writer.requests)
}

/// Records the sale of lots of a holding, or of parts of them, on `date`.
/// Each goes to the Closed tab as a row of its own, with its share of what
/// the holding paid while it was held. A lot sold whole is deleted; one
/// sold in part keeps the rest, with its cost reduced in proportion. A
/// holding with nothing left is deleted.
pub fn close_lots(
    sheet: &Spreadsheet,
    book: &Book,
    holding_id: &str,
    date: &str,
    sales: &[crate::closed::Sale],
    note: &str,
) -> Result<Vec<Value>> {
    let holding = find_holding(book, holding_id)?;
    if holding.debt {
        return invalid("a debt is paid off, not sold: change its balance instead");
    }
    check_date(Some(date))?;
    if sales.is_empty() {
        return invalid("say which lots were sold");
    }
    let mut parts: Vec<(&Lot, f64, f64)> = Vec::new();
    for sale in sales {
        let Some(lot) = holding.lots.iter().find(|l| l.id == sale.lot_id) else {
            return invalid(format!(
                "lot {} does not belong to this holding",
                sale.lot_id
            ));
        };
        if parts.iter().any(|(other, _, _)| other.id == lot.id) {
            return invalid("a lot is listed twice");
        }
        let whole = lot.quantity.unwrap_or(0.0);
        if !sale.quantity.is_finite()
            || sale.quantity <= 0.0
            || sale.quantity > whole * (1.0 + 1e-9)
        {
            return invalid("the quantity sold must be above zero and no more than the lot holds");
        }
        if !sale.proceeds.is_finite() || sale.proceeds < 0.0 {
            return invalid("the proceeds must be a number, zero or more");
        }
        if lot
            .purchase_date
            .as_deref()
            .is_some_and(|bought| bought > date)
        {
            return invalid("the sale date is before the lot was bought");
        }
        let all = sale.quantity >= whole * (1.0 - 1e-9);
        if lot.pieces.is_some() && !all {
            return invalid("an item entered by weight is sold whole: change its count first to sell part of it");
        }
        parts.push((lot, if all { whole } else { sale.quantity }, sale.proceeds));
    }

    // What each lot fetched is in whole cents, and together still the sum.
    let fetched: Vec<f64> = parts.iter().map(|(_, _, proceeds)| *proceeds).collect();
    for (part, cents) in parts.iter_mut().zip(crate::closed::to_cents(&fetched)) {
        part.2 = cents;
    }

    // The rows for the Closed tab, written under what is there.
    let rows = crate::closed::closed_rows(book, holding, &parts, date, note);
    let mut requests = write_closed(sheet, &rows)?;

    // Then what is left of the holding.
    let sold_whole = |lot: &Lot| {
        parts.iter().any(|(sold, quantity, _)| {
            sold.id == lot.id && *quantity >= lot.quantity.unwrap_or(0.0)
        })
    };
    if holding.lots.iter().all(sold_whole) {
        requests.extend(delete_holding(sheet, book, holding_id)?);
        return Ok(requests);
    }
    let mut save = HoldingSave {
        changes: HoldingPatch::default(),
        lot_changes: Vec::new(),
        new_lots: Vec::new(),
        deleted_lots: Vec::new(),
    };
    for (lot, quantity, _) in &parts {
        let whole = lot.quantity.unwrap_or(0.0);
        if *quantity >= whole {
            save.deleted_lots.push(lot.id.clone());
        } else {
            let kept = (whole - quantity) / whole;
            save.lot_changes.push((
                lot.id.clone(),
                LotPatch {
                    quantity: Some(whole - quantity),
                    // To the cent: a third of a cost has no end otherwise.
                    cost_basis: lot
                        .cost_basis
                        .map(|cost| Some((cost * kept * 100.0).round() / 100.0)),
                    ..Default::default()
                },
            ));
        }
    }
    requests.extend(save_holding(sheet, book, holding_id, &save, &[])?);
    Ok(requests)
}

/// Replaces the payments recorded for one holding with `payments`. The tab
/// is written over from the top: everyone else's rows as they were, then
/// this holding's by date, with any rows left over emptied.
pub fn save_distributions(
    sheet: &Spreadsheet,
    book: &Book,
    holding_id: &str,
    payments: &[crate::valuation::Distribution],
) -> Result<Vec<Value>> {
    let holding = find_holding(book, holding_id)?;
    let paid = the_tab(sheet, tab::DISTRIBUTIONS)?;
    let keys = ["holding", "date", "amount", "kind", "note"];
    let mut columns = Vec::with_capacity(keys.len());
    for key in keys {
        columns.push(paid.column(key).ok_or_else(|| {
            Error::Unexpected(format!("the Distributions tab has lost its {key} column"))
        })?);
    }
    for payment in payments {
        check_date(Some(payment.date.as_str()))?;
        if !payment.amount.is_finite() || payment.amount == 0.0 {
            return invalid("a payment needs an amount");
        }
    }

    let own = model::normalize_key(&holding.key);
    let mut rows: Vec<(String, String, f64, String, String)> = book
        .distributions
        .iter()
        .filter(|d| model::normalize_key(&d.holding) != own)
        .map(|d| {
            (
                d.holding.clone(),
                d.date.clone(),
                d.amount,
                d.kind.clone(),
                d.note.clone(),
            )
        })
        .collect();
    let mut mine: Vec<&crate::valuation::Distribution> = payments.iter().collect();
    mine.sort_by(|a, b| a.date.cmp(&b.date));
    rows.extend(mine.into_iter().map(|p| {
        (
            holding.key.clone(),
            p.date.trim().to_string(),
            p.amount,
            p.kind.trim().to_string(),
            p.note.trim().to_string(),
        )
    }));

    let mut requests = Vec::new();
    if rows.len() + 1 > paid.row_count {
        requests.push(layout::append_rows_request(
            paid.sheet_id,
            rows.len() + 1 - paid.row_count,
        ));
    }
    fn text(value: &str) -> Cell<'_> {
        if value.is_empty() {
            Cell::Blank
        } else {
            Cell::Text(value)
        }
    }
    for (index, (name, date, amount, kind, note)) in rows.iter().enumerate() {
        let cells = [
            Cell::Text(name),
            Cell::Text(date),
            Cell::Number(*amount),
            text(kind),
            text(note),
        ];
        for (column, cell) in columns.iter().zip(cells) {
            requests.push(layout::set_cells_request(
                paid.sheet_id,
                index + 1,
                *column,
                &[cell],
            ));
        }
    }
    for row in paid.data_rows().filter(|r| r.index > rows.len()) {
        for column in &columns {
            if !row.cell(*column).is_empty() {
                requests.push(layout::set_cells_request(
                    paid.sheet_id,
                    row.index,
                    *column,
                    &[Cell::Blank],
                ));
            }
        }
    }
    Ok(requests)
}

/// Replaces what the Targets tab holds with `plans`: a row per group,
/// written over the rows that are there, with any rows left over emptied.
pub fn save_plans(
    sheet: &Spreadsheet,
    plans: &[crate::allocation::TargetPlan],
) -> Result<Vec<Value>> {
    use crate::allocation::{includes_cell, parse_includes};
    let targets = the_tab(sheet, tab::TARGETS)?;
    let keys = ["plan", "group", "target_pct", "band_pct", "includes"];
    let mut columns = Vec::with_capacity(keys.len());
    for key in keys {
        columns.push(targets.column(key).ok_or_else(|| {
            Error::Unexpected(format!("the Targets tab has lost its {key} column"))
        })?);
    }

    // Plan, group, target, band and members, a row per group.
    let mut rows: Vec<(String, String, f64, f64, String)> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for plan in plans {
        let name = plan.name.trim();
        if name.is_empty() {
            return invalid("a plan needs a name");
        }
        if names
            .iter()
            .any(|n| model::normalize_key(n) == model::normalize_key(name))
        {
            return invalid(format!("there are two plans called {name}"));
        }
        names.push(name.to_string());
        if plan.groups.is_empty() {
            return invalid(format!("the plan {name} has no groups"));
        }
        let mut groups: Vec<&str> = Vec::new();
        for group in &plan.groups {
            let label = group.name.trim();
            if label.is_empty() {
                return invalid(format!("a group in {name} has no name"));
            }
            if groups.iter().any(|g| g.eq_ignore_ascii_case(label)) {
                return invalid(format!("{name} has two groups called {label}"));
            }
            groups.push(label);
            for (what, value) in [("target", group.target_pct), ("band", group.band_pct)] {
                if !value.is_finite() || value < 0.0 {
                    return invalid(format!("the {what} of {label} must be zero or more"));
                }
            }
            if group.target_pct > 100.0 {
                return invalid(format!("the target of {label} is more than 100%"));
            }
            // Read back what would be written, so only known members stay.
            let includes = includes_cell(&parse_includes(&includes_cell(&group.includes)));
            rows.push((
                name.to_string(),
                label.to_string(),
                group.target_pct,
                group.band_pct,
                includes,
            ));
        }
    }

    let mut requests = Vec::new();
    if rows.len() + 1 > targets.row_count {
        requests.push(layout::append_rows_request(
            targets.sheet_id,
            rows.len() + 1 - targets.row_count,
        ));
    }
    for (index, (plan, group, target, band, includes)) in rows.iter().enumerate() {
        let cells = [
            Cell::Text(plan),
            Cell::Text(group),
            Cell::Number(*target),
            Cell::Number(*band),
            if includes.is_empty() {
                Cell::Blank
            } else {
                Cell::Text(includes)
            },
        ];
        for (column, cell) in columns.iter().zip(cells) {
            requests.push(layout::set_cells_request(
                targets.sheet_id,
                index + 1,
                *column,
                &[cell],
            ));
        }
    }
    // Rows left over from a longer list.
    for row in targets.data_rows().filter(|r| r.index > rows.len()) {
        for column in &columns {
            if !row.cell(*column).is_empty() {
                requests.push(layout::set_cells_request(
                    targets.sheet_id,
                    row.index,
                    *column,
                    &[Cell::Blank],
                ));
            }
        }
    }
    Ok(requests)
}

/// Writes the tax inputs to their Settings rows, adding the rows that are
/// not there yet under the last one.
pub fn set_tax_inputs(sheet: &Spreadsheet, inputs: &crate::tax::TaxInputs) -> Result<Vec<Value>> {
    use crate::tax::key;
    let amounts = [
        ("earned income", inputs.earned),
        ("spouse's earned income", inputs.spouse_earned),
        ("deduction", inputs.deduction.unwrap_or(0.0)),
    ];
    for (name, value) in amounts {
        if !value.is_finite() || value < 0.0 {
            return invalid(format!("{name} must be a number, zero or more"));
        }
    }
    // A loss is a negative gain.
    for (name, value) in [
        ("short-term gains", inputs.short_term_gains),
        ("long-term gains", inputs.long_term_gains),
    ] {
        if !value.is_finite() {
            return invalid(format!("{name} must be a number"));
        }
    }
    let status = crate::tax::clean_status(&inputs.filing_status);
    let flag = |on: bool| if on { Cell::Bool(true) } else { Cell::Blank };
    let rows: [(&str, Cell); 9] = [
        (key::FILING_STATUS, Cell::Text(status)),
        (key::EARNED, Cell::Number(inputs.earned)),
        (key::SPOUSE_EARNED, Cell::Number(inputs.spouse_earned)),
        (key::EARNED_FOREIGN, flag(inputs.earned_foreign)),
        (
            key::SPOUSE_EARNED_FOREIGN,
            flag(inputs.spouse_earned_foreign),
        ),
        (key::SHORT_TERM_GAINS, Cell::Number(inputs.short_term_gains)),
        (key::LONG_TERM_GAINS, Cell::Number(inputs.long_term_gains)),
        (
            key::DEDUCTION,
            optional_number(inputs.deduction.filter(|d| *d > 0.0)),
        ),
        (
            key::GAINS_YEAR,
            if inputs.gains_year == 0 {
                Cell::Blank
            } else {
                Cell::Number(f64::from(inputs.gains_year))
            },
        ),
    ];

    let settings = the_tab(sheet, tab::SETTINGS)?;
    let missing = || Error::Unexpected("the Settings tab has lost its columns".into());
    let (key_column, value_column) = (
        settings.column("key").ok_or_else(missing)?,
        settings.column("value").ok_or_else(missing)?,
    );
    let mut requests = Vec::new();
    let mut next = settings.rows.iter().map(|r| r.index + 1).max().unwrap_or(1);
    let absent = rows
        .iter()
        .filter(|(name, _)| {
            !settings
                .data_rows()
                .any(|r| r.cell(key_column).text().as_deref() == Some(*name))
        })
        .count();
    if next + absent > settings.row_count {
        requests.push(layout::append_rows_request(
            settings.sheet_id,
            next + absent - settings.row_count,
        ));
    }
    for (name, value) in rows {
        let found = settings
            .data_rows()
            .find(|r| r.cell(key_column).text().as_deref() == Some(name))
            .map(|r| r.index);
        let row = found.unwrap_or_else(|| {
            next += 1;
            next - 1
        });
        if found.is_none() {
            requests.push(layout::set_cells_request(
                settings.sheet_id,
                row,
                key_column,
                &[Cell::Text(name)],
            ));
        }
        requests.push(layout::set_cells_request(
            settings.sheet_id,
            row,
            value_column,
            &[value],
        ));
    }
    Ok(requests)
}

/// Writes one Settings row, adding it when it is not there.
pub fn set_setting(sheet: &Spreadsheet, name: &str, value: Cell) -> Result<Vec<Value>> {
    let settings = the_tab(sheet, tab::SETTINGS)?;
    let missing = || Error::Unexpected("the Settings tab has lost its columns".into());
    let (key_column, value_column) = (
        settings.column("key").ok_or_else(missing)?,
        settings.column("value").ok_or_else(missing)?,
    );
    let mut requests = Vec::new();
    let found = settings
        .data_rows()
        .find(|r| r.cell(key_column).text().as_deref() == Some(name))
        .map(|r| r.index);
    let row = match found {
        Some(row) => row,
        None => {
            let next = settings.rows.iter().map(|r| r.index + 1).max().unwrap_or(1);
            if next + 1 > settings.row_count {
                requests.push(layout::append_rows_request(
                    settings.sheet_id,
                    next + 1 - settings.row_count,
                ));
            }
            requests.push(layout::set_cells_request(
                settings.sheet_id,
                next,
                key_column,
                &[Cell::Text(name)],
            ));
            next
        }
    };
    requests.push(layout::set_cells_request(
        settings.sheet_id,
        row,
        value_column,
        &[value],
    ));
    Ok(requests)
}

/// Changes the currency everything is shown in. The exchange-rate row for a
/// new currency is added by upkeep at the sync that follows.
pub fn set_view_currency(sheet: &Spreadsheet, code: &str) -> Result<Vec<Value>> {
    let code = clean_currency(code)?;
    let settings = the_tab(sheet, tab::SETTINGS)?;
    let missing = || Error::Unexpected("the Settings tab has no view currency row".into());
    let (key_column, value_column) = (
        settings.column("key").ok_or_else(missing)?,
        settings.column("value").ok_or_else(missing)?,
    );
    let row = settings
        .data_rows()
        .find(|r| r.cell(key_column).text().as_deref() == Some(setting::VIEW_CURRENCY))
        .ok_or_else(missing)?;
    Ok(vec![layout::set_cells_request(
        settings.sheet_id,
        row.index,
        value_column,
        &[Cell::Text(&code)],
    )])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raw;
    use crate::repair::{plan_identity, HOLDING_IDS, LOT_IDS};
    use serde_json::json;

    /// The recorded synced sheet: Holdings is renamed "My stuff", sorted, and
    /// has `theme` moved to column A, so positions are: theme A, id B, key C,
    /// name D, type E, subtype F, debt G, currency H, price I.
    fn loaded() -> (Spreadsheet, Book) {
        let sheet = raw::parse(&raw::testing::synced());
        let ids =
            |key, spec| plan_identity(sheet.tab(key).unwrap(), spec, &mut || unreachable!()).ids;
        let book = model::build(
            &sheet,
            &ids(tab::HOLDINGS, &HOLDING_IDS),
            &ids(tab::LOTS, &LOT_IDS),
            &Default::default(),
        )
        .book;
        (sheet, book)
    }

    /// (sheet id, row, column, entered value) of every single-cell write.
    fn writes(requests: &[Value]) -> Vec<(i64, i64, i64, Value)> {
        requests
            .iter()
            .filter(|r| !r["updateCells"].is_null())
            .map(|r| {
                let update = &r["updateCells"];
                let start = &update["start"];
                (
                    start["sheetId"].as_i64().unwrap(),
                    start["rowIndex"].as_i64().unwrap(),
                    start["columnIndex"].as_i64().unwrap(),
                    update["rows"][0]["values"][0]["userEnteredValue"].clone(),
                )
            })
            .collect()
    }

    fn ticker(key: &str) -> NewHolding {
        NewHolding {
            notes: String::new(),
            secured_by: None,
            key: key.into(),
            name: None,
            asset_type: "Stocks".into(),
            subtype: "US stocks".into(),
            theme: "AI".into(),
            debt: false,
            currency: None,
            price: PriceInput::Ticker,
            yield_pct: None,
            income_monthly: None,
            dividend: None,
            pay_months: Vec::new(),
            tax_kind: Default::default(),
            not_investable: false,
            commitment: None,
            contract_price: None,
            counts_as: Vec::new(),
            bond: None,
        }
    }

    fn lot(quantity: f64) -> NewLot {
        NewLot {
            planned: false,
            fee: false,
            pieces: None,
            note: None,
            quantity,
            purchase_date: Some("2025-01-15".into()),
            cost_basis: Some(1000.0),
            account: None,
            owner: None,
        }
    }

    #[test]
    fn gold_by_weight_writes_its_pure_ounces_as_the_quantity() {
        let (sheet, book) = loaded();
        // Two 22 karat bangles of 15.55 g: 28.5 g of pure gold, 0.9166 oz.
        let bangles = NewLot {
            pieces: Some(Pieces {
                count: 2.0,
                weight: 15.551_738_4,
                unit: "g".into(),
                karat: 22.0,
            }),
            note: Some(" Wedding bangles ".into()),
            ..lot(0.0)
        };
        let requests = add_holding(
            &sheet,
            &book,
            &ticker("COMEX:GCZ99"),
            &[bangles],
            "h_new01",
            &["l_new01".into()],
        )
        .unwrap();
        let written = writes(&requests);
        let quantity = written
            .iter()
            .find(|(sheet, row, column, _)| (*sheet, *row, *column) == (2, 10, 2))
            .and_then(|(_, _, _, value)| value["numberValue"].as_f64())
            .unwrap();
        assert!((quantity - 22.0 / 24.0).abs() < 1e-9);
        assert!(written.contains(&(2, 10, 7, json!({"numberValue": 2.0}))));
        assert!(written.contains(&(2, 10, 9, json!({"stringValue": "g"}))));
        assert!(written.contains(&(2, 10, 10, json!({"numberValue": 22.0}))));
        assert!(written.contains(&(2, 10, 11, json!({"stringValue": "Wedding bangles"}))));

        // A unit nobody knows, or a karat past 24, is refused.
        for (unit, karat) in [("stone", 22.0), ("g", 25.0)] {
            let bad = NewLot {
                pieces: Some(Pieces {
                    count: 1.0,
                    weight: 10.0,
                    unit: unit.into(),
                    karat,
                }),
                ..lot(0.0)
            };
            assert!(add_holding(
                &sheet,
                &book,
                &ticker("COMEX:GCZ99"),
                &[bad],
                "h_new01",
                &["l_new01".into()]
            )
            .is_err());
        }
    }

    #[test]
    fn one_troy_ounce_or_a_tola_of_pure_gold() {
        let of = |count: f64, weight: f64, unit: &str, karat: f64| {
            Pieces {
                count,
                weight,
                unit: unit.into(),
                karat,
            }
            .fine_troy_ounces()
            .unwrap()
        };
        assert!((of(3.0, 1.0, "oz", 24.0) - 3.0).abs() < 1e-12);
        assert!((of(1.0, 1.0, "kg", 24.0) - 32.150_746_6).abs() < 1e-6);
        assert!((of(1.0, 1.0, "Tola", 24.0) - 0.375).abs() < 1e-9);
        assert!((of(1.0, 31.103_476_8, "g", 18.0) - 0.75).abs() < 1e-12);
    }

    #[test]
    fn adding_a_ticker_writes_the_row_its_formulas_and_its_lots() {
        let (sheet, book) = loaded();
        let requests = add_holding(
            &sheet,
            &book,
            &ticker("MSFT"),
            &[lot(4.0), lot(6.0)],
            "h_new01",
            &["l_new01".into(), "l_new02".into()],
        )
        .unwrap();
        let written = writes(&requests);
        // Seven holdings fill rows 2 to 8; the new one goes on row 9 (index 8).
        assert!(written.contains(&(1, 8, 1, json!({"stringValue": "h_new01"}))));
        assert!(written.contains(&(1, 8, 2, json!({"stringValue": "MSFT"}))));
        assert!(written.contains(&(1, 8, 0, json!({"stringValue": "AI"}))));
        assert!(written.contains(&(1, 8, 3, json!({"formulaValue": formulas::name("C9")}))));
        assert!(written.contains(&(1, 8, 8, json!({"formulaValue": formulas::price("C9")}))));
        assert!(written.contains(&(1, 8, 9, json!({"formulaValue": formulas::change("C9")}))));
        // No currency was given, so none is written: the quote decides.
        assert!(!written
            .iter()
            .any(|(sheet, row, column, _)| (*sheet, *row, *column) == (1, 8, 7)));
        // Nine lots fill rows 2 to 10 of Lots; the new ones follow.
        assert!(written.contains(&(2, 10, 1, json!({"stringValue": "MSFT"}))));
        assert!(written.contains(&(2, 11, 2, json!({"numberValue": 6.0}))));
        assert!(written.contains(&(2, 10, 3, json!({"stringValue": "2025-01-15"}))));
        let tags: Vec<_> = requests
            .iter()
            .filter_map(|r| {
                r["createDeveloperMetadata"]["developerMetadata"]["metadataKey"].as_str()
            })
            .collect();
        assert_eq!(
            tags,
            vec![
                "cc.row",
                "cc.lot",
                "cc.lot.holding",
                "cc.lot",
                "cc.lot.holding"
            ]
        );
    }

    #[test]
    fn manual_and_formula_prices_are_written_as_typed() {
        let (sheet, book) = loaded();
        let mut cabin = ticker("Cabin");
        cabin.price = PriceInput::Manual(250_000.0);
        cabin.debt = true;
        cabin.currency = Some("cad".into());
        let written = writes(&add_holding(&sheet, &book, &cabin, &[], "h_new01", &[]).unwrap());
        assert!(written.contains(&(1, 8, 8, json!({"numberValue": 250_000.0}))));
        assert!(written.contains(&(1, 8, 6, json!({"boolValue": true}))));
        assert!(written.contains(&(1, 8, 7, json!({"stringValue": "CAD"}))));
        assert!(
            !written.iter().any(|(_, _, column, _)| *column == 9),
            "no day change formula on a manual row"
        );

        // A name that looks like a formula stays text.
        let mut odd = ticker("=SUM(A1)");
        odd.price = PriceInput::Formula(" =IMPORTXML(\"https://example.com\",\"//b\")".into());
        let written = writes(&add_holding(&sheet, &book, &odd, &[], "h_new02", &[]).unwrap());
        assert!(written.contains(&(1, 8, 2, json!({"stringValue": "=SUM(A1)"}))));
        assert!(written.contains(&(
            1,
            8,
            8,
            json!({"formulaValue": "=IMPORTXML(\"https://example.com\",\"//b\")"})
        )));
    }

    #[test]
    fn bad_input_is_rejected_before_anything_is_planned() {
        let (sheet, book) = loaded();
        let add = |holding: &NewHolding, lots: &[NewLot]| {
            add_holding(&sheet, &book, holding, lots, "h_x1234", &["l_x1234".into()])
        };
        assert!(
            matches!(add(&ticker(" aapl "), &[]), Err(Error::InvalidInput(m)) if m.contains("already"))
        );
        assert!(matches!(
            add(&ticker("  "), &[]),
            Err(Error::InvalidInput(_))
        ));
        let mut euro = ticker("SAP");
        euro.currency = Some("EURO".into());
        assert!(matches!(add(&euro, &[]), Err(Error::InvalidInput(_))));
        let mut plain = ticker("X");
        plain.price = PriceInput::Formula("SUM(1,2)".into());
        assert!(matches!(add(&plain, &[]), Err(Error::InvalidInput(m)) if m.contains("'='")));
        let dated = NewLot {
            planned: false,
            fee: false,
            pieces: None,
            note: None,
            quantity: 1.0,
            purchase_date: Some("15/01/2025".into()),
            cost_basis: None,
            account: None,
            owner: None,
        };
        assert!(
            matches!(add(&ticker("MSFT"), &[dated]), Err(Error::InvalidInput(m)) if m.contains("YYYY-MM-DD"))
        );
        let nan = NewLot {
            planned: false,
            fee: false,
            pieces: None,
            note: None,
            quantity: f64::NAN,
            purchase_date: None,
            cost_basis: None,
            account: None,
            owner: None,
        };
        assert!(matches!(
            add(&ticker("MSFT"), &[nan]),
            Err(Error::InvalidInput(_))
        ));
    }

    #[test]
    fn renaming_a_holding_renames_it_on_its_lots() {
        let (sheet, book) = loaded();
        let aapl = book.holdings.iter().find(|h| h.key == "AAPL").unwrap();
        let patch = HoldingPatch {
            key: Some("NASDAQ:AAPL".into()),
            theme: Some("".into()),
            ..Default::default()
        };
        let written = writes(&update_holding(&sheet, &book, &aapl.id, &patch).unwrap());
        let row = aapl.row as i64 - 1;
        assert!(written.contains(&(1, row, 2, json!({"stringValue": "NASDAQ:AAPL"}))));
        assert!(written.contains(&(1, row, 0, json!({"stringValue": ""}))));
        let on_lots: Vec<_> = written.iter().filter(|(sheet, ..)| *sheet == 2).collect();
        assert_eq!(on_lots.len(), 2);
        assert!(on_lots
            .iter()
            .all(|(_, _, column, value)| *column == 1
                && *value == json!({"stringValue": "NASDAQ:AAPL"})));

        let taken = HoldingPatch {
            key: Some("btcusd".into()),
            ..Default::default()
        };
        assert!(matches!(
            update_holding(&sheet, &book, &aapl.id, &taken),
            Err(Error::InvalidInput(_))
        ));
        let same = HoldingPatch {
            key: Some("aapl".into()),
            ..Default::default()
        };
        assert!(
            update_holding(&sheet, &book, &aapl.id, &same).is_ok(),
            "a holding may keep its own name"
        );
    }

    #[test]
    fn a_debt_names_what_secures_it_and_follows_a_rename() {
        let (sheet, mut book) = loaded();
        let aapl = book
            .holdings
            .iter()
            .find(|h| h.key == "AAPL")
            .unwrap()
            .clone();
        let other = book
            .holdings
            .iter()
            .find(|h| h.key != "AAPL")
            .unwrap()
            .clone();

        // Written as the sheet spells the key, whatever the case typed.
        let link = HoldingPatch {
            secured_by: Some(" aapl ".into()),
            ..Default::default()
        };
        let written = writes(&update_holding(&sheet, &book, &other.id, &link).unwrap());
        let column = 19;
        assert!(written.contains(&(
            1,
            other.row as i64 - 1,
            column,
            json!({"stringValue": "AAPL"})
        )));

        // Nothing can be secured by itself or by a holding that is not there.
        for bad in ["AAPL", "No such thing"] {
            let patch = HoldingPatch {
                secured_by: Some(bad.into()),
                ..Default::default()
            };
            let id = if bad == "AAPL" { &aapl.id } else { &other.id };
            assert!(update_holding(&sheet, &book, id, &patch).is_err());
        }

        // Renaming what secures a debt renames it on the debt.
        book.holdings
            .iter_mut()
            .find(|h| h.id == other.id)
            .unwrap()
            .secured_by = "AAPL".into();
        let rename = HoldingPatch {
            key: Some("NASDAQ:AAPL".into()),
            ..Default::default()
        };
        let written = writes(&update_holding(&sheet, &book, &aapl.id, &rename).unwrap());
        assert!(written.contains(&(
            1,
            other.row as i64 - 1,
            column,
            json!({"stringValue": "NASDAQ:AAPL"})
        )));

        // The view gives the id of what secures it.
        let view = crate::valuation::value(&book);
        let seen = view.holdings.iter().find(|h| h.id == other.id).unwrap();
        assert_eq!(seen.secured_by.as_deref(), Some(aapl.id.as_str()));

        // An empty name clears the link.
        let clear = HoldingPatch {
            secured_by: Some(String::new()),
            ..Default::default()
        };
        let written = writes(&update_holding(&sheet, &book, &other.id, &clear).unwrap());
        assert!(written.contains(&(1, other.row as i64 - 1, column, json!({}))));
    }

    #[test]
    fn switching_price_source_and_clearing_fields() {
        let (sheet, book) = loaded();
        let house = book
            .holdings
            .iter()
            .find(|h| h.key == "Beach house")
            .unwrap();
        let patch = HoldingPatch {
            price: Some(PriceInput::Manual(700_000.0)),
            income_monthly: Some(Some(2500.0)),
            yield_pct: Some(None),
            debt: Some(false),
            ..Default::default()
        };
        let written = writes(&update_holding(&sheet, &book, &house.id, &patch).unwrap());
        let row = house.row as i64 - 1;
        assert!(written.contains(&(1, row, 8, json!({"numberValue": 700_000.0}))));
        assert!(written.contains(&(1, row, 12, json!({"numberValue": 2500.0}))));
        assert!(written.contains(&(1, row, 13, json!({}))));
        assert!(written.contains(&(1, row, 6, json!({}))));
        // A value typed by hand is stamped with the day it was typed.
        let today = dates::iso(dates::today_utc());
        assert!(written
            .iter()
            .any(|w| w.0 == 1 && w.1 == row && w.3 == json!({"stringValue": today})));
        assert_eq!(written.len(), 5);
    }

    #[test]
    fn deleting_a_holding_deletes_its_lots_bottom_up() {
        let (sheet, book) = loaded();
        let aapl = book.holdings.iter().find(|h| h.key == "AAPL").unwrap();
        let requests = delete_holding(&sheet, &book, &aapl.id).unwrap();
        let ranges: Vec<(i64, i64)> = requests
            .iter()
            .map(|r| {
                let range = &r["deleteDimension"]["range"];
                (
                    range["sheetId"].as_i64().unwrap(),
                    range["startIndex"].as_i64().unwrap(),
                )
            })
            .collect();
        assert_eq!(ranges, vec![(1, aapl.row as i64 - 1), (2, 2), (2, 1)]);
        assert!(matches!(
            delete_holding(&sheet, &book, "h_nope1"),
            Err(Error::InvalidInput(_))
        ));
    }

    #[test]
    fn lots_can_be_added_changed_and_deleted() {
        let (sheet, book) = loaded();
        let btc = book.holdings.iter().find(|h| h.key == "BTCUSD").unwrap();
        let added = add_lot(&sheet, &book, &btc.id, &lot(0.25), "l_new01").unwrap();
        assert!(writes(&added).contains(&(2, 10, 1, json!({"stringValue": "BTCUSD"}))));
        let link = added.last().unwrap();
        assert_eq!(
            link["createDeveloperMetadata"]["developerMetadata"]["metadataValue"],
            btc.id.as_str()
        );

        let existing = &btc.lots[0];
        let patch = LotPatch {
            quantity: Some(0.75),
            purchase_date: Some(None),
            ..Default::default()
        };
        let written = writes(&update_lot(&sheet, &book, &existing.id, &patch).unwrap());
        let row = existing.row as i64 - 1;
        assert_eq!(
            written,
            vec![
                (2, row, 2, json!({"numberValue": 0.75})),
                (2, row, 3, json!({}))
            ]
        );

        let deleted = delete_lot(&sheet, &book, &existing.id).unwrap();
        assert_eq!(deleted[0]["deleteDimension"]["range"]["startIndex"], row);
        // The orphan lot (it names "APPL") can be found and deleted too.
        let orphan = &book.orphan_lots[0].lot;
        assert!(delete_lot(&sheet, &book, &orphan.id).is_ok());
    }

    #[test]
    fn one_save_renames_edits_adds_and_deletes_lots() {
        let (sheet, book) = loaded();
        let aapl = book.holdings.iter().find(|h| h.key == "AAPL").unwrap();
        let (kept, dropped) = (&aapl.lots[0], &aapl.lots[1]);
        let save = HoldingSave {
            changes: HoldingPatch {
                key: Some("NASDAQ:AAPL".into()),
                ..Default::default()
            },
            lot_changes: vec![
                (
                    kept.id.clone(),
                    LotPatch {
                        quantity: Some(11.0),
                        ..Default::default()
                    },
                ),
                // A change to a lot that is also deleted is dropped.
                (
                    dropped.id.clone(),
                    LotPatch {
                        quantity: Some(99.0),
                        ..Default::default()
                    },
                ),
            ],
            new_lots: vec![lot(2.0), lot(3.0)],
            deleted_lots: vec![dropped.id.clone()],
        };
        let requests = save_holding(
            &sheet,
            &book,
            &aapl.id,
            &save,
            &["l_new01".into(), "l_new02".into()],
        )
        .unwrap();
        let written = writes(&requests);
        assert!(written.contains(&(
            1,
            aapl.row as i64 - 1,
            2,
            json!({"stringValue": "NASDAQ:AAPL"})
        )));
        assert!(written.contains(&(2, kept.row as i64 - 1, 2, json!({"numberValue": 11.0}))));
        assert!(!written
            .iter()
            .any(|(_, _, _, value)| *value == json!({"numberValue": 99.0})));
        // The two new lots take consecutive rows and carry the new name.
        assert!(written.contains(&(2, 10, 1, json!({"stringValue": "NASDAQ:AAPL"}))));
        assert!(written.contains(&(2, 11, 1, json!({"stringValue": "NASDAQ:AAPL"}))));
        assert!(written.contains(&(2, 11, 2, json!({"numberValue": 3.0}))));
        // The deletion is the last request.
        let last = requests.last().unwrap();
        assert_eq!(
            last["deleteDimension"]["range"]["startIndex"],
            dropped.row as i64 - 1
        );
        assert_eq!(
            requests
                .iter()
                .filter(|r| !r["deleteDimension"].is_null())
                .count(),
            1
        );
    }

    #[test]
    fn a_save_cannot_touch_another_holdings_lots() {
        let (sheet, book) = loaded();
        let aapl = book.holdings.iter().find(|h| h.key == "AAPL").unwrap();
        let other = &book
            .holdings
            .iter()
            .find(|h| h.key == "BTCUSD")
            .unwrap()
            .lots[0];
        let save = HoldingSave {
            deleted_lots: vec![other.id.clone()],
            ..Default::default()
        };
        assert!(
            matches!(save_holding(&sheet, &book, &aapl.id, &save, &[]), Err(Error::InvalidInput(m)) if m.contains("does not belong"))
        );
        // An empty save plans nothing.
        assert_eq!(
            save_holding(&sheet, &book, &aapl.id, &HoldingSave::default(), &[]).unwrap(),
            Vec::<Value>::new()
        );
    }

    fn with_account(book: &mut Book, name: &str, owner: &str) {
        let row = book.accounts.len() + 2;
        book.accounts.push(model::Account {
            id: format!("a_t{row:02}"),
            row,
            name: name.into(),
            owner: owner.into(),
            tax_treatment: "Taxable".into(),
        });
    }

    #[test]
    fn accounts_can_be_added_renamed_and_only_deleted_when_empty() {
        let (sheet, mut book) = loaded();
        let accounts_sheet = sheet.tab(tab::ACCOUNTS).unwrap().sheet_id;
        let new = NewAccount {
            name: " Schwab ..123 ".into(),
            owner: "Trust".into(),
            tax_treatment: String::new(),
        };
        let added = add_account(&sheet, &book, &new, "a_new01").unwrap();
        let written = writes(&added);
        assert!(written.contains(&(accounts_sheet, 1, 1, json!({"stringValue": "Schwab ..123"}))));
        assert!(written.contains(&(accounts_sheet, 1, 2, json!({"stringValue": "Trust"}))));
        assert!(
            written.contains(&(accounts_sheet, 1, 3, json!({"stringValue": "Taxable"}))),
            "taxable unless said otherwise"
        );
        assert_eq!(
            added.last().unwrap()["createDeveloperMetadata"]["developerMetadata"]["metadataKey"],
            "cc.account"
        );

        with_account(&mut book, "Schwab ..123", "Trust");
        let duplicate = NewAccount {
            name: "schwab ..123".into(),
            owner: String::new(),
            tax_treatment: String::new(),
        };
        assert!(
            matches!(add_account(&sheet, &book, &duplicate, "a_x"), Err(Error::InvalidInput(m)) if m.contains("already"))
        );

        // Put Apple's two lots in the account, then rename it: both lots follow.
        let aapl = book.holdings.iter_mut().find(|h| h.key == "AAPL").unwrap();
        for lot in &mut aapl.lots {
            lot.account = "Schwab ..123".into();
        }
        let id = book.accounts[0].id.clone();
        let patch = AccountPatch {
            name: Some("Schwab Trust".into()),
            tax_treatment: Some("Tax-free".into()),
            ..Default::default()
        };
        // The columns kept for its files follow the name; another account's are as they were.
        let table = crate::import::read(b"Symbol,Quantity,Market Value\nAAPL,10,1500\n");
        for account in ["schwab ..123", "Elsewhere"] {
            book.import_setups.push(crate::import::ImportSetup {
                account: account.into(),
                mapping: crate::import::suggest(&table),
            });
        }
        let requests = update_account(&sheet, &book, &id, &patch).unwrap();
        let kept: Vec<String> = requests
            .iter()
            .filter_map(|r| {
                r["updateCells"]["rows"][0]["values"][0]["userEnteredValue"]["stringValue"].as_str()
            })
            .filter(|text| text.starts_with('['))
            .flat_map(crate::import::setups_from)
            .map(|s| s.account)
            .collect();
        assert_eq!(
            kept,
            vec!["Schwab Trust".to_string(), "Elsewhere".to_string()]
        );
        let written = writes(&requests);
        assert!(written.contains(&(accounts_sheet, 1, 1, json!({"stringValue": "Schwab Trust"}))));
        assert!(written.contains(&(accounts_sheet, 1, 3, json!({"stringValue": "Tax-free"}))));
        assert_eq!(
            written
                .iter()
                .filter(|(s, _, column, v)| *s == 2
                    && *column == 5
                    && *v == json!({"stringValue": "Schwab Trust"}))
                .count(),
            2
        );

        // It still holds two lots, so it cannot be deleted.
        let refused = delete_account(&sheet, &book, &id);
        assert!(
            matches!(&refused, Err(Error::InvalidInput(m)) if m.contains("2 lots")),
            "{refused:?}"
        );
        with_account(&mut book, "Empty", "");
        let empty = book.accounts[1].id.clone();
        let deleted = delete_account(&sheet, &book, &empty).unwrap();
        assert_eq!(deleted[0]["deleteDimension"]["range"]["startIndex"], 2);
    }

    #[test]
    fn lots_are_written_with_their_account_or_owner() {
        let (sheet, mut book) = loaded();
        with_account(&mut book, "Schwab ..123", "Trust");
        let btc = book.holdings.iter().find(|h| h.key == "BTCUSD").unwrap();
        let in_account = NewLot {
            account: Some("schwab ..123".into()),
            ..lot(1.0)
        };
        let written = writes(&add_lot(&sheet, &book, &btc.id, &in_account, "l_new01").unwrap());
        assert!(
            written.contains(&(2, 10, 5, json!({"stringValue": "Schwab ..123"}))),
            "spelled as the Accounts tab has it"
        );
        assert!(
            !written
                .iter()
                .any(|(s, _, column, _)| *s == 2 && *column == 6),
            "no owner cell for a lot in an account"
        );

        let direct = NewLot {
            owner: Some("Isaac".into()),
            ..lot(1.0)
        };
        let written = writes(&add_lot(&sheet, &book, &btc.id, &direct, "l_new02").unwrap());
        assert!(written.contains(&(2, 10, 6, json!({"stringValue": "Isaac"}))));

        let unknown = NewLot {
            account: Some("Vanguard".into()),
            ..lot(1.0)
        };
        assert!(
            matches!(add_lot(&sheet, &book, &btc.id, &unknown, "l_x"), Err(Error::InvalidInput(m)) if m.contains("no account called Vanguard"))
        );

        // Moving a lot out of its account and giving it an owner.
        let patch = LotPatch {
            account: Some(String::new()),
            owner: Some("Isaac".into()),
            ..Default::default()
        };
        let existing = &btc.lots[0];
        let written = writes(&update_lot(&sheet, &book, &existing.id, &patch).unwrap());
        let row = existing.row as i64 - 1;
        assert_eq!(
            written,
            vec![
                (2, row, 5, json!({})),
                (2, row, 6, json!({"stringValue": "Isaac"}))
            ]
        );
    }

    #[test]
    fn view_currency_is_written_to_its_settings_row() {
        let (sheet, _) = loaded();
        let written = writes(&set_view_currency(&sheet, "eur").unwrap());
        // Settings was recreated in the recording, so its sheet id is 7.
        assert_eq!(written, vec![(7, 2, 1, json!({"stringValue": "EUR"}))]);
        assert!(matches!(
            set_view_currency(&sheet, "euro"),
            Err(Error::InvalidInput(_))
        ));
    }

    #[test]
    fn tax_inputs_get_their_own_settings_rows() {
        let (sheet, _) = loaded();
        let inputs = crate::tax::TaxInputs {
            filing_status: "Married Filing Jointly".into(),
            earned: 120_000.0,
            spouse_earned_foreign: true,
            deduction: Some(40_000.0),
            ..Default::default()
        };
        let written = writes(&set_tax_inputs(&sheet, &inputs).unwrap());
        // None of the nine rows exist yet: each is a key and a value.
        assert_eq!(written.len(), 18);
        let first = written[0].1;
        assert_eq!(
            written[0],
            (7, first, 0, json!({"stringValue": "tax_filing_status"}))
        );
        assert_eq!(written[1], (7, first, 1, json!({"stringValue": "joint"})));
        assert_eq!(
            written[3],
            (7, first + 1, 1, json!({"numberValue": 120_000.0}))
        );
        assert_eq!(written[9], (7, first + 4, 1, json!({"boolValue": true})));
        assert_eq!(
            written[15],
            (7, first + 7, 1, json!({"numberValue": 40_000.0}))
        );
        assert!(matches!(
            set_tax_inputs(
                &sheet,
                &crate::tax::TaxInputs {
                    earned: -1.0,
                    ..Default::default()
                }
            ),
            Err(Error::InvalidInput(_))
        ));
    }

    fn bill() -> NewHolding {
        NewHolding {
            key: "T-bill 2027-05-20".into(),
            asset_type: "Cash".into(),
            subtype: "T-bills".into(),
            theme: String::new(),
            currency: Some("USD".into()),
            price: PriceInput::Estimated,
            bond: Some(BondTerms {
                maturity_date: "2027-05-20".into(),
                coupon_pct: None,
                coupon_frequency: None,
                identifier: " 912797XX1 ".into(),
            }),
            ..ticker("")
        }
    }

    #[test]
    fn a_bond_is_written_with_its_terms_and_an_empty_price() {
        let (sheet, book) = loaded();
        let requests = add_holding(&sheet, &book, &bill(), &[], "h_bond1", &[]).unwrap();
        let written = writes(&requests);
        let at = |column: i64| {
            written
                .iter()
                .find(|(_, _, c, _)| *c == column)
                .map(|(_, _, _, value)| value.clone())
        };
        // The bond columns are the last five: kind, maturity, coupon,
        // coupons per year, identifier.
        assert_eq!(at(14), Some(json!({"stringValue": "bond"})));
        assert_eq!(at(15), Some(json!({"stringValue": "2027-05-20"})));
        assert_eq!(at(18), Some(json!({"stringValue": "912797XX1"})));
        // Estimated: the price cell (column I) is written empty.
        assert_eq!(at(8), Some(json!({})));
    }

    #[test]
    fn bond_terms_are_checked_and_only_a_bond_can_be_estimated() {
        let (sheet, book) = loaded();
        let add = |holding: &NewHolding| add_holding(&sheet, &book, holding, &[], "h_x", &[]);

        let mut plain = bill();
        plain.bond = None;
        assert!(matches!(add(&plain), Err(Error::InvalidInput(_))));

        let mut bad_date = bill();
        bad_date.bond.as_mut().unwrap().maturity_date = "May 2027".into();
        assert!(matches!(add(&bad_date), Err(Error::InvalidInput(_))));

        let mut bad_coupon = bill();
        bad_coupon.bond.as_mut().unwrap().coupon_pct = Some(-1.0);
        assert!(matches!(add(&bad_coupon), Err(Error::InvalidInput(_))));

        // An existing plain holding cannot be switched to an estimate
        // without becoming a bond, and can with terms.
        let id = book.holdings[0].id.clone();
        let estimate = HoldingPatch {
            price: Some(PriceInput::Estimated),
            ..HoldingPatch::default()
        };
        assert!(matches!(
            update_holding(&sheet, &book, &id, &estimate),
            Err(Error::InvalidInput(_))
        ));
        let as_bond = HoldingPatch {
            bond: Some(bill().bond),
            ..estimate
        };
        let written = writes(&update_holding(&sheet, &book, &id, &as_bond).unwrap());
        assert!(
            written
                .iter()
                .any(|(_, _, column, value)| *column == 14
                    && value == &json!({"stringValue": "bond"}))
        );
    }
}
