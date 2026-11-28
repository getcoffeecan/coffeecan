//! Routine maintenance of cells the app owns: its formulas on ticker rows,
//! the rows of the Settings tab, and an exchange-rate row for every currency
//! in use. Like repair, this only plans; the engine applies the plan.

use crate::formulas;
use crate::layout::{self, setting, tab, Cell};
use crate::model::{Book, PriceSource};
use crate::raw::{Entered, Spreadsheet, Tab};
use crate::repair::{Plan, Repair};
use crate::valuation::quote_unit;
use std::collections::BTreeSet;

/// App-owned formula columns on a Holdings row, with their formula builders.
/// Builds a formula from the A1 reference of a row's key cell.
type FormulaFor = fn(&str) -> String;

const OWNED: &[(&str, FormulaFor)] = &[
    ("change", formulas::change),
    ("quote_currency", formulas::quote_currency),
    ("as_of", formulas::as_of),
];

/// Requests that add `rows` below the last used row of a tab, growing the
/// tab first if it is full.
fn append_below(tab: &Tab, rows: Vec<Vec<Cell>>, column: usize, plan: &mut Plan) {
    let first = tab.rows.iter().map(|r| r.index + 1).max().unwrap_or(1);
    let needed = first + rows.len();
    if needed > tab.row_count {
        plan.requests.push(layout::append_rows_request(
            tab.sheet_id,
            needed - tab.row_count,
        ));
    }
    for (offset, cells) in rows.iter().enumerate() {
        plan.requests.push(layout::set_cells_request(
            tab.sheet_id,
            first + offset,
            column,
            cells,
        ));
    }
}

fn holdings_formulas(tab: &Tab, book: &Book, plan: &mut Plan) {
    let Some(key_column) = tab.column("key") else {
        return;
    };
    let mut written = 0;
    for holding in &book.holdings {
        let index = holding.row - 1;
        let Some(row) = tab.row(index) else {
            continue;
        };
        let key_cell = formulas::a1(key_column, index);
        let is_ticker = holding.price_source == Some(PriceSource::Ticker);
        for (column_key, formula) in OWNED {
            let Some(column) = tab.column(column_key) else {
                continue;
            };
            let wanted = formula(&key_cell);
            let current = &row.cell(column).entered;
            let has_it = matches!(current, Entered::Formula(f) if formulas::same(f, &wanted));
            if is_ticker && !has_it {
                plan.requests.push(layout::set_cells_request(
                    tab.sheet_id,
                    index,
                    column,
                    &[Cell::Formula(&wanted)],
                ));
                written += 1;
            } else if !is_ticker && has_it {
                // The row stopped being a ticker; its quote formulas would only show errors.
                plan.requests.push(layout::set_cells_request(
                    tab.sheet_id,
                    index,
                    column,
                    &[Cell::Blank],
                ));
                written += 1;
            }
        }
        // Record the currency once Google has told us what the quote is in,
        // so the cost basis keeps its currency even if the quote later fails.
        if let (Some(column), Some(quote)) = (tab.column("currency"), &holding.quote_currency) {
            if is_ticker && row.cell(column).is_empty() {
                let currency = quote_unit(quote).0;
                plan.requests.push(layout::set_cells_request(
                    tab.sheet_id,
                    index,
                    column,
                    &[Cell::Text(currency)],
                ));
                written += 1;
            }
        }
        // The name is the user's to override: only fill it when empty.
        if let Some(column) = tab.column("name") {
            if is_ticker && row.cell(column).is_empty() {
                let wanted = formulas::name(&key_cell);
                plan.requests.push(layout::set_cells_request(
                    tab.sheet_id,
                    index,
                    column,
                    &[Cell::Formula(&wanted)],
                ));
                written += 1;
            }
        }
    }
    if written > 0 {
        plan.repairs
            .push(Repair::FormulasRestored { count: written });
    }
}

fn settings_rows(tab: &Tab, plan: &mut Plan) {
    let (Some(key_column), Some(value_column)) = (tab.column("key"), tab.column("value")) else {
        return;
    };
    let present: BTreeSet<String> = tab
        .data_rows()
        .filter_map(|r| r.cell(key_column).text())
        .collect();
    let missing: Vec<&(&str, &str)> = setting::DEFAULTS
        .iter()
        .filter(|(key, _)| !present.contains(*key))
        .collect();
    if missing.is_empty() {
        return;
    }
    let first = tab.rows.iter().map(|r| r.index + 1).max().unwrap_or(1);
    let needed = first + missing.len();
    if needed > tab.row_count {
        plan.requests.push(layout::append_rows_request(
            tab.sheet_id,
            needed - tab.row_count,
        ));
    }
    for (offset, (key, value)) in missing.iter().enumerate() {
        let value = match value {
            v if v.starts_with('=') => Cell::Formula(v),
            &"" => Cell::Blank,
            v => Cell::Text(v),
        };
        let row = first + offset;
        plan.requests.push(layout::set_cells_request(
            tab.sheet_id,
            row,
            key_column,
            &[Cell::Text(key)],
        ));
        plan.requests.push(layout::set_cells_request(
            tab.sheet_id,
            row,
            value_column,
            &[value],
        ));
    }
    plan.repairs.push(Repair::SettingsAdded {
        keys: missing.iter().map(|(key, _)| key.to_string()).collect(),
    });
}

fn rate_rows(tab: &Tab, book: &Book, plan: &mut Plan) {
    let (Some(currency_column), Some(rate_column)) = (tab.column("currency"), tab.column("to_usd"))
    else {
        return;
    };
    let mut needed: BTreeSet<String> =
        BTreeSet::from(["USD".to_string(), book.view_currency.clone()]);
    for holding in &book.holdings {
        needed.insert(holding.currency.clone());
        if let Some(quote) = &holding.quote_currency {
            needed.insert(quote_unit(quote).0.to_string());
        }
    }
    for rate in &book.rates {
        needed.remove(&rate.currency);
    }
    if needed.is_empty() {
        return;
    }
    let first = tab.rows.iter().map(|r| r.index + 1).max().unwrap_or(1);
    let formulas: Vec<String> = (0..needed.len())
        .map(|offset| formulas::rate(&formulas::a1(currency_column, first + offset)))
        .collect();
    // Written as two single-cell runs per row so column order does not matter.
    let mut rows = Vec::new();
    for (code, formula) in needed.iter().zip(&formulas) {
        rows.push((
            code.as_str(),
            if code == "USD" {
                Cell::Number(1.0)
            } else {
                Cell::Formula(formula)
            },
        ));
    }
    append_below(
        tab,
        rows.iter()
            .map(|(code, _)| vec![Cell::Text(code)])
            .collect(),
        currency_column,
        plan,
    );
    for (offset, (_, rate)) in rows.iter().enumerate() {
        plan.requests.push(layout::set_cells_request(
            tab.sheet_id,
            first + offset,
            rate_column,
            &[*rate],
        ));
    }
    plan.repairs.push(Repair::RatesAdded {
        currencies: needed.into_iter().collect(),
    });
}

/// Plans the writes that keep app-owned cells in place. An empty plan means
/// there is nothing to do. After applying a non-empty plan the sheet must be
/// read again: the new formulas have values the app has not seen.
pub fn plan(sheet: &Spreadsheet, book: &Book) -> Plan {
    let mut plan = Plan::default();
    if let Some(tab) = sheet.tab(tab::HOLDINGS) {
        holdings_formulas(tab, book, &mut plan);
    }
    if let Some(tab) = sheet.tab(tab::SETTINGS) {
        settings_rows(tab, &mut plan);
    }
    if let Some(tab) = sheet.tab(tab::RATES) {
        rate_rows(tab, book, &mut plan);
    }
    plan
}

/// A request that writes the value of one Settings row. `None` if that row
/// or the tab's columns cannot be found.
pub fn set_setting(sheet: &Spreadsheet, key: &str, value: &str) -> Option<serde_json::Value> {
    let tab = sheet.tab(tab::SETTINGS)?;
    let (key_column, value_column) = (tab.column("key")?, tab.column("value")?);
    let row = tab
        .data_rows()
        .find(|r| r.cell(key_column).text().as_deref() == Some(key))?;
    Some(layout::set_cells_request(
        tab.sheet_id,
        row.index,
        value_column,
        &[Cell::Text(value)],
    ))
}

/// The request that makes a recently used sheet recalculate: writing the
/// current time into the Settings `last_sync` cell.
pub fn nudge(sheet: &Spreadsheet, stamp: &str) -> Option<serde_json::Value> {
    set_setting(sheet, setting::LAST_SYNC, stamp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model;
    use crate::raw;
    use crate::repair::{plan_identity, HOLDING_IDS, LOT_IDS};

    fn loaded() -> (Spreadsheet, Book) {
        let sheet = raw::parse(&raw::testing::seeded_by_hand());
        let mut n = 0;
        let mut id = |prefix: &str| {
            n += 1;
            format!("{prefix}t{n:02}")
        };
        let holdings = plan_identity(sheet.tab(tab::HOLDINGS).unwrap(), &HOLDING_IDS, &mut || {
            id("h_")
        })
        .ids;
        let lots = plan_identity(sheet.tab(tab::LOTS).unwrap(), &LOT_IDS, &mut || id("l_")).ids;
        let book = model::build(&sheet, &holdings, &lots, &Default::default()).book;
        (sheet, book)
    }

    fn formulas_written(plan: &Plan) -> Vec<(i64, i64, String)> {
        plan.requests
            .iter()
            .filter_map(|r| {
                let update = &r["updateCells"];
                let formula =
                    update["rows"][0]["values"][0]["userEnteredValue"]["formulaValue"].as_str()?;
                Some((
                    update["start"]["rowIndex"].as_i64()?,
                    update["start"]["columnIndex"].as_i64()?,
                    formula.to_string(),
                ))
            })
            .collect()
    }

    #[test]
    fn ticker_rows_get_their_formulas_and_other_rows_do_not() {
        let (sheet, book) = loaded();
        let plan = plan(&sheet, &book);
        let written = formulas_written(&plan);
        // Four ticker rows (AAPL, LON:VOD, BTCUSD, gold), four formulas each.
        assert_eq!(plan.repairs[0], Repair::FormulasRestored { count: 16 });
        assert!(written.contains(&(
            1,
            9,
            "=IFERROR(GOOGLEFINANCE(B2,\"change\"),\"\")".to_string()
        )));
        assert!(written.contains(&(1, 2, "=IFERROR(GOOGLEFINANCE(B2,\"name\"),B2)".to_string())));
        // Row 6 is the manually priced house: nothing is written there.
        assert!(!written
            .iter()
            .any(|(row, column, _)| *row == 5 && *column > 1));
    }

    #[test]
    fn settings_and_rates_are_completed() {
        let (sheet, book) = loaded();
        let plan = plan(&sheet, &book);
        // The recorded sheet predates the `now` row and has no GBP rate.
        assert!(plan.repairs.contains(&Repair::SettingsAdded {
            keys: vec!["now".into()]
        }));
        assert!(plan.repairs.contains(&Repair::RatesAdded {
            currencies: vec!["GBP".into()]
        }));
        let written = formulas_written(&plan);
        assert!(written.contains(&(6, 1, "=NOW()".to_string())));
        assert!(written.contains(&(3, 1, "=GOOGLEFINANCE(\"CURRENCY:\"&A4&\"USD\")".to_string())));
    }

    #[test]
    fn a_synced_sheet_needs_no_upkeep() {
        let sheet = raw::parse(&raw::testing::synced());
        let ids = |spec| {
            plan_identity(
                sheet.tab(spec).unwrap(),
                if spec == tab::HOLDINGS {
                    &HOLDING_IDS
                } else {
                    &LOT_IDS
                },
                &mut || unreachable!(),
            )
            .ids
        };
        let book = model::build(
            &sheet,
            &ids(tab::HOLDINGS),
            &ids(tab::LOTS),
            &Default::default(),
        )
        .book;
        assert_eq!(plan(&sheet, &book), Plan::default());
    }

    #[test]
    fn a_row_that_stopped_being_a_ticker_loses_its_quote_formulas() {
        let mut sheet = raw::parse(&raw::testing::synced());
        let ids = |sheet: &Spreadsheet, spec| {
            plan_identity(
                sheet.tab(spec).unwrap(),
                if spec == tab::HOLDINGS {
                    &HOLDING_IDS
                } else {
                    &LOT_IDS
                },
                &mut || unreachable!(),
            )
            .ids
        };
        // The user replaces Apple's price formula with a typed number.
        let holdings = sheet
            .tabs
            .iter_mut()
            .find(|t| t.key() == Some(tab::HOLDINGS))
            .unwrap();
        let price = holdings.column("price").unwrap();
        let key = holdings.column("key").unwrap();
        let row = holdings
            .rows
            .iter_mut()
            .find(|r| r.cell(key).text().as_deref() == Some("AAPL"))
            .unwrap();
        row.cells[price] = raw::Cell {
            entered: Entered::Number(360.0),
            computed: raw::Computed::Number(360.0),
        };
        let book = model::build(
            &sheet,
            &ids(&sheet, tab::HOLDINGS),
            &ids(&sheet, tab::LOTS),
            &Default::default(),
        )
        .book;
        let plan = plan(&sheet, &book);
        assert_eq!(plan.repairs, vec![Repair::FormulasRestored { count: 3 }]);
        assert!(plan
            .requests
            .iter()
            .all(
                |r| r["updateCells"]["rows"][0]["values"][0]["userEnteredValue"]
                    == serde_json::json!({})
            ));
    }

    #[test]
    fn nudge_targets_the_last_sync_value_cell() {
        let (sheet, _) = loaded();
        let request = nudge(&sheet, "2026-11-29T10:00:00Z").unwrap();
        assert_eq!(request["updateCells"]["start"]["rowIndex"], 3);
        assert_eq!(request["updateCells"]["start"]["columnIndex"], 1);
        assert_eq!(request["updateCells"]["start"]["sheetId"], 4);
    }
}
