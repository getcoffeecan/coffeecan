//! The spreadsheet exactly as Google returns it: cells with both what was
//! typed and what it computes to, plus the metadata on tabs, columns and rows.
//!
//! Nothing here interprets the data. Repair and the model are built on top.

use crate::layout::{meta, tab};
use serde_json::{json, Value};

/// Field mask for the read that [`parse`] understands.
pub const READ_FIELDS: &str = "spreadsheetId,properties(title,timeZone,locale),\
developerMetadata(metadataId,metadataKey,metadataValue),\
sheets(properties(sheetId,title,index,gridProperties(rowCount,columnCount)),\
developerMetadata(metadataId,metadataKey,metadataValue),\
data(columnMetadata(developerMetadata(metadataId,metadataKey,metadataValue)),\
rowMetadata(developerMetadata(metadataId,metadataKey,metadataValue)),\
rowData(values(userEnteredValue,effectiveValue))))";

/// The tabs read at every sync. History tabs are read separately, later.
pub const DATA_TABS: &[&str] = &[
    tab::HOLDINGS,
    tab::LOTS,
    tab::RATES,
    tab::SETTINGS,
    tab::ACCOUNTS,
    tab::TARGETS,
    tab::DISTRIBUTIONS,
    tab::CLOSED,
];

/// Body for `spreadsheets.getByDataFilter` selecting the data tabs by their
/// metadata, whatever they are called and wherever they sit.
pub fn read_body() -> Value {
    let filters: Vec<Value> = DATA_TABS
        .iter()
        .map(|key| json!({"developerMetadataLookup": {"metadataKey": meta::TAB, "metadataValue": key}}))
        .collect();
    json!({"includeGridData": true, "dataFilters": filters})
}

/// One developer metadata entry.
#[derive(Debug, Clone, PartialEq)]
pub struct Meta {
    pub id: i64,
    pub key: String,
    pub value: String,
}

/// What the user or the app put in a cell.
#[derive(Debug, Clone, PartialEq)]
pub enum Entered {
    Empty,
    Text(String),
    Number(f64),
    Bool(bool),
    Formula(String),
}

/// What the cell currently evaluates to.
#[derive(Debug, Clone, PartialEq)]
pub enum Computed {
    Empty,
    Text(String),
    Number(f64),
    Bool(bool),
    /// Google's error message, such as the reason behind `#N/A`.
    Error(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub entered: Entered,
    pub computed: Computed,
}

pub static EMPTY_CELL: Cell = Cell {
    entered: Entered::Empty,
    computed: Computed::Empty,
};

impl Cell {
    pub fn is_empty(&self) -> bool {
        self.entered == Entered::Empty
    }

    /// The computed value as trimmed text; numbers and booleans are rendered.
    pub fn text(&self) -> Option<String> {
        match &self.computed {
            Computed::Text(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
            Computed::Number(n) => Some(format_number(*n)),
            Computed::Bool(b) => Some(if *b { "TRUE" } else { "FALSE" }.to_string()),
            _ => None,
        }
    }

    pub fn number(&self) -> Option<f64> {
        match self.computed {
            Computed::Number(n) => Some(n),
            _ => None,
        }
    }

    pub fn error(&self) -> Option<&str> {
        match &self.computed {
            Computed::Error(message) => Some(message),
            _ => None,
        }
    }
}

/// Whole numbers without a trailing `.0`, everything else as Rust prints it.
fn format_number(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        n.to_string()
    }
}

/// A row that has content, metadata, or both. Fully empty rows are skipped.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// Zero-based position in the tab. Row 0 is the header.
    pub index: usize,
    pub meta: Vec<Meta>,
    pub cells: Vec<Cell>,
}

impl Row {
    pub fn cell(&self, column: usize) -> &Cell {
        self.cells.get(column).unwrap_or(&EMPTY_CELL)
    }

    /// The first metadata entry with this key.
    pub fn meta(&self, key: &str) -> Option<&Meta> {
        self.meta.iter().find(|m| m.key == key)
    }

    /// True when every cell is empty, ignoring the given columns.
    pub fn is_blank_except(&self, ignored: &[usize]) -> bool {
        self.cells
            .iter()
            .enumerate()
            .all(|(i, c)| c.is_empty() || ignored.contains(&i))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tab {
    /// Metadata entries on the sheet itself.
    pub meta: Vec<Meta>,
    pub sheet_id: i64,
    pub title: String,
    pub row_count: usize,
    pub column_count: usize,
    /// Metadata per column, indexed by current column position.
    pub column_meta: Vec<Vec<Meta>>,
    /// Non-empty rows in sheet order, header included.
    pub rows: Vec<Row>,
}

impl Tab {
    /// The tab key from metadata, if this is one of the app's tabs.
    pub fn key(&self) -> Option<&str> {
        self.meta
            .iter()
            .find(|m| m.key == meta::TAB)
            .map(|m| m.value.as_str())
    }

    /// Current position of the first column tagged with this key.
    pub fn column(&self, key: &str) -> Option<usize> {
        self.columns_tagged(key).first().map(|(index, _)| *index)
    }

    /// Every column tagged with this key, as (position, metadata id).
    pub fn columns_tagged(&self, key: &str) -> Vec<(usize, i64)> {
        self.column_meta
            .iter()
            .enumerate()
            .flat_map(|(index, entries)| {
                entries
                    .iter()
                    .filter(|m| m.key == meta::COLUMN && m.value == key)
                    .map(move |m| (index, m.id))
            })
            .collect()
    }

    pub fn is_column_tagged(&self, index: usize) -> bool {
        self.column_meta
            .get(index)
            .is_some_and(|entries| entries.iter().any(|m| m.key == meta::COLUMN))
    }

    pub fn row(&self, index: usize) -> Option<&Row> {
        self.rows.iter().find(|r| r.index == index)
    }

    /// Header text per column position; empty string where there is none.
    pub fn headers(&self) -> Vec<String> {
        let header = self.row(0);
        (0..self.column_count)
            .map(|c| header.and_then(|h| h.cell(c).text()).unwrap_or_default())
            .collect()
    }

    /// Rows below the header.
    pub fn data_rows(&self) -> impl Iterator<Item = &Row> {
        self.rows.iter().filter(|r| r.index > 0)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Spreadsheet {
    pub title: String,
    pub time_zone: String,
    pub locale: String,
    /// Metadata entries on the spreadsheet itself.
    pub meta: Vec<Meta>,
    /// Only the tabs the read selected, in sheet order.
    pub tabs: Vec<Tab>,
}

impl Spreadsheet {
    /// Every tab tagged with this key, in sheet order.
    pub fn tabs_tagged<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a Tab> {
        self.tabs.iter().filter(move |t| t.key() == Some(key))
    }

    pub fn tab(&self, key: &str) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.key() == Some(key))
    }

    pub fn meta(&self, key: &str) -> Option<&Meta> {
        self.meta.iter().find(|m| m.key == key)
    }
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

fn parse_meta(holder: &Value) -> Vec<Meta> {
    list(&holder["developerMetadata"])
        .iter()
        .map(|m| Meta {
            id: m["metadataId"].as_i64().unwrap_or(0),
            key: text(&m["metadataKey"]),
            value: text(&m["metadataValue"]),
        })
        .collect()
}

fn parse_cell(cell: &Value) -> Cell {
    let entered = &cell["userEnteredValue"];
    let entered = if let Some(f) = entered["formulaValue"].as_str() {
        Entered::Formula(f.to_string())
    } else if let Some(n) = entered["numberValue"].as_f64() {
        Entered::Number(n)
    } else if let Some(b) = entered["boolValue"].as_bool() {
        Entered::Bool(b)
    } else {
        match entered["stringValue"].as_str() {
            Some(s) if !s.is_empty() => Entered::Text(s.to_string()),
            _ => Entered::Empty,
        }
    };
    let effective = &cell["effectiveValue"];
    let computed = if let Some(n) = effective["numberValue"].as_f64() {
        Computed::Number(n)
    } else if let Some(b) = effective["boolValue"].as_bool() {
        Computed::Bool(b)
    } else if !effective["errorValue"].is_null() {
        let error = &effective["errorValue"];
        Computed::Error(
            error["message"]
                .as_str()
                .or(error["type"].as_str())
                .unwrap_or("error")
                .to_string(),
        )
    } else {
        match effective["stringValue"].as_str() {
            Some(s) if !s.is_empty() => Computed::Text(s.to_string()),
            _ => Computed::Empty,
        }
    };
    Cell { entered, computed }
}

/// Reads a response made with [`READ_FIELDS`].
pub fn parse(spreadsheet: &Value) -> Spreadsheet {
    let mut sheets: Vec<&Value> = list(&spreadsheet["sheets"]).iter().collect();
    sheets.sort_by_key(|s| s["properties"]["index"].as_i64().unwrap_or(0));
    let tabs = sheets
        .into_iter()
        .map(|sheet| {
            let props = &sheet["properties"];
            let data = &sheet["data"][0];
            let row_data = list(&data["rowData"]);
            let row_meta = list(&data["rowMetadata"]);
            let rows = (0..row_data.len().max(row_meta.len()))
                .filter_map(|index| {
                    let cells: Vec<Cell> = row_data
                        .get(index)
                        .map(|r| list(&r["values"]).iter().map(parse_cell).collect())
                        .unwrap_or_default();
                    let meta = row_meta.get(index).map(parse_meta).unwrap_or_default();
                    // A cell filled by a formula spilling from another cell has a
                    // computed value but nothing entered.
                    let has_content = cells
                        .iter()
                        .any(|c| !c.is_empty() || c.computed != Computed::Empty);
                    (has_content || !meta.is_empty()).then_some(Row { index, meta, cells })
                })
                .collect();
            Tab {
                meta: parse_meta(sheet),
                sheet_id: props["sheetId"].as_i64().unwrap_or(0),
                title: text(&props["title"]),
                row_count: props["gridProperties"]["rowCount"].as_u64().unwrap_or(0) as usize,
                column_count: props["gridProperties"]["columnCount"].as_u64().unwrap_or(0) as usize,
                column_meta: list(&data["columnMetadata"])
                    .iter()
                    .map(parse_meta)
                    .collect(),
                rows,
            }
        })
        .collect();
    Spreadsheet {
        title: text(&spreadsheet["properties"]["title"]),
        time_zone: text(&spreadsheet["properties"]["timeZone"]),
        locale: text(&spreadsheet["properties"]["locale"]),
        meta: parse_meta(spreadsheet),
        tabs,
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    /// A recorded `getByDataFilter` response from a sheet whose rows were
    /// typed in by hand: seven holdings and nine lots, no ids, no row metadata.
    /// The same sheet after a sync and some rough handling: ids and tags in
    /// place, app formulas written, the Holdings tab renamed and sorted, a
    /// column moved to the front, one holding renamed.
    pub fn synced() -> Value {
        serde_json::from_str(include_str!("../tests/fixtures/synced.json"))
            .expect("fixture is valid JSON")
    }

    pub fn seeded_by_hand() -> Value {
        serde_json::from_str(include_str!("../tests/fixtures/seeded_by_hand.json"))
            .expect("fixture is valid JSON")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_recorded_response() {
        let sheet = parse(&testing::seeded_by_hand());
        assert_eq!(sheet.locale, "en_US");
        assert_eq!(
            sheet.meta(meta::SCHEMA).map(|m| m.value.as_str()),
            Some("1")
        );
        let keys: Vec<_> = sheet.tabs.iter().map(|t| t.key().unwrap()).collect();
        assert_eq!(keys, DATA_TABS);

        let holdings = sheet.tab(tab::HOLDINGS).unwrap();
        assert_eq!(holdings.column("key"), Some(1));
        assert_eq!(holdings.column("price"), Some(8));
        assert_eq!(holdings.headers()[1], "Symbol or name");
        assert_eq!(holdings.data_rows().count(), 7);

        let aapl = holdings.row(1).unwrap();
        assert!(aapl.cell(0).is_empty());
        assert_eq!(aapl.cell(1).text().as_deref(), Some("AAPL"));
        assert!(
            matches!(&aapl.cell(8).entered, Entered::Formula(f) if f.starts_with("=IFERROR(GOOGLEFINANCE(B2)"))
        );
        assert!(aapl.cell(8).number().unwrap() > 0.0);
        assert!(aapl.meta.is_empty());

        let mortgage = holdings.row(6).unwrap();
        assert_eq!(mortgage.cell(6).computed, Computed::Bool(true));
        assert_eq!(mortgage.cell(8).entered, Entered::Number(300000.0));
    }

    #[test]
    fn empty_strings_and_missing_cells_are_empty() {
        let sheet = parse(&testing::seeded_by_hand());
        let settings = sheet.tab(tab::SETTINGS).unwrap();
        let last_sync = settings
            .data_rows()
            .find(|r| r.cell(0).text().as_deref() == Some("last_sync"))
            .unwrap();
        assert!(last_sync.cell(1).is_empty());
        assert!(last_sync.cell(99).is_empty());
    }

    #[test]
    fn keeps_rows_that_only_carry_metadata() {
        let response = json!({"sheets": [{
            "properties": {"sheetId": 1, "title": "T", "gridProperties": {"rowCount": 4, "columnCount": 1}},
            "data": [{
                "rowData": [{"values": [{"userEnteredValue": {"stringValue": "ID"}, "effectiveValue": {"stringValue": "ID"}}]}],
                "rowMetadata": [{}, {}, {"developerMetadata": [{"metadataId": 9, "metadataKey": "cc.row", "metadataValue": "h_abc"}]}, {}],
            }],
        }]});
        let tab = &parse(&response).tabs[0];
        assert_eq!(
            tab.rows.iter().map(|r| r.index).collect::<Vec<_>>(),
            vec![0, 2]
        );
        assert_eq!(tab.row(2).unwrap().meta("cc.row").unwrap().value, "h_abc");
        assert!(tab.row(2).unwrap().is_blank_except(&[]));
    }

    #[test]
    fn errors_carry_googles_message() {
        let cell = parse_cell(&json!({
            "userEnteredValue": {"formulaValue": "=GOOGLEFINANCE(\"TYO:7203\")"},
            "effectiveValue": {"errorValue": {"type": "N_A", "message": "not authorized to access data for exchange: 'TYO'"}},
        }));
        assert_eq!(
            cell.error(),
            Some("not authorized to access data for exchange: 'TYO'")
        );
        assert_eq!(cell.number(), None);
    }
}
