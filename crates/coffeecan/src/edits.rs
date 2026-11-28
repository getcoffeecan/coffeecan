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

use crate::error::{Error, Result};
use crate::formulas;
use crate::layout::{self, meta, setting, tab, Cell};
use crate::model::{self, Book, Holding, Lot};
use crate::raw::{Spreadsheet, Tab};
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
    pub debt: bool,
    /// ISO code. `None` lets a ticker holding take the currency it is quoted in.
    pub currency: Option<String>,
    pub price: PriceInput,
    pub yield_pct: Option<f64>,
    pub income_monthly: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct NewLot {
    pub quantity: f64,
    /// `YYYY-MM-DD`.
    pub purchase_date: Option<String>,
    /// Total for the lot, in the holding's currency.
    pub cost_basis: Option<f64>,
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
    pub debt: Option<bool>,
    pub currency: Option<String>,
    pub price: Option<PriceInput>,
    pub yield_pct: Option<Option<f64>>,
    pub income_monthly: Option<Option<f64>>,
}

/// Changes to a lot. `None` leaves a field alone; `Some(None)` clears it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LotPatch {
    pub quantity: Option<f64>,
    pub purchase_date: Option<Option<String>>,
    pub cost_basis: Option<Option<f64>>,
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

fn check_lot(lot: &NewLot) -> Result<()> {
    check_number("quantity", lot.quantity)?;
    if let Some(cost) = lot.cost_basis {
        check_number("cost basis", cost)?;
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

    /// Writes the price cell and, for a ticker, the quote formulas beside it.
    fn set_price(&mut self, price: &PriceInput) -> Result<()> {
        match price {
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

fn lot_row(tab: &Tab, row: usize, id: &str, holding: &Holding, lot: &NewLot) -> Vec<Value> {
    let mut writer = RowWriter::new(tab, row);
    writer.set("id", Cell::Text(id));
    writer.set("holding", Cell::Text(&holding.key));
    writer.set("quantity", Cell::Number(lot.quantity));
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
    requests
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
        .flat_map(|h| h.lots.iter())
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
    if let Some(code) = &currency {
        writer.set("currency", Cell::Text(code));
    }
    writer.set_price(&new.price)?;
    writer.set("yield_pct", optional_number(new.yield_pct));
    writer.set("income_monthly", optional_number(new.income_monthly));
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
            requests.extend(lot_row(lots_tab, first + offset, id, &stub, lot));
        }
    }
    Ok(requests)
}

fn blank_holding() -> Holding {
    Holding {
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

    if let Some(key) = &patch.key {
        let key = clean_key(key, book, Some(id))?;
        writer.set("key", Cell::Text(&key));
        let lots_tab = the_tab(sheet, tab::LOTS)?;
        if let Some(column) = lots_tab.column("holding") {
            for lot in &holding.lots {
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
    if let Some(code) = &patch.currency {
        writer.set("currency", Cell::Text(&clean_currency(code)?));
    }
    if let Some(price) = &patch.price {
        writer.set_price(price)?;
    }
    for (column, name, value) in [
        ("yield_pct", "yield", patch.yield_pct),
        ("income_monthly", "monthly income", patch.income_monthly),
    ] {
        if let Some(value) = value {
            if let Some(number) = value {
                check_number(name, number)?;
            }
            writer.set(column, optional_number(value));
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
    if !holding.lots.is_empty() {
        let lots_tab = the_tab(sheet, tab::LOTS)?;
        // Bottom-up, so earlier deletions do not shift the rows still to go.
        let mut rows: Vec<usize> = holding.lots.iter().map(|l| l.row).collect();
        rows.sort_unstable_by(|a, b| b.cmp(a));
        requests.extend(
            rows.into_iter()
                .map(|row| layout::delete_rows_request(lots_tab.sheet_id, row - 1, row)),
        );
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
    requests.extend(lot_row(lots_tab, row, lot_id, holding, lot));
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
    if let Some(date) = &patch.purchase_date {
        check_date(date.as_deref())?;
        writer.set(
            "purchase_date",
            date.as_deref().map_or(Cell::Blank, Cell::Text),
        );
    }
    if let Some(cost) = patch.cost_basis {
        if let Some(number) = cost {
            check_number("cost basis", number)?;
        }
        writer.set("cost_basis", optional_number(cost));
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
        }
    }

    fn lot(quantity: f64) -> NewLot {
        NewLot {
            quantity,
            purchase_date: Some("2025-01-15".into()),
            cost_basis: Some(1000.0),
        }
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
            quantity: 1.0,
            purchase_date: Some("15/01/2025".into()),
            cost_basis: None,
        };
        assert!(
            matches!(add(&ticker("MSFT"), &[dated]), Err(Error::InvalidInput(m)) if m.contains("YYYY-MM-DD"))
        );
        let nan = NewLot {
            quantity: f64::NAN,
            purchase_date: None,
            cost_basis: None,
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
        assert_eq!(written.len(), 4);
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
            cost_basis: None,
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
}
