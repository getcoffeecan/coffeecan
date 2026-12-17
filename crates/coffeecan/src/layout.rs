//! The spreadsheet layout: which tabs and columns exist, how a new
//! spreadsheet is built, and how an existing one is recognised.
//!
//! Tabs and columns are identified by developer metadata, never by title or
//! position, so users can rename and reorder them freely.

use serde_json::{json, Value};

/// Bumped whenever the layout changes in a way older builds cannot read.
pub const SCHEMA_VERSION: u32 = 1;

/// Drive app property that marks a file as a Coffee Can spreadsheet.
pub const APP_PROPERTY_KEY: &str = "coffeecan";
pub const APP_PROPERTY_VALUE: &str = "1";

/// Developer metadata keys.
pub mod meta {
    /// On the spreadsheet: the schema version.
    pub const SCHEMA: &str = "cc.schema";
    /// On a sheet: the tab key.
    pub const TAB: &str = "cc.tab";
    /// On a column: the column key.
    pub const COLUMN: &str = "cc.col";
    /// On a Holdings row: the holding id.
    pub const HOLDING_ROW: &str = "cc.row";
    /// On a Lots row: the lot id.
    pub const LOT_ROW: &str = "cc.lot";
    /// On a Lots row: the id of the holding the lot was last resolved to. Lets
    /// the app follow a holding that was renamed directly in the sheet.
    pub const LOT_HOLDING: &str = "cc.lot.holding";
    /// On an Accounts row: the account id.
    pub const ACCOUNT_ROW: &str = "cc.account";
}

/// Tab keys.
pub mod tab {
    pub const HOLDINGS: &str = "holdings";
    pub const LOTS: &str = "lots";
    pub const ACCOUNTS: &str = "accounts";
    pub const TARGETS: &str = "targets";
    pub const DISTRIBUTIONS: &str = "distributions";
    pub const CLOSED: &str = "closed";
    pub const RATES: &str = "rates";
    pub const SETTINGS: &str = "settings";
    pub const SNAPSHOTS: &str = "snapshots";
    pub const FX_HISTORY: &str = "fx_history";
}

/// Keys of the rows in the Settings tab.
pub mod setting {
    pub const SCHEMA_VERSION: &str = "schema_version";
    pub const VIEW_CURRENCY: &str = "view_currency";
    /// Written when the app needs fresh quotes; a write is what makes a
    /// recently used sheet recalculate.
    pub const LAST_SYNC: &str = "last_sync";
    pub const HISTORY_ESTIMATED: &str = "history_estimated";
    pub const CREATED_WITH: &str = "created_with";
    /// Holds `=NOW()`. Its value changes whenever the sheet recalculates,
    /// which is how the app tells fresh quotes from frozen ones.
    pub const NOW: &str = "now";

    /// Every row the Settings tab should have, with the value a new row gets.
    pub const DEFAULTS: &[(&str, &str)] = &[
        (SCHEMA_VERSION, "1"),
        (VIEW_CURRENCY, "USD"),
        (LAST_SYNC, ""),
        (HISTORY_ESTIMATED, ""),
        (CREATED_WITH, ""),
        (NOW, "=NOW()"),
    ];
}

pub struct ColumnSpec {
    pub key: &'static str,
    pub header: &'static str,
}

pub struct TabSpec {
    pub key: &'static str,
    pub title: &'static str,
    pub columns: &'static [ColumnSpec],
    /// Rows in a new tab. Sheets grows a tab as rows are appended.
    pub initial_rows: u32,
}

const fn col(key: &'static str, header: &'static str) -> ColumnSpec {
    ColumnSpec { key, header }
}

pub const TABS: &[TabSpec] = &[
    TabSpec {
        key: tab::HOLDINGS,
        title: "Holdings",
        initial_rows: 200,
        columns: &[
            col("id", "ID"),
            col("key", "Symbol or name"),
            col("name", "Name"),
            col("type", "Asset type"),
            col("subtype", "Subtype"),
            col("theme", "Theme"),
            col("debt", "Debt"),
            col("currency", "Currency"),
            col("price", "Price"),
            col("change", "Day change"),
            col("quote_currency", "Quote currency"),
            col("as_of", "As of"),
            col("yield_pct", "Yield %"),
            col("income_monthly", "Monthly income"),
            // What kind of holding this is beyond a plain one. `bond` means
            // the columns after it apply and the price is per 100 of face.
            col("kind", "Kind"),
            col("maturity_date", "Maturity date"),
            col("coupon_pct", "Coupon %"),
            col("coupon_frequency", "Coupons per year"),
            col("identifier", "CUSIP or ISIN"),
            // For a debt: the holding it is secured by, by its key. A mortgage
            // names the property.
            col("secured_by", "Secured by"),
            // What one share pays over a year, in the holding's currency,
            // and the months it pays in, such as `3, 6, 9, 12`: the year's
            // amount is split between them. No months means every month.
            col("dividend", "Dividend per share, yearly"),
            col("pay_months", "Paid in months"),
            // How the income is taxed, when the user says so: `qualified`,
            // `ordinary` or `exempt`. Empty lets the app decide.
            col("tax_kind", "Taxed as"),
            // TRUE leaves the holding out of target allocations: something
            // used and not invested in, such as a home lived in or a car.
            col("not_investable", "Outside targets"),
            // For a fund that spans several kinds of asset: what it is made
            // of, such as `US stocks 55%; Developed markets stocks 30%`. Each
            // part is placed in target plans as if it were that subtype or
            // type; what is left over counts as the holding's own.
            col("counts_as", "Counts as"),
            // The day a value typed by hand was last typed or confirmed as
            // still right. The app writes it; it decides what the review
            // list brings up.
            col("reviewed", "Last reviewed"),
            // For a private fund: what was committed in all, in the
            // holding's currency. Each capital call is a lot.
            col("commitment", "Commitment"),
            // For a property still being built: the agreed price of the
            // whole of it, in the holding's currency. Each instalment is a
            // lot: its quantity is its share of this price (0.1 for 10%)
            // and its date is when it is due. The value typed for the
            // holding is what the whole property is worth; the app counts
            // that less what is still to pay.
            col("contract_price", "Contract price"),
            // Whatever the user wants kept with the holding: where its
            // figures come from, links, a word for a partner or an adviser.
            // The app only keeps it and shows it; nothing is worked out
            // from it.
            col("notes", "Notes"),
        ],
    },
    TabSpec {
        key: tab::LOTS,
        title: "Lots",
        initial_rows: 500,
        columns: &[
            col("id", "ID"),
            col("holding", "Holding"),
            col("quantity", "Quantity"),
            col("purchase_date", "Purchase date"),
            col("cost_basis", "Cost basis"),
            // Where the lot is held. Names a row of the Accounts tab.
            col("account", "Account"),
            // Who owns it, for lots held outside any account. A lot in an
            // account takes the account's owner.
            col("owner", "Owner"),
            // Physical metal: how many pieces, what each weighs and how pure
            // it is. The quantity is then the pure metal in troy ounces.
            col("pieces", "Pieces"),
            col("unit_weight", "Weight each"),
            col("weight_unit", "Weight unit"),
            col("karat", "Karat"),
            // What the lot is, in the user's words.
            col("note", "Note"),
            // TRUE while the row is a payment entered ahead of its date that
            // has not been confirmed as made: an instalment on a property
            // under construction, or a capital call. The app asks about it
            // once its date has come, and clears this when told.
            col("planned", "Planned"),
            // TRUE for a cost paid on top of the price of a property under
            // construction: a tax, a registration or closing fee. It counts
            // as money put in, and pays off none of the price.
            col("fee", "Fee or tax"),
        ],
    },
    TabSpec {
        key: tab::RATES,
        title: "Rates",
        initial_rows: 50,
        columns: &[col("currency", "Currency"), col("to_usd", "To USD")],
    },
    TabSpec {
        key: tab::SETTINGS,
        title: "Settings",
        initial_rows: 20,
        columns: &[col("key", "Setting"), col("value", "Value")],
    },
    TabSpec {
        key: tab::SNAPSHOTS,
        title: "Snapshots",
        initial_rows: 1000,
        columns: &[
            col("date", "Date"),
            col("holding_id", "Holding ID"),
            col("key", "Symbol or name"),
            col("type", "Asset type"),
            col("subtype", "Subtype"),
            col("theme", "Theme"),
            col("quantity", "Quantity"),
            col("price", "Price"),
            col("currency", "Currency"),
            col("fx_to_usd", "FX to USD"),
            col("cost_basis", "Cost basis"),
            col("income_rate", "Income rate"),
            col("source", "Source"),
            // A holding spread over several accounts is logged once per
            // account, so history can be split by account, owner and tax.
            col("account", "Account"),
            col("owner", "Owner"),
            col("tax_treatment", "Tax treatment"),
        ],
    },
    TabSpec {
        key: tab::FX_HISTORY,
        title: "FX history",
        initial_rows: 1000,
        columns: &[
            col("date", "Date"),
            col("currency", "Currency"),
            col("to_usd", "To USD"),
        ],
    },
    TabSpec {
        key: tab::ACCOUNTS,
        title: "Accounts",
        initial_rows: 100,
        columns: &[
            col("id", "ID"),
            // What the user calls it, such as "Schwab brokerage ..123". Unique.
            col("name", "Account"),
            // The person or entity that owns everything in the account.
            col("owner", "Owner"),
            // Free text. The app suggests Taxable, Tax-deferred and Tax-free,
            // which exist in most countries under local names.
            col("tax_treatment", "Tax treatment"),
        ],
    },
    // Target allocations: a row per group of a plan. Rows of one plan share
    // its name and keep their order.
    TabSpec {
        key: tab::TARGETS,
        title: "Targets",
        initial_rows: 50,
        columns: &[
            col("plan", "Plan"),
            col("group", "Group"),
            col("target_pct", "Target %"),
            // How far the group may drift, as a percent of its target.
            col("band_pct", "Band %"),
            // What belongs in the group, such as
            // `type: Stocks; subtype: US stocks; holding: AAPL`.
            col("includes", "Includes"),
        ],
    },
    // Income actually received: a row per payment. Rows stay when the
    // holding they name is gone, for the record of what it paid.
    TabSpec {
        key: tab::DISTRIBUTIONS,
        title: "Distributions",
        initial_rows: 200,
        columns: &[
            // The holding that paid, by its symbol or name.
            col("holding", "Holding"),
            col("date", "Date"),
            // The whole payment, in the holding's currency.
            col("amount", "Amount"),
            // Free text: dividend, interest, rent, distribution and so on.
            col("kind", "Kind"),
            // The account that was paid, by its name; empty when the
            // payment is the whole holding's. Headed "Note" in sheets made
            // before 2026-12-17, where it was free text: the key is the same.
            col("note", "Account"),
        ],
    },
    // What has been sold: a row per lot, or part of one, that stands on its
    // own once the holding is gone.
    TabSpec {
        key: tab::CLOSED,
        // "Closed" until 2026-12-07. The tab is found by its tag, whatever its title.
        title: "Sold",
        initial_rows: 200,
        columns: &[
            col("holding", "Holding"),
            col("name", "Name"),
            col("type", "Asset type"),
            col("subtype", "Subtype"),
            col("theme", "Theme"),
            col("account", "Account"),
            col("owner", "Owner"),
            col("tax_treatment", "Tax treatment"),
            col("quantity", "Quantity"),
            col("purchase_date", "Purchase date"),
            // What the part sold had cost, in `currency`.
            col("cost_basis", "Cost basis"),
            col("sale_date", "Sale date"),
            // What the sale brought in, in all.
            col("proceeds", "Proceeds"),
            // What it paid while held, and the payments behind that sum,
            // such as `2026-03-01: 45; 2026-09-01: 60`.
            col("income", "Income received"),
            col("payments", "Payments"),
            col("currency", "Currency"),
            col("note", "Note"),
            // `short`, `long`, `exempt`, or empty for the app's own reading.
            col("tax_kind", "Taxed as"),
        ],
    },
];

pub fn tab_spec(key: &str) -> Option<&'static TabSpec> {
    TABS.iter().find(|t| t.key == key)
}

/// Sheet id given to a tab when the spreadsheet is created. Later lookups go
/// through metadata, so this only has to be unique at creation time.
fn creation_sheet_id(tab_index: usize) -> i64 {
    tab_index as i64 + 1
}

/// Column letters for a zero-based index: 0 is A, 26 is AA.
pub fn column_letters(index: usize) -> String {
    let mut n = index + 1;
    let mut out = Vec::new();
    while n > 0 {
        out.push(b'A' + ((n - 1) % 26) as u8);
        n = (n - 1) / 26;
    }
    out.reverse();
    String::from_utf8(out).expect("ASCII letters")
}

/// Body for `spreadsheets.create`: the file, its tabs and their sizes.
///
/// The locale is fixed to en_US so formulas the core writes use `,` as the
/// argument separator.
pub fn create_body(title: &str, time_zone: &str) -> Value {
    let sheets: Vec<Value> = TABS
        .iter()
        .enumerate()
        .map(|(i, t)| {
            json!({"properties": {
                "sheetId": creation_sheet_id(i),
                "title": t.title,
                "index": i,
                "gridProperties": {
                    "rowCount": t.initial_rows,
                    "columnCount": t.columns.len(),
                    "frozenRowCount": 1,
                },
            }})
        })
        .collect();
    json!({
        "properties": {"title": title, "timeZone": time_zone, "locale": "en_US"},
        "sheets": sheets,
    })
}

/// A value to write into one cell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Cell<'a> {
    /// Clears the cell.
    Blank,
    /// A real date (a serial number shown as `yyyy-mm-dd`), so the column
    /// sorts, filters and charts as dates in Sheets.
    Date(i64),
    Bool(bool),
    Text(&'a str),
    Number(f64),
    Formula(&'a str),
}

fn cell(value: Cell, bold: bool) -> Value {
    let entered = match value {
        Cell::Blank => json!({}),
        Cell::Date(serial) => json!({"numberValue": serial}),
        Cell::Bool(b) => json!({"boolValue": b}),
        Cell::Text(s) => json!({"stringValue": s}),
        Cell::Number(n) => json!({"numberValue": n}),
        Cell::Formula(f) => json!({"formulaValue": f}),
    };
    json!({"userEnteredValue": entered, "userEnteredFormat": {"textFormat": {"bold": bold}}})
}

fn metadata(key: &str, value: &str, location: Value) -> Value {
    json!({"createDeveloperMetadata": {"developerMetadata": {
        "metadataKey": key,
        "metadataValue": value,
        "location": location,
        "visibility": "DOCUMENT",
    }}})
}

/// Requests that tag one tab and its columns and fill its first rows:
/// the header, plus the default rows of Settings and Rates.
pub fn tab_setup_requests(
    spec: &TabSpec,
    sheet_id: i64,
    view_currency: &str,
    app_version: &str,
) -> Vec<Value> {
    let mut requests = vec![metadata(meta::TAB, spec.key, json!({"sheetId": sheet_id}))];
    for (c, column) in spec.columns.iter().enumerate() {
        requests.push(column_metadata_request(sheet_id, c, column.key));
    }

    let mut rows = vec![
        json!({"values": spec.columns.iter().map(|c| cell(Cell::Text(c.header), true)).collect::<Vec<_>>()}),
    ];
    let pair = |k: &str, v: Cell| json!({"values": [cell(Cell::Text(k), false), cell(v, false)]});
    match spec.key {
        tab::SETTINGS => {
            rows.push(pair(
                setting::SCHEMA_VERSION,
                Cell::Number(SCHEMA_VERSION as f64),
            ));
            rows.push(pair(setting::VIEW_CURRENCY, Cell::Text(view_currency)));
            rows.push(pair(setting::LAST_SYNC, Cell::Text("")));
            rows.push(pair(setting::HISTORY_ESTIMATED, Cell::Text("")));
            rows.push(pair(setting::CREATED_WITH, Cell::Text(app_version)));
            rows.push(pair(setting::NOW, Cell::Formula("=NOW()")));
        }
        tab::RATES => {
            rows.push(pair("USD", Cell::Number(1.0)));
            if view_currency != "USD" {
                rows.push(pair(
                    view_currency,
                    Cell::Formula(&crate::formulas::rate("A3")),
                ));
            }
        }
        _ => {}
    }
    requests.push(json!({"updateCells": {
        "start": {"sheetId": sheet_id, "rowIndex": 0, "columnIndex": 0},
        "rows": rows,
        "fields": "userEnteredValue,userEnteredFormat.textFormat.bold",
    }}));
    requests
}

/// Tags one column with its key.
pub fn column_metadata_request(sheet_id: i64, column_index: usize, key: &str) -> Value {
    metadata(
        meta::COLUMN,
        key,
        json!({"dimensionRange": {
            "sheetId": sheet_id, "dimension": "COLUMNS", "startIndex": column_index, "endIndex": column_index + 1,
        }}),
    )
}

/// Tags one row with an id (`meta::HOLDING_ROW`, `meta::LOT_ROW`, ...).
pub fn row_metadata_request(sheet_id: i64, row_index: usize, key: &str, value: &str) -> Value {
    metadata(
        key,
        value,
        json!({"dimensionRange": {
            "sheetId": sheet_id, "dimension": "ROWS", "startIndex": row_index, "endIndex": row_index + 1,
        }}),
    )
}

/// Tags a sheet as one of the app's tabs.
pub fn tab_metadata_request(sheet_id: i64, key: &str) -> Value {
    metadata(meta::TAB, key, json!({"sheetId": sheet_id}))
}

/// Records the schema version on the spreadsheet.
pub fn schema_metadata_request() -> Value {
    metadata(
        meta::SCHEMA,
        &SCHEMA_VERSION.to_string(),
        json!({"spreadsheet": true}),
    )
}

/// Changes the value of an existing metadata entry.
pub fn update_metadata_request(metadata_id: i64, value: &str) -> Value {
    json!({"updateDeveloperMetadata": {
        "dataFilters": [{"developerMetadataLookup": {"metadataId": metadata_id}}],
        "developerMetadata": {"metadataValue": value},
        "fields": "metadataValue",
    }})
}

/// Removes one metadata entry. The cells it was attached to are untouched.
pub fn delete_metadata_request(metadata_id: i64) -> Value {
    json!({"deleteDeveloperMetadata": {"dataFilter": {"developerMetadataLookup": {"metadataId": metadata_id}}}})
}

/// Writes one text cell and nothing else.
pub fn set_text_request(
    sheet_id: i64,
    row_index: usize,
    column_index: usize,
    text: &str,
    bold: bool,
) -> Value {
    json!({"updateCells": {
        "start": {"sheetId": sheet_id, "rowIndex": row_index, "columnIndex": column_index},
        "rows": [{"values": [cell(Cell::Text(text), bold)]}],
        "fields": "userEnteredValue,userEnteredFormat.textFormat.bold",
    }})
}

/// Writes a run of cells along one row, values only: formatting is untouched.
pub fn set_cells_request(
    sheet_id: i64,
    row_index: usize,
    column_index: usize,
    cells: &[Cell],
) -> Value {
    let values: Vec<Value> = cells
        .iter()
        .map(|c| {
            let mut written = cell(*c, false);
            written
                .as_object_mut()
                .expect("cell is an object")
                .remove("userEnteredFormat");
            written
        })
        .collect();
    json!({"updateCells": {
        "start": {"sheetId": sheet_id, "rowIndex": row_index, "columnIndex": column_index},
        "rows": [{"values": values}],
        "fields": "userEnteredValue",
    }})
}

/// Deletes whole rows: `start` inclusive, `end` exclusive, zero-based.
pub fn delete_rows_request(sheet_id: i64, start: usize, end: usize) -> Value {
    json!({"deleteDimension": {"range": {
        "sheetId": sheet_id, "dimension": "ROWS", "startIndex": start, "endIndex": end,
    }}})
}

/// Appends rows after the last row that has data, typed cell by cell.
/// Each row lists its cells from column A; `Cell::Blank` leaves a gap.
pub fn append_cells_request(sheet_id: i64, rows: &[Vec<Cell>]) -> Value {
    let rows: Vec<Value> = rows
        .iter()
        .map(|cells| {
            let values: Vec<Value> = cells
                .iter()
                .map(|c| match c {
                    Cell::Blank => json!({}),
                    Cell::Date(_) => json!({
                        "userEnteredValue": cell(*c, false)["userEnteredValue"],
                        "userEnteredFormat": {"numberFormat": {"type": "DATE", "pattern": "yyyy-mm-dd"}},
                    }),
                    other => json!({"userEnteredValue": cell(*other, false)["userEnteredValue"]}),
                })
                .collect();
            json!({"values": values})
        })
        .collect();
    json!({"appendCells": {
        "sheetId": sheet_id,
        "rows": rows,
        "fields": "userEnteredValue,userEnteredFormat.numberFormat",
    }})
}

/// Adds rows at the bottom of a tab.
pub fn append_rows_request(sheet_id: i64, count: usize) -> Value {
    json!({"appendDimension": {"sheetId": sheet_id, "dimension": "ROWS", "length": count}})
}

/// Adds an empty tab sized for its spec.
pub fn add_tab_request(spec: &TabSpec, sheet_id: i64) -> Value {
    json!({"addSheet": {"properties": {
        "sheetId": sheet_id,
        "title": spec.title,
        "gridProperties": {
            "rowCount": spec.initial_rows,
            "columnCount": spec.columns.len(),
            "frozenRowCount": 1,
        },
    }}})
}

/// Requests for one atomic `batchUpdate` that turns a spreadsheet made from
/// [`create_body`] into a Coffee Can spreadsheet: headers, metadata, the
/// Settings and Rates rows, and the holding dropdown on Lots.
pub fn setup_requests(view_currency: &str, app_version: &str) -> Vec<Value> {
    let mut requests = vec![schema_metadata_request()];
    for (i, t) in TABS.iter().enumerate() {
        requests.extend(tab_setup_requests(
            t,
            creation_sheet_id(i),
            view_currency,
            app_version,
        ));
    }

    // Lots point at holdings by their visible key; offer the existing keys.
    let position = |tab_key: &str, column_key: &str| {
        let i = TABS
            .iter()
            .position(|t| t.key == tab_key)
            .expect("known tab");
        let c = TABS[i]
            .columns
            .iter()
            .position(|c| c.key == column_key)
            .expect("known column");
        (i, c)
    };
    let (holdings, key_col) = position(tab::HOLDINGS, "key");
    let (lots, holding_col) = position(tab::LOTS, "holding");
    let letter = column_letters(key_col);
    requests.push(json!({"setDataValidation": {
        "range": {
            "sheetId": creation_sheet_id(lots),
            "startRowIndex": 1,
            "startColumnIndex": holding_col,
            "endColumnIndex": holding_col + 1,
        },
        "rule": {
            "condition": {"type": "ONE_OF_RANGE", "values": [{
                "userEnteredValue": format!("='{}'!{letter}2:{letter}", TABS[holdings].title),
            }]},
            "showCustomUi": true,
            "strict": false,
        },
    }}));
    // Lots name their account the same way.
    let (accounts, name_col) = position(tab::ACCOUNTS, "name");
    let (_, account_col) = position(tab::LOTS, "account");
    let letter = column_letters(name_col);
    requests.push(json!({"setDataValidation": {
        "range": {
            "sheetId": creation_sheet_id(lots),
            "startRowIndex": 1,
            "startColumnIndex": account_col,
            "endColumnIndex": account_col + 1,
        },
        "rule": {
            "condition": {"type": "ONE_OF_RANGE", "values": [{
                "userEnteredValue": format!("='{}'!{letter}2:{letter}", TABS[accounts].title),
            }]},
            "showCustomUi": true,
            "strict": false,
        },
    }}));
    requests
}

/// Field mask for the read that [`parse_layout`] understands.
pub const LAYOUT_FIELDS: &str = "spreadsheetId,properties(title,timeZone,locale),\
developerMetadata(metadataKey,metadataValue),\
sheets(properties(sheetId,title,gridProperties(rowCount,columnCount)),\
developerMetadata(metadataKey,metadataValue),\
data(columnMetadata(developerMetadata(metadataKey,metadataValue))))";

/// Where things currently are in a spreadsheet, as far as metadata says.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub title: String,
    pub time_zone: String,
    pub locale: String,
    /// From spreadsheet metadata. `None` if it is missing or not a number.
    pub schema_version: Option<u32>,
    pub tabs: Vec<TabLayout>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TabLayout {
    /// Tab key from metadata. `None` for tabs the app does not own.
    pub key: Option<String>,
    pub sheet_id: i64,
    pub title: String,
    pub row_count: u32,
    pub column_count: u32,
    /// Columns that carry a column key, in sheet order.
    pub columns: Vec<ColumnLayout>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ColumnLayout {
    pub key: String,
    /// Zero-based position in the tab right now.
    pub index: usize,
}

impl Layout {
    /// The first tab carrying this key.
    pub fn tab(&self, key: &str) -> Option<&TabLayout> {
        self.tabs.iter().find(|t| t.key.as_deref() == Some(key))
    }
}

impl TabLayout {
    /// Current position of the first column carrying this key.
    pub fn column(&self, key: &str) -> Option<usize> {
        self.columns.iter().find(|c| c.key == key).map(|c| c.index)
    }
}

fn metadata_value<'a>(holder: &'a Value, key: &str) -> Option<&'a str> {
    holder["developerMetadata"]
        .as_array()?
        .iter()
        .find(|m| m["metadataKey"] == key)
        .and_then(|m| m["metadataValue"].as_str())
}

/// Reads a `spreadsheets.get` response made with [`LAYOUT_FIELDS`].
pub fn parse_layout(spreadsheet: &Value) -> Layout {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let tabs = spreadsheet["sheets"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|sheet| {
            let props = &sheet["properties"];
            let columns = sheet["data"][0]["columnMetadata"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default()
                .iter()
                .enumerate()
                .filter_map(|(index, column)| {
                    metadata_value(column, meta::COLUMN).map(|key| ColumnLayout {
                        key: key.to_string(),
                        index,
                    })
                })
                .collect();
            TabLayout {
                key: metadata_value(sheet, meta::TAB).map(str::to_string),
                sheet_id: props["sheetId"].as_i64().unwrap_or(0),
                title: text(&props["title"]),
                row_count: props["gridProperties"]["rowCount"].as_u64().unwrap_or(0) as u32,
                column_count: props["gridProperties"]["columnCount"].as_u64().unwrap_or(0) as u32,
                columns,
            }
        })
        .collect();
    Layout {
        title: text(&spreadsheet["properties"]["title"]),
        time_zone: text(&spreadsheet["properties"]["timeZone"]),
        locale: text(&spreadsheet["properties"]["locale"]),
        schema_version: metadata_value(spreadsheet, meta::SCHEMA).and_then(|v| v.parse().ok()),
        tabs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn column_letters_cover_single_and_double() {
        assert_eq!(column_letters(0), "A");
        assert_eq!(column_letters(25), "Z");
        assert_eq!(column_letters(26), "AA");
        assert_eq!(column_letters(27), "AB");
        assert_eq!(column_letters(701), "ZZ");
    }

    #[test]
    fn tab_and_column_keys_are_unique() {
        let tabs: HashSet<_> = TABS.iter().map(|t| t.key).collect();
        assert_eq!(tabs.len(), TABS.len());
        for t in TABS {
            let columns: HashSet<_> = t.columns.iter().map(|c| c.key).collect();
            assert_eq!(
                columns.len(),
                t.columns.len(),
                "duplicate column key in {}",
                t.key
            );
        }
    }

    #[test]
    fn create_body_sizes_each_tab_to_its_columns() {
        let body = create_body("Coffee Can", "America/New_York");
        assert_eq!(body["properties"]["locale"], "en_US");
        let sheets = body["sheets"].as_array().unwrap();
        assert_eq!(sheets.len(), TABS.len());
        for (sheet, spec) in sheets.iter().zip(TABS) {
            assert_eq!(sheet["properties"]["title"], spec.title);
            assert_eq!(
                sheet["properties"]["gridProperties"]["columnCount"],
                spec.columns.len()
            );
        }
    }

    #[test]
    fn setup_tags_every_tab_and_column() {
        let requests = setup_requests("EUR", "0.1.0");
        let tagged = |key: &str| {
            requests
                .iter()
                .filter(|r| r["createDeveloperMetadata"]["developerMetadata"]["metadataKey"] == key)
                .count()
        };
        assert_eq!(tagged(meta::SCHEMA), 1);
        assert_eq!(tagged(meta::TAB), TABS.len());
        assert_eq!(
            tagged(meta::COLUMN),
            TABS.iter().map(|t| t.columns.len()).sum::<usize>()
        );
    }

    #[test]
    fn setup_adds_a_rate_row_only_for_a_non_usd_view_currency() {
        let rates_rows = |currency: &str| {
            let index = TABS.iter().position(|t| t.key == tab::RATES).unwrap();
            setup_requests(currency, "0.1.0")
                .into_iter()
                .find(|r| r["updateCells"]["start"]["sheetId"] == creation_sheet_id(index))
                .unwrap()["updateCells"]["rows"]
                .as_array()
                .unwrap()
                .clone()
        };
        assert_eq!(rates_rows("USD").len(), 2);
        let eur = rates_rows("EUR");
        assert_eq!(eur.len(), 3);
        assert_eq!(
            eur[2]["values"][1]["userEnteredValue"]["formulaValue"],
            "=GOOGLEFINANCE(\"CURRENCY:\"&A3&\"USD\")"
        );
    }

    #[test]
    fn lots_dropdown_points_at_the_holdings_key_column() {
        let requests = setup_requests("USD", "0.1.0");
        let rule = requests
            .iter()
            .find(|r| !r["setDataValidation"].is_null())
            .unwrap();
        assert_eq!(
            rule["setDataValidation"]["rule"]["condition"]["values"][0]["userEnteredValue"],
            "='Holdings'!B2:B"
        );
        assert_eq!(rule["setDataValidation"]["range"]["startColumnIndex"], 1);
    }

    #[test]
    fn parse_layout_follows_metadata_not_titles_or_positions() {
        let col = |key: Option<&str>| match key {
            Some(k) => {
                json!({"developerMetadata": [{"metadataKey": meta::COLUMN, "metadataValue": k}]})
            }
            None => json!({}),
        };
        let response = json!({
            "properties": {"title": "My money", "timeZone": "Europe/London", "locale": "en_GB"},
            "developerMetadata": [{"metadataKey": meta::SCHEMA, "metadataValue": "1"}],
            "sheets": [
                {"properties": {"sheetId": 7, "title": "Notes", "gridProperties": {"rowCount": 10, "columnCount": 3}},
                 "data": [{"columnMetadata": [{}, {}, {}]}]},
                {"properties": {"sheetId": 3, "title": "My Holdings", "gridProperties": {"rowCount": 200, "columnCount": 4}},
                 "developerMetadata": [{"metadataKey": meta::TAB, "metadataValue": "holdings"}],
                 "data": [{"columnMetadata": [col(Some("id")), col(None), col(Some("price")), col(Some("key"))]}]},
            ],
        });
        let layout = parse_layout(&response);
        assert_eq!(layout.schema_version, Some(1));
        assert_eq!(layout.locale, "en_GB");
        assert_eq!(layout.tabs[0].key, None);
        let holdings = layout.tab(tab::HOLDINGS).unwrap();
        assert_eq!(holdings.title, "My Holdings");
        assert_eq!(holdings.sheet_id, 3);
        assert_eq!(holdings.column("key"), Some(3));
        assert_eq!(holdings.column("price"), Some(2));
        assert_eq!(holdings.column("name"), None);
        assert!(layout.tab(tab::LOTS).is_none());
    }
}
