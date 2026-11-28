//! Formulas the app writes into the sheet, and how it recognises its own.

use crate::layout::column_letters;

/// A1 reference for a zero-based column and row.
pub fn a1(column: usize, row: usize) -> String {
    format!("{}{}", column_letters(column), row + 1)
}

/// The price formula for a ticker holding, given the cell holding its symbol.
///
/// The one-argument form works for stocks, funds, currency pairs and crypto
/// alike. Commodity futures have history but, at least on weekends, no
/// current value, so the latest historical close is the fallback.
///
/// The fallback range ends yesterday on purpose. For futures, a range that
/// includes the spreadsheet's current day fails through the API with
/// "Historical GOOGLEFINANCE data is not available outside of the Google
/// Sheets UI", while the same range ending a day earlier works.
pub fn price(key_cell: &str) -> String {
    format!(
        "=IFERROR(GOOGLEFINANCE({key_cell}),\
         INDEX(SORT(GOOGLEFINANCE({key_cell},\"close\",TODAY()-10,TODAY()-1),1,FALSE),2,2))"
    )
}

/// Day change per unit. Only Google's own `change` attribute is used: stocks,
/// ETFs and mutual funds have it. Currency pairs, crypto and futures do not,
/// and deriving it from historical prices in every row proved unreliable
/// (Google refuses historical data through the API erratically when a sheet
/// holds many such formulas). Those holdings show change since the last
/// logged snapshot instead.
pub fn change(key_cell: &str) -> String {
    format!("=IFERROR(GOOGLEFINANCE({key_cell},\"change\"),\"\")")
}

/// The currency Google quotes the symbol in, such as `GBX` for London.
pub fn quote_currency(key_cell: &str) -> String {
    format!("=IFERROR(GOOGLEFINANCE({key_cell},\"currency\"),\"\")")
}

/// Time of the last trade behind the price.
pub fn as_of(key_cell: &str) -> String {
    format!("=IFERROR(GOOGLEFINANCE({key_cell},\"tradetime\"),\"\")")
}

/// Google's name for the symbol, or the symbol itself.
pub fn name(key_cell: &str) -> String {
    format!("=IFERROR(GOOGLEFINANCE({key_cell},\"name\"),{key_cell})")
}

/// The formula for a currency's rate to USD, given the cell holding its code.
pub fn rate(currency_cell: &str) -> String {
    format!("=GOOGLEFINANCE(\"CURRENCY:\"&{currency_cell}&\"USD\")")
}

/// True when two formulas are the same apart from case and spacing.
pub fn same(a: &str, b: &str) -> bool {
    normalize(a) == normalize(b)
}

/// Formula text reduced to what matters for comparison: Sheets may change
/// letter case and spacing of what was written.
pub fn normalize(formula: &str) -> String {
    formula
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_uppercase)
        .collect()
}

/// True when a cell's formula is the app's own price formula for that row.
pub fn is_app_price(formula: &str, key_cell: &str) -> bool {
    normalize(formula) == normalize(&price(key_cell))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a1_is_one_based_for_rows() {
        assert_eq!(a1(1, 1), "B2");
        assert_eq!(a1(26, 9), "AA10");
    }

    #[test]
    fn recognises_its_own_price_formula_despite_case_and_spacing() {
        assert!(is_app_price(&price("B2"), "B2"));
        assert!(is_app_price(
            "=iferror( GoogleFinance(b2), INDEX(SORT(GOOGLEFINANCE(B2, \"close\", TODAY()-10, TODAY() - 1), 1, false), 2, 2))",
            "B2"
        ));
        assert!(!is_app_price(&price("B3"), "B2"));
        assert!(!is_app_price("=GOOGLEFINANCE(B2)*2", "B2"));
    }
}
