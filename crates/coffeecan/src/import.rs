//! Bringing an account in line with a file from a bank or a broker.
//!
//! No institution is known by name here. The file is read as a table, the
//! user says which column is what (the app suggests, and remembers), and the
//! rows are compared with what the account holds: nothing is changed until
//! the user has seen each change and agreed to it.
//!
//! Two kinds of file are read. A *holdings* file lists what an account holds
//! (a broker's positions or tax lots). A *balance* file is a bank's list of
//! transactions with a running balance, of which only the latest balance is
//! taken. A list of buys and sells is not read: see notes/roadmap.md.
//!
//! Everything here is pure: the file's bytes in, proposals out.

use crate::dates;
use crate::model::normalize_key;
use crate::valuation::{HoldingView, PortfolioView};
use serde::{Deserialize, Serialize};

// MARK: Reading the file as a table

/// The file's text, whatever it was saved as: UTF-8 with or without a mark,
/// or UTF-16 (which some banks' exports are).
pub fn decode(bytes: &[u8]) -> String {
    let utf16 = |little: bool, body: &[u8]| {
        let units: Vec<u16> = body
            .chunks_exact(2)
            .map(|pair| {
                if little {
                    u16::from_le_bytes([pair[0], pair[1]])
                } else {
                    u16::from_be_bytes([pair[0], pair[1]])
                }
            })
            .collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xFF, 0xFE, rest @ ..] => utf16(true, rest),
        [0xFE, 0xFF, rest @ ..] => utf16(false, rest),
        // No mark, and every other byte nothing: UTF-16 all the same.
        _ if bytes.len() >= 4 && bytes[1] == 0 && bytes[3] == 0 => utf16(true, bytes),
        _ => match std::str::from_utf8(bytes) {
            Ok(text) => text.to_string(),
            // Not UTF-8: the one-byte letters many banks in Europe still
            // write their files in (Latin-1, with the euro sign Windows
            // puts at 0x80).
            Err(_) => bytes
                .iter()
                .map(|b| if *b == 0x80 { '€' } else { *b as char })
                .collect(),
        },
    }
}

/// Splits text into rows of cells. Quotes may hold the separator, line
/// breaks and doubled quotes; a quote in the middle of a bare cell is kept
/// as it is.
pub fn cells(text: &str, separator: char) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    cell.push('"');
                }
                '"' => quoted = false,
                _ => cell.push(c),
            }
        } else if c == '"' && cell.trim().is_empty() {
            cell.clear();
            quoted = true;
        } else if c == separator {
            row.push(std::mem::take(&mut cell));
        } else if c == '\n' || c == '\r' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            row.push(std::mem::take(&mut cell));
            rows.push(std::mem::take(&mut row));
        } else {
            cell.push(c);
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    for row in &mut rows {
        for cell in row.iter_mut() {
            *cell = cell.trim().to_string();
        }
        // A separator at the end of every line leaves an empty last cell.
        while row.last().is_some_and(String::is_empty) {
            row.pop();
        }
    }
    rows
}

/// The separator the file uses: the one that cuts the most lines into the
/// same number of cells, more than one.
pub fn separator(text: &str) -> char {
    let sample: String = text.lines().take(60).collect::<Vec<_>>().join("\n");
    let score = |separator: char| {
        let widths: Vec<usize> = cells(&sample, separator)
            .iter()
            .map(Vec::len)
            .filter(|w| *w > 1)
            .collect();
        let most = widths
            .iter()
            .map(|w| widths.iter().filter(|x| *x == w).count())
            .max()
            .unwrap_or(0);
        // Rows that end in empty cells are of differing widths, and a
        // decimal comma in every row makes two "columns" of each: what
        // separates the cells is on most lines and gives the most cells.
        let lines = sample.lines().filter(|l| !l.trim().is_empty()).count();
        let on_most = widths.len() * 10 >= lines * 6;
        let mut sorted = widths.clone();
        sorted.sort_unstable();
        let middle = sorted.get(sorted.len() / 2).copied().unwrap_or(0);
        (
            on_most,
            middle,
            most,
            widths.iter().max().copied().unwrap_or(0),
        )
    };
    [',', ';', '\t', '|']
        .into_iter()
        .max_by_key(|s| score(*s))
        .unwrap_or(',')
}

/// A file read as rows of cells, before anything is said about its columns.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ImportTable {
    /// Every row of the file, blank ones too, so that a row's place here is
    /// its line in the file as a spreadsheet would show it.
    pub rows: Vec<Vec<String>>,
    /// The row that names the columns, as far as it can be told. Rows above
    /// it are titles and the like. `None` when the file seems to have none.
    pub header: Option<u32>,
    /// The widest row.
    pub columns: u32,
    /// The day the file says it is of, read from a line above the header
    /// ("as of ..."), `YYYY-MM-DD`.
    pub statement_date: Option<String>,
    /// Which way round the file's dates are, where it gives itself away:
    /// by a date that can only be read one way, or by a time in a title
    /// given in an American zone ("05:23 AM ET"). `None` when nothing says.
    #[serde(default)]
    #[cfg_attr(feature = "ffi", uniffi(default = None))]
    pub day_first: Option<bool>,
    /// A symbol a title above the headings begins with ("AAPL Lot Details
    /// ..."): a file of one holding's lots has no column for it.
    pub subject: Option<String>,
}

fn looks_numeric(text: &str) -> bool {
    number(text, None).is_some() || date(text, None).is_some()
}

/// The row that names the columns: the first one, among the rows as wide as
/// the table's body, whose cells are words and not figures.
pub(crate) fn header_of(rows: &[Vec<String>]) -> Option<u32> {
    let filled = |row: &Vec<String>| row.iter().filter(|c| !c.is_empty()).count();
    // How wide the body is: the commonest width among rows of two cells or more.
    let widths: Vec<usize> = rows.iter().map(filled).filter(|w| *w >= 2).collect();
    let body = widths
        .iter()
        .copied()
        .max_by_key(|w| (widths.iter().filter(|x| *x == w).count(), *w))?;
    let wide_enough = |row: &Vec<String>| filled(row) * 10 >= body * 6 && filled(row) >= 2;
    let index = rows.iter().position(wide_enough)?;
    let words = rows[index]
        .iter()
        .filter(|c| !c.is_empty())
        .all(|c| !looks_numeric(c));
    // A first row of words above rows with figures is a header. All words
    // all the way down, or figures in the first row, means there is none.
    let figures_below = rows[index + 1..]
        .iter()
        .filter(|row| wide_enough(row))
        .take(5)
        .any(|row| row.iter().any(|c| !c.is_empty() && looks_numeric(c)));
    // Headings with nothing under them (a download of a period in which
    // nothing happened, perhaps with notes after) are headings all the same.
    let nothing_below = !rows[index + 1..].iter().any(wide_enough);
    (words && (figures_below || (nothing_below && filled(&rows[index]) >= 3)))
        .then_some(index as u32)
}

/// A date written anywhere in a line of title, such as "as of 03:15 PM ET,
/// 2026/12/04" or "Positions as of Dec 4, 2026".
fn date_within(line: &str, day_first: Option<bool>) -> Option<i64> {
    let words: Vec<&str> = line
        .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
        .filter(|w| !w.is_empty())
        .collect();
    // One word (2026/12/04), then three together (Dec 4 2026, 4 Dec 2026).
    words
        .iter()
        .find_map(|w| {
            date(
                w.trim_matches(|c: char| !c.is_ascii_alphanumeric()),
                day_first,
            )
        })
        .or_else(|| {
            words
                .windows(3)
                .find_map(|three| date(&three.join(" "), day_first))
        })
}

/// Reads a file's bytes as a table.
pub fn read(bytes: &[u8]) -> ImportTable {
    let mut table = read_as_written(bytes);
    spell_out(&mut table);
    coins_out(&mut table);
    table
}

const FIAT: &[&str] = &[
    "USD", "EUR", "GBP", "CAD", "AUD", "CHF", "JPY", "SEK", "NOK", "DKK", "PLN",
];
/// Coins that stand for a dollar: a price in one is a price in dollars.
const DOLLAR_COINS: &[&str] = &["USDT", "USDC", "BUSD", "DAI", "TUSD"];
const COINS: &[&str] = &[
    "BTC", "ETH", "SOL", "ADA", "XRP", "DOGE", "LTC", "DOT", "LINK", "BCH", "XLM", "AVAX", "MATIC",
    "UNI", "ATOM", "XMR", "ETC", "ALGO", "TRX", "SHIB", "BNB",
];

/// A coin's or a currency's code as it is usually written: one exchange puts
/// an X before a coin and a Z before a currency (XXBT, XETH, ZEUR) and has
/// names of its own for two coins.
fn coin_code(code: &str) -> String {
    let code = code.trim().to_uppercase();
    let code = match code.as_str() {
        c if c.len() == 4 && (c.starts_with('X') || c.starts_with('Z')) => c[1..].to_string(),
        _ => code,
    };
    match code.as_str() {
        "XBT" => "BTC".into(),
        "XDG" => "DOGE".into(),
        _ => code,
    }
}

/// The currency a code prices in, where it is one: itself, or the dollar for
/// a coin that stands for one.
fn priced_in(code: &str) -> Option<String> {
    let code = coin_code(code);
    if FIAT.contains(&code.as_str()) {
        Some(code)
    } else if DOLLAR_COINS.contains(&code.as_str()) {
        Some("USD".into())
    } else {
        None
    }
}

/// The symbol Google Finance has a price under for a coin an exchange lists
/// as a pair ("BTC-USDT", "ETH/EUR", "XXBTZEUR", "BTCUSDT"): the coin and the
/// currency run together, BTCUSD. None for what is not such a pair, so a
/// share with a class ("BRK-B") is left alone.
pub fn coin_symbol(symbol: &str) -> Option<String> {
    let symbol = symbol.trim().to_uppercase();
    let apart: Vec<&str> = symbol.split(['-', '/', '_']).collect();
    let (coin, money) = match apart[..] {
        [coin, money] => (coin_code(coin), priced_in(money)?),
        [whole] => {
            // No mark between them: a known coin, then a currency.
            let cut = (2..whole.len().saturating_sub(2))
                .filter(|at| whole.is_char_boundary(*at))
                .find(|at| {
                    COINS.contains(&coin_code(&whole[..*at]).as_str())
                        && priced_in(&whole[*at..]).is_some()
                })?;
            (coin_code(&whole[..cut]), priced_in(&whole[cut..])?)
        }
        _ => return None,
    };
    let fits = (2..=6).contains(&coin.len())
        && coin.chars().all(|c| c.is_ascii_alphanumeric())
        && coin.chars().any(|c| c.is_ascii_alphabetic())
        && priced_in(&coin).is_none();
    fits.then(|| format!("{coin}{money}"))
}

/// Two shapes an exchange for coins writes its trades in, turned into
/// columns the reader knows (added at the end, as `spell_out` adds its own;
/// the file's own columns stay as they were):
///
/// - a ledger with a row for each side of a trade, the two joined by a
///   reference: what was paid on one row, what was got on the other. The
///   coin's row gets Symbol (the pair, "BTC-EUR"), Side, Quantity and Total
///   (the money, with what was charged on a purchase and less it on a sale);
/// - a list where "Currency" is the coin and "Amount" how much of it, with
///   the money in a "Quote Currency": Symbol and Quantity are spelled out.
fn coins_out(table: &mut ImportTable) {
    let Some(top) = table.header.map(|h| h as usize) else {
        return;
    };
    let names: Vec<String> = table.rows[top].iter().map(|c| matchable(c)).collect();
    let find = |wanted: &[&str]| names.iter().position(|n| wanted.contains(&n.as_str()));
    let any = |words: &[&str]| names.iter().any(|n| words.iter().any(|w| has_word(n, w)));
    if any(&[
        "symbol", "ticker", "pair", "isin", "quantity", "shares", "units", "vol", "size",
    ]) {
        return;
    }
    let (Some(asset), Some(amount)) = (find(&["asset", "coin", "currency"]), find(&["amount"]))
    else {
        return;
    };
    let width = table.rows.iter().map(Vec::len).max().unwrap_or(0);
    let cell = |row: &[String], at: usize| {
        row.get(at)
            .map(|c| c.trim().to_string())
            .unwrap_or_default()
    };
    // What each row gets: symbol, side, quantity, total.
    let mut added: std::collections::HashMap<usize, [String; 4]> = Default::default();
    let quote = names
        .iter()
        .position(|n| has_word(n, "quote") && has_word(n, "currency"));
    let reference = names
        .iter()
        .position(|n| n == "refid" || n == "ref id" || has_word(n, "reference") || n == "ref");
    if let Some(quote) = quote {
        for (at, row) in table.rows.iter().enumerate().skip(top + 1) {
            let (coin, money) = (coin_code(&cell(row, asset)), cell(row, quote));
            if coin.is_empty() || priced_in(&coin).is_some() {
                continue;
            }
            let symbol = match priced_in(&money) {
                Some(money) => format!("{coin}-{money}"),
                None => coin,
            };
            added.insert(at, [symbol, String::new(), String::new(), String::new()]);
        }
    } else if let Some(reference) = reference {
        let fee = find(&["fee", "fees"]);
        let mut by_ref: std::collections::BTreeMap<String, Vec<usize>> = Default::default();
        for (at, row) in table.rows.iter().enumerate().skip(top + 1) {
            let key = cell(row, reference);
            if !key.is_empty() {
                by_ref.entry(key).or_default().push(at);
            }
        }
        for rows in by_ref.values() {
            let [a, b] = rows[..] else { continue };
            let side = |at: usize| {
                let row = &table.rows[at];
                (cell(row, asset), number(&cell(row, amount), None))
            };
            let ((asset_a, Some(amount_a)), (asset_b, Some(amount_b))) = (side(a), side(b)) else {
                continue;
            };
            // One side money, the other not, one going out as the other comes in.
            let (coin_at, coin, got, money_at, money, paid) =
                match (priced_in(&asset_a), priced_in(&asset_b)) {
                    (None, Some(money)) => (a, asset_a, amount_a, b, money, amount_b),
                    (Some(money), None) => (b, asset_b, amount_b, a, money, amount_a),
                    _ => continue,
                };
            if got == 0.0 || paid == 0.0 || (got > 0.0) == (paid > 0.0) {
                continue;
            }
            let charged = fee
                .and_then(|f| number(&cell(&table.rows[money_at], f), None))
                .unwrap_or(0.0)
                .abs();
            let total = if got > 0.0 {
                paid.abs() + charged
            } else {
                paid.abs() - charged
            };
            let plain = |n: f64| {
                let text = format!("{n:.8}");
                text.trim_end_matches('0').trim_end_matches('.').to_string()
            };
            added.insert(
                coin_at,
                [
                    format!("{}-{money}", coin_code(&coin)),
                    if got > 0.0 { "Buy" } else { "Sell" }.to_string(),
                    plain(got.abs()),
                    plain(total),
                ],
            );
        }
        // A coin that came by itself (a reward, a deposit of coins) keeps
        // its own word and says how much.
        for (at, row) in table.rows.iter().enumerate().skip(top + 1) {
            let coin = cell(row, asset);
            if added.contains_key(&at) || coin.is_empty() || priced_in(&coin).is_some() {
                continue;
            }
            if by_ref
                .get(&cell(row, reference))
                .is_some_and(|rows| rows.len() == 1)
            {
                if let Some(got) = number(&cell(row, amount), None).filter(|n| *n != 0.0) {
                    let _ = got;
                    added.insert(
                        at,
                        [
                            coin_code(&coin),
                            String::new(),
                            cell(row, amount),
                            String::new(),
                        ],
                    );
                }
            }
        }
    }
    if added.is_empty() {
        return;
    }
    // The ledger's own "type" and "amount" are of a row, not of a trade:
    // they give way to the columns spelled out, under other headings. In a
    // list with a quote currency the amount is the quantity, and is headed so.
    let ledger = quote.is_none();
    let kind = find(&["type"]);
    for (at, row) in table.rows.iter_mut().enumerate() {
        row.resize(width, String::new());
        if at < top {
            continue;
        }
        if at == top {
            if ledger {
                row[amount] = "Change".into();
                if let Some(kind) = kind {
                    row[kind] = "Entry".into();
                }
                row.extend(["Symbol", "Action", "Quantity", "Amount"].map(String::from));
            } else {
                row[amount] = "Quantity".into();
                row.push("Symbol".into());
            }
            continue;
        }
        let [symbol, side, quantity, total] = added.remove(&at).unwrap_or_default();
        row.push(symbol);
        if ledger {
            // What is no trade keeps the ledger's own word for it.
            let said = kind.map(|k| row[k].trim().to_string()).unwrap_or_default();
            row.push(if side.is_empty() { said } else { side });
            row.push(quantity);
            row.push(total);
        }
    }
    table.columns = table.rows.iter().map(Vec::len).max().unwrap_or(0) as u32;
}

/// A trade written as a sentence in one cell ("Buy 10 @ 35.50 EUR", "Koop
/// 1 @ 1,21 USD", "Achat 5 SOME COMPANY@12,30 EUR (FR0000000000)", "OPEN
/// BUY 34/42.5 @ 11.74"): what it did, how many and at what price. The
/// figures are given back as the file wrote them.
fn deal(text: &str) -> Option<(&'static str, String, String)> {
    let (before, after) = text.rsplit_once('@')?;
    let figure = |t: &str| {
        !t.is_empty()
            && t.chars().any(|c| c.is_ascii_digit())
            && t.chars()
                .all(|c| c.is_ascii_digit() || c == '.' || c == ',' || c == '-')
    };
    let price = after.split_whitespace().next().filter(|t| figure(t))?;
    let words: Vec<&str> = before.split_whitespace().collect();
    // "34/42.5658": so many of an order of so many.
    let at = words
        .iter()
        .position(|w| figure(w.split('/').next().unwrap_or("")))?;
    let quantity = words[at].split('/').next()?;
    let verb = folded(&words[..at].join(" "));
    // The last word says it ("PRODUCT CHANGE : Buy"); closing a purchase is
    // a sale.
    let said = verb.split([' ', ':']).rfind(|w| !w.is_empty())?;
    let action = if verb.contains("close") {
        "Sell"
    } else {
        match reads_as(said) {
            Some(ImportAction::Buy) => "Buy",
            Some(ImportAction::Sell) => "Sell",
            _ => return None,
        }
    };
    Some((action, quantity.to_string(), price.to_string()))
}

/// Makes a table say in columns what it says another way:
/// - a heading left empty beside a column of currencies ("Change", then
///   nothing, in a file that writes "EUR" and the amount in two cells) is
///   the amount, and the one before it its currency;
/// - where no column has the quantity and the rows write each trade as a
///   sentence, three columns are added for what it did, how many and at
///   what price, so that the file reads like any other and the user sees
///   what was made of it.
fn spell_out(table: &mut ImportTable) {
    let Some(top) = table.header.map(|h| h as usize) else {
        return;
    };
    let width = table.rows[top].len();
    for at in 1..width {
        if !table.rows[top][at].trim().is_empty() || table.rows[top][at - 1].trim().is_empty() {
            continue;
        }
        let code = |c: &str| c.len() == 3 && c.chars().all(|c| c.is_ascii_uppercase());
        let mut codes = 0;
        let mut figures = 0;
        for row in table.rows.iter().skip(top + 1) {
            let (Some(before), Some(here)) = (row.get(at - 1), row.get(at)) else {
                continue;
            };
            if code(before.trim()) && number(here, None).is_some() {
                codes += 1;
            } else if !before.trim().is_empty() && !code(before.trim()) {
                figures += 1;
            }
        }
        if codes > 0 && figures == 0 {
            let name = table.rows[top][at - 1].trim().to_string();
            table.rows[top][at] = name.clone();
            table.rows[top][at - 1] = format!("{name} currency");
            continue;
        }
        // The other way round: the figure under the heading, its currency
        // in the cell after.
        let after = table
            .rows
            .iter()
            .skip(top + 1)
            .filter_map(|row| row.get(at))
            .filter(|c| !c.trim().is_empty());
        if after.clone().count() > 0 && after.clone().all(|c| code(c.trim())) {
            let name = table.rows[top][at - 1].trim().to_string();
            table.rows[top][at] = format!("{name} currency");
        }
    }
    let names: Vec<String> = table.rows[top].iter().map(|c| matchable(c)).collect();
    let has = |words: &[&str]| names.iter().any(|n| words.iter().any(|w| has_word(n, w)));
    if has(ImportField::Quantity.names()) {
        return;
    }
    let told = (0..width).find(|column| {
        table
            .rows
            .iter()
            .skip(top + 1)
            .any(|row| row.get(*column).is_some_and(|c| deal(c).is_some()))
    });
    let Some(column) = told else {
        return;
    };
    // A column that says the kind of row ("Trade", "Dividend") is kept in
    // what each row did, beside the sentence.
    let kind = names
        .iter()
        .position(|n| ["type", "transaction type"].contains(&n.trim()))
        .filter(|k| *k != column);
    let priced = has(&["price"]);
    for (at, row) in table.rows.iter_mut().enumerate() {
        row.resize(width, String::new());
        if at < top {
            continue;
        }
        if at == top {
            row.push("Action".into());
            row.push("Quantity".into());
            if !priced {
                row.push("Price".into());
            }
            continue;
        }
        if row.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        let text = row[column].trim().to_string();
        let (action, quantity, price) = match deal(&text) {
            Some((action, quantity, price)) => (action.to_string(), quantity, price),
            None => {
                let of_kind = kind.map(|k| row[k].trim().to_string()).unwrap_or_default();
                (
                    format!("{of_kind} {text}").trim().to_string(),
                    String::new(),
                    String::new(),
                )
            }
        };
        row.push(action);
        row.push(quantity);
        if !priced {
            row.push(price);
        }
    }
    table.columns = table.rows.iter().map(Vec::len).max().unwrap_or(0) as u32;
}

fn read_as_written(bytes: &[u8]) -> ImportTable {
    let text = decode(bytes);
    let mut rows = cells(&text, separator(&text));
    let header = header_of(&rows);
    // Notes under the table (an empty line, then lines of a cell or two:
    // footnotes, a disclaimer) are no rows of it, and are not shown or
    // listed as left out.
    if let Some(top) = header {
        let filled = |row: &Vec<String>| row.iter().filter(|c| !c.trim().is_empty()).count();
        let wide = (filled(&rows[top as usize]) * 4).div_ceil(10).max(3);
        let cut = (top as usize + 1..rows.len())
            .find(|at| filled(&rows[*at]) == 0 && rows[*at..].iter().all(|row| filled(row) < wide));
        if let Some(cut) = cut {
            rows.truncate(cut);
        }
    }
    let above = &rows[..header.map_or(rows.len().min(8), |h| h as usize)];
    // A title's 12/04/2026 is read the way the file's own dates go, where
    // any of them says which way that is.
    let every: Vec<&str> = rows.iter().flatten().map(String::as_str).collect();
    // One lot bought on 03/07/2025 says nothing of which is the month. A
    // time in a title given in an American zone does: month first.
    let american = above.iter().flatten().any(|cell| {
        cell.split(|c: char| !c.is_ascii_alphanumeric())
            .any(|word| {
                [
                    "ET", "EST", "EDT", "CT", "CST", "CDT", "MT", "MST", "MDT", "PT", "PST", "PDT",
                ]
                .contains(&word)
            })
    });
    let order = day_first(&every).or(american.then_some(false));
    let statement_date = above
        .iter()
        .filter_map(|row| date_within(&row.join(" "), order))
        .next_back()
        .map(dates::iso);
    ImportTable {
        columns: rows.iter().map(Vec::len).max().unwrap_or(0) as u32,
        header,
        day_first: order,
        statement_date,
        subject: above
            .iter()
            .find(|row| row.iter().any(|c| !c.is_empty()))
            .and_then(|row| row.iter().find(|c| !c.is_empty()))
            .and_then(|title| title.split_whitespace().next())
            // A symbol, or the nine characters a bond goes by (912828ZZ9):
            // capitals and figures, with a capital among them.
            .filter(|word| {
                word.len() <= 12
                    && word.chars().any(|c| c.is_ascii_uppercase())
                    && word
                        .chars()
                        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || ".-".contains(c))
                    && ![
                        "LOT",
                        "LOTS",
                        "POSITIONS",
                        "ACCOUNT",
                        "HOLDINGS",
                        "PORTFOLIO",
                    ]
                    .contains(word)
            })
            .map(str::to_string),
        rows,
    }
}

// MARK: Figures and dates as files write them

/// A figure as banks write them: `$1,234.56`, `(123.45)` for a negative,
/// `1.234,56`, `12.5%`, `1,234.56 CR`. `None` for an empty cell, `--`, `N/A`
/// and anything that is not a figure. `decimal_comma` says which of `.` and
/// `,` is the decimal mark; `None` tells from the figure itself.
pub fn number(text: &str, decimal_comma: Option<bool>) -> Option<f64> {
    let mut body = text.trim().to_string();
    let lower = body.to_lowercase();
    if body.is_empty() || ["--", "-", "n/a", "na", "null", "none"].contains(&lower.as_str()) {
        return None;
    }
    let mut negative = false;
    if body.starts_with('(') && body.ends_with(')') {
        negative = true;
        body = body[1..body.len() - 1].to_string();
    }
    for (suffix, minus) in [("dr", true), ("cr", false), ("db", true)] {
        if lower.ends_with(suffix) && body.len() > 2 {
            let cut = body.len() - 2;
            if body[..cut]
                .trim_end()
                .ends_with(|c: char| c.is_ascii_digit())
            {
                negative ^= minus;
                body = body[..cut].to_string();
            }
        }
    }
    // Figures may be in several pieces (1 234,50) and stand beside a short
    // word (USD 7,200.00). A piece that mixes letters and figures (AB12), or
    // a longer word, makes it no figure.
    let mut digits = String::new();
    for piece in body.split_whitespace() {
        if piece.chars().all(char::is_alphabetic) {
            if piece.chars().count() > 3 {
                return None;
            }
            continue;
        }
        // A unit run on to the figure (0.5BTC, 15000USDT) is left off.
        let unit = piece
            .chars()
            .rev()
            .take_while(|c| c.is_ascii_uppercase())
            .count();
        let piece = if (2..=5).contains(&unit)
            && piece.len() > unit
            && piece[..piece.len() - unit].ends_with(|c: char| c.is_ascii_digit())
        {
            &piece[..piece.len() - unit]
        } else {
            piece
        };
        for c in piece.chars() {
            match c {
                '0'..='9' | '.' | ',' => digits.push(c),
                '-' | '−' => negative = !negative,
                '+' | '%' | '\'' | '_' => {}
                c if "$€£¥₹₪₩₺₽".contains(c) => {}
                _ => return None,
            }
        }
    }
    if !digits.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let (dots, commas) = (digits.matches('.').count(), digits.matches(',').count());
    let comma_is_decimal = decimal_comma.unwrap_or_else(|| {
        match (dots, commas) {
            // Both: the one that comes last is the decimal mark.
            (1.., 1..) => digits.rfind(',') > digits.rfind('.'),
            // One comma not followed by exactly three digits: 12,5.
            (0, 1) => digits.len() - digits.rfind(',').unwrap_or(0) - 1 != 3,
            _ => false,
        }
    });
    let plain: String = if comma_is_decimal {
        digits.replace('.', "").replace(',', ".")
    } else {
        digits.replace(',', "")
    };
    let value: f64 = plain.parse().ok()?;
    Some(if negative { -value } else { value })
}

const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

fn day_of(year: i64, month: i64, day: i64) -> Option<i64> {
    let year = if year < 100 { 2000 + year } else { year };
    if !(1900..=2200).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let serial = dates::serial_from_ymd(year, month, day);
    // The thirty-first of a short month is no date.
    (dates::ymd(serial) == (year, month, day)).then_some(serial)
}

/// A date as files write them, as a date serial: `2026-11-19`, `2026/11/19`,
/// `11/19/2026`, `19.11.2026`, `19 Nov 2026`, `Nov 19, 2026`, `19-Nov-26`,
/// each with or without a time or other words after it. For `03/04/2026`
/// `day_first` decides; `None` reads it only when it can be only one of the
/// two.
pub fn date(text: &str, day_first: Option<bool>) -> Option<i64> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let lower = text.to_lowercase();
    let month_named = |word: &str| {
        MONTHS
            .iter()
            .position(|m| word.starts_with(m) && word.len() >= 3)
    };
    let parts: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|p| !p.is_empty())
        .collect();
    if parts.len() < 3 {
        // 20261119
        let only = parts.first()?;
        if parts.len() == 1 && only.len() == 8 && only.bytes().all(|b| b.is_ascii_digit()) {
            let n: i64 = only.parse().ok()?;
            return day_of(n / 10_000, n / 100 % 100, n % 100);
        }
        return None;
    }
    let figure = |part: &str| -> Option<i64> {
        // "19th", and "19t15" of a date with its time run on.
        let digits: String = part.chars().take_while(char::is_ascii_digit).collect();
        (!digits.is_empty() && digits.len() <= 4)
            .then(|| digits.parse().ok())
            .flatten()
    };
    let (a, b, c) = (parts[0], parts[1], parts[2]);
    // A month by name: 19 Nov 2026, Nov 19 2026.
    if let Some(month) = month_named(b) {
        return day_of(figure(c)?, month as i64 + 1, figure(a)?);
    }
    if let Some(month) = month_named(a) {
        return day_of(figure(c)?, month as i64 + 1, figure(b)?);
    }
    let (x, y, z) = (figure(a)?, figure(b)?, figure(c)?);
    // The year first.
    if a.len() == 4 {
        return day_of(x, y, z);
    }
    // Only as figures separated by marks, never three loose words of figures.
    if !text.contains(['/', '-', '.']) {
        return None;
    }
    // Written with dots (12.04.2026), the day comes first wherever that is
    // done.
    let dotted = text
        .split_whitespace()
        .next()
        .is_some_and(|d| d.matches('.').count() == 2 && !d.contains(['/', '-']));
    match day_first.or(dotted.then_some(true)) {
        Some(true) => day_of(z, y, x),
        Some(false) => day_of(z, x, y),
        None => match (x > 12, y > 12) {
            (true, false) => day_of(z, y, x),
            (false, true) => day_of(z, x, y),
            _ => None,
        },
    }
}

/// Whether a column's dates put the day first, when its cells can tell:
/// `Some(true)` if any has a first figure over twelve, `Some(false)` if any
/// has a second one over twelve, `None` if none settles it or the cells are
/// not of that kind.
pub fn day_first(cells: &[&str]) -> Option<bool> {
    let (mut day, mut month) = (false, false);
    for cell in cells {
        // Only what is written as a date: three figures with marks between,
        // the last a year. A price or a quantity (18.00, 25.5) is no date,
        // and was once taken for one, which turned 1/2/2025 into February.
        let first = cell.split_whitespace().next().unwrap_or("");
        let parts: Vec<&str> = first.split(['/', '-', '.']).collect();
        let [a, b, c] = parts[..] else { continue };
        let digits = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
        if !digits(a) || !digits(b) || !digits(c) || a.len() > 2 || b.len() > 2 {
            continue;
        }
        if c.len() != 4 && c.len() != 2 {
            continue;
        }
        let (Ok(x), Ok(y)) = (a.parse::<i64>(), b.parse::<i64>()) else {
            continue;
        };
        if x == 0 || y == 0 || x > 31 || y > 31 {
            continue;
        }
        if x > 12 && y <= 12 {
            day = true;
        } else if y > 12 && x <= 12 {
            month = true;
        }
    }
    // Dates that say both are no answer.
    match (day, month) {
        (true, false) => Some(true),
        (false, true) => Some(false),
        _ => None,
    }
}

// MARK: Which column is what

/// What a file is a list of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum ImportKind {
    /// What an account holds: a row for each holding, or each lot of one.
    Holdings,
    /// A bank's transactions with a running balance.
    Balance,
    /// What was bought and sold, a row to each: a broker's transactions, or
    /// its trades. The lots still held are worked out from it.
    Activity,
}

/// What a column of the file holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum ImportField {
    Symbol,
    Name,
    Quantity,
    /// What the whole row cost.
    Cost,
    /// What one unit cost.
    UnitCost,
    PurchaseDate,
    /// What one unit is worth.
    Price,
    /// What the whole row is worth.
    Value,
    Currency,
    AssetType,
    Note,
    /// A balance file: the day of the row.
    Date,
    /// A balance file: the balance after the row.
    Balance,
    /// Transactions: what the row did, in the broker's words (Buy, Sold).
    Action,
    /// Transactions: the money of the row, a purchase's cost or a sale's proceeds.
    Amount,
    /// Transactions: what was charged for the row.
    Fees,
}

impl ImportField {
    /// The fields a file of this kind can have, in the order they are offered.
    pub fn of(kind: ImportKind) -> Vec<ImportField> {
        use ImportField::*;
        match kind {
            ImportKind::Holdings => vec![
                Symbol,
                Name,
                Quantity,
                Cost,
                UnitCost,
                PurchaseDate,
                Price,
                Value,
                Currency,
                AssetType,
                Note,
            ],
            ImportKind::Balance => vec![Date, Balance],
            ImportKind::Activity => vec![
                Date, Action, Symbol, Name, Quantity, Price, Amount, Cost, Fees, Currency,
                AssetType,
            ],
        }
    }

    /// The words a column's heading is recognised by, most telling first.
    fn names(self) -> &'static [&'static str] {
        use ImportField::*;
        match self {
            Symbol => &[
                "symbol",
                "ticker",
                "isin",
                "cusip",
                "security id",
                "code",
                "identifier",
                "asset id",
                "wkn",
                "asset",
                "coin",
                "pair",
                "market",
            ],
            Name => &[
                // A name said to be the security's comes before a
                // description, which may be of the transaction.
                "security name",
                "product",
                "symbol description",
                "asset name",
                "investment name",
                "fund name",
                "holding name",
                "description",
                "name",
                "security",
                "investment",
                "instrument",
                "asset",
                "holdingname",
                "title",
            ],
            Quantity => &[
                "quantity",
                "qty",
                "no. of shares",
                "shares",
                "units",
                "nominal",
                "executed",
                "vol",
                "size",
            ],
            Cost => &[
                "cost basis total",
                "total cost",
                "cost basis",
                "book value",
                "book cost",
                "amount invested",
                "cost",
                "basis",
            ],
            UnitCost => &[
                "cost price",
                "average cost",
                "avg cost",
                "cost per share",
                "cost/share",
                "unit cost",
                "average price",
                "avg price",
                "purchase price",
            ],
            PurchaseDate => &[
                "date acquired",
                "acquired",
                "open date",
                "purchase date",
                "trade date",
                "date opened",
                "opened",
            ],
            Price => &[
                "last price",
                "current price",
                "close price",
                "closing price",
                "market price",
                "price",
                "close",
                "quote",
                "nav",
                "unit cost",
            ],
            Value => &[
                "market value",
                "mkt val",
                "current value",
                "total value",
                "value",
                "ending value",
            ],
            Currency => &["currency", "ccy"],
            AssetType => &[
                "security type",
                "asset class",
                "asset type",
                "type",
                "category",
            ],
            Note => &["note", "notes", "memo", "comment"],
            Date => &[
                "date/time",
                "trade date",
                "run date",
                "activity date",
                "posting date",
                "post date",
                "transaction date",
                "datetime",
                "timestamp",
                "date",
                "created at",
                "time",
                "settle date",
                "settlement date",
                "value date",
            ],
            Balance => &["running balance", "running bal", "balance", "bal"],
            Action => &[
                "action",
                "transaction type",
                "activity type",
                "buy/sell",
                "buy / sell",
                "side",
                "activity",
                "type",
                "transaction",
            ],
            Amount => &[
                "transaction amount",
                "net amount",
                "total amount",
                "amount",
                "proceeds",
                "trade money",
                "total trade value",
                "gross amount",
                "total",
                "funds",
                "change",
                "value",
            ],
            Fees => &[
                "comm/fee",
                "fees & comm",
                "commission",
                "fees",
                "fee",
                "brokerage",
                "charges",
                "costs",
            ],
        }
    }
}

/// One column put to use.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ColumnUse {
    /// Counted from nothing.
    pub column: u32,
    pub field: ImportField,
}

/// How a file is to be read. This is what is kept for the next file of the
/// same shape, so it says nothing of what any file held: only where things
/// are.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ImportMapping {
    pub kind: ImportKind,
    /// The row that names the columns. `None` when the file has none, and
    /// every row is taken for data.
    pub header: Option<u32>,
    pub columns: Vec<ColumnUse>,
    /// For dates written as two figures and a year. `None` reads them only
    /// where a file leaves no doubt.
    pub day_first: Option<bool>,
    /// `Some(true)` when `1.234,56` is how the file writes figures.
    pub decimal_comma: Option<bool>,
    /// The currency of everything in the file, when it has no column for it.
    pub currency: Option<String>,
    /// The headings of the file this was made for, as they were. A file with
    /// the same headings is read the same way without asking.
    pub headings: Vec<String>,
    /// For a file that is all one holding's lots and has no column for what
    /// it is: its symbol, or its name. Said for each file, never kept.
    #[serde(default)]
    #[cfg_attr(feature = "ffi", uniffi(default = None))]
    pub subject: Option<String>,
    /// What the user has said a transaction's word means, where the app did
    /// not know it or had it wrong. Kept with the setup.
    #[serde(default)]
    #[cfg_attr(feature = "ffi", uniffi(default = []))]
    pub actions: Vec<ActionSaid>,
    /// The symbol the user has given for something the file names another
    /// way, or not by a symbol at all. Kept with the setup.
    #[serde(default)]
    #[cfg_attr(feature = "ffi", uniffi(default = []))]
    pub aliases: Vec<Alias>,
}

/// What a row of transactions did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum ImportAction {
    Buy,
    Sell,
    /// Shares in with no money for them: a transfer, an exchange into this.
    MovedIn,
    MovedOut,
    /// A dividend, interest: money paid by the holding.
    Income,
    /// Nothing the app keeps.
    Ignore,
}

/// One word of a file's transactions and what the user says it means.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ActionSaid {
    /// As `action_word` writes it.
    pub word: String,
    pub means: ImportAction,
}

/// What a file calls something, and the symbol it is to go by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Alias {
    /// The file's symbol or name for it, as `normalize_key` writes it.
    pub from: String,
    pub to: String,
}

/// A transaction's word for what it did, as it is known by: in small
/// letters, without the numbers some files put before it ("1234
/// Contribution ACH" and "5678 Contribution ACH" are one word).
pub fn action_word(text: &str) -> String {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !w.bytes().all(|b| b.is_ascii_digit()))
        .collect::<Vec<_>>()
        .join(" ")
}

/// What the app takes a transaction's word for, by the words in it. `None`
/// where it knows none of them. Shares moved are `MovedIn` here whichever
/// way: the row's quantity, or the word Out, says which.
fn reads_as(action: &str) -> Option<ImportAction> {
    let action = folded(action);
    let says = |words: &[&str]| words.iter().any(|w| action.contains(w));
    let word = |wanted: &[&str]| {
        action
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| wanted.contains(&w))
    };
    // A column that says it with one letter (B and S; A and V for acquisto
    // and vendita, achat and vente; K and V for Kauf and Verkauf).
    match action.trim() {
        "b" | "a" | "k" => return Some(ImportAction::Buy),
        "s" | "v" => return Some(ImportAction::Sell),
        _ => {}
    }
    // Sales before purchases: "verkoop" has "koop" in it, "verkauf" "kauf".
    if says(&[
        "sell",
        "sold",
        "sale",
        "redeem",
        "redemption",
        "withdrawal",
        "position closed",
        "close position",
        "verkoop",
        "verkauf",
        "vendita",
    ]) || word(&["vente", "venta", "venda", "vende", "salj", "salt"])
    {
        Some(ImportAction::Sell)
    } else if says(&[
        "buy",
        "bought",
        "purchase",
        "reinvest",
        "acquire",
        "contribution",
        "open position",
        "aankoop",
        "acquisto",
        "savings plan",
        "sparplan",
        // Coins received for holding or lending others: got on that day.
        "staking",
        "reward",
        "airdrop",
    ]) || word(&["koop", "kauf", "achat", "compra", "kop", "kopt"])
    {
        Some(ImportAction::Buy)
    } else if says(&[
        "journal",
        "transfer",
        "name change",
        "deliver",
        "receiv",
        "exchange",
        "conversion",
        "split",
        "lieferung",
        "umbuchung",
    ]) || word(&["send", "sent"])
    {
        Some(ImportAction::MovedIn)
    } else if says(&[
        "dividend",
        "distribution",
        "interest",
        "coupon",
        "cap gain",
        "capital gain",
        "tax",
        "withh",
        "utdelning",
        "provento",
        "zinsen",
        "interes",
        "interet",
        "kallskatt",
        "belasting",
        "steuer",
    ]) || word(&["div", "divs", "dist", "rente", "ranta", "cedola"])
    {
        Some(ImportAction::Income)
    } else {
        None
    }
}

/// What a row did, where the word in its column for that says nothing
/// ("ORDER", "Trade") and another cell of the row is just "Buy" or "Sell".
fn side_of(row: &[String]) -> Option<ImportAction> {
    row.iter()
        .find_map(|cell| match cell.trim().to_lowercase().as_str() {
            "buy" | "bought" => Some(ImportAction::Buy),
            "sell" | "sold" => Some(ImportAction::Sell),
            _ => None,
        })
}

/// One of the words a file's transactions use, for the user to be asked
/// about or to put right.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ActionFound {
    /// As `action_word` writes it.
    pub word: String,
    /// As the file writes it, the first time.
    pub shown: String,
    pub rows: u32,
    /// What it is taken for: as the user said, else as the app reads it.
    /// `None` where neither: its rows are left out until it is said.
    pub means: Option<ImportAction>,
    /// Whether the user said so.
    pub said: bool,
    /// One of its rows, to know it by: its day, what it is of and how much.
    #[serde(default)]
    #[cfg_attr(feature = "ffi", uniffi(default = ""))]
    pub example: String,
}

/// The words a table of transactions uses on the rows that move shares
/// (those with a quantity), most rows first. The ones with `means` of
/// `None` are what the user is asked about.
pub fn actions(table: &ImportTable, mapping: &ImportMapping) -> Vec<ActionFound> {
    let (Some(action), Some(quantity)) = (
        mapping.column(ImportField::Action),
        mapping.column(ImportField::Quantity),
    ) else {
        return Vec::new();
    };
    if mapping.kind != ImportKind::Activity {
        return Vec::new();
    }
    let cell = |row: &Vec<String>, field: ImportField| -> String {
        mapping
            .column(field)
            .and_then(|c| row.get(c))
            .map(|c| c.trim().to_string())
            .unwrap_or_default()
    };
    // Money moving in or out of the account's cash (a sweep, a deposit, a
    // money market fund at a price of one) changes no lot worth keeping:
    // a word found only on such rows is nothing to ask about.
    let of_cash = |row: &Vec<String>| {
        let words = format!(
            "{} {} {}",
            cell(row, ImportField::Name),
            cell(row, ImportField::AssetType),
            cell(row, ImportField::Symbol)
        )
        .to_lowercase();
        // Nothing named: no symbol where the file has symbols, else no name.
        let unnamed = if mapping.column(ImportField::Symbol).is_some() {
            cell(row, ImportField::Symbol).is_empty()
        } else {
            cell(row, ImportField::Name).is_empty()
        };
        unnamed
            || number(&cell(row, ImportField::Price), mapping.decimal_comma)
                .is_some_and(|p| (p - 1.0).abs() < 1e-9)
            || ["sweep", "cash", "money market", "deposit"]
                .iter()
                .any(|w| words.contains(w))
    };
    let mut out: Vec<ActionFound> = Vec::new();
    let mut not_cash: std::collections::HashSet<String> = Default::default();
    for (_, row) in data_rows(table, mapping.header) {
        let text = row.get(action).map(|c| c.trim()).unwrap_or("");
        let moves = row
            .get(quantity)
            .and_then(|c| number(c, mapping.decimal_comma))
            .is_some_and(|q| q != 0.0);
        let word = action_word(text);
        if word.is_empty() || !moves {
            continue;
        }
        if !of_cash(row) {
            not_cash.insert(word.clone());
        }
        // A word that says nothing by itself ("ORDER") on a row that says
        // Buy or Sell in another cell is read row by row: nothing to ask.
        if mapping.said(text).is_none() && reads_as(text).is_none() && side_of(row).is_some() {
            continue;
        }
        match out.iter_mut().find(|f| f.word == word) {
            Some(found) => found.rows += 1,
            None => {
                let said = mapping.said(text);
                let example = [
                    cell(row, ImportField::Date),
                    cell(row, ImportField::Name),
                    cell(row, ImportField::Symbol),
                    cell(row, ImportField::Quantity),
                ]
                .into_iter()
                .filter(|c| !c.is_empty())
                .collect::<Vec<_>>()
                .join("  ");
                out.push(ActionFound {
                    shown: text.to_string(),
                    rows: 1,
                    means: said.or_else(|| reads_as(text)),
                    said: said.is_some(),
                    example,
                    word,
                })
            }
        }
    }
    for found in &mut out {
        if found.means.is_none() && !not_cash.contains(&found.word) {
            found.means = Some(ImportAction::Ignore);
        }
    }
    out.sort_by_key(|found| std::cmp::Reverse(found.rows));
    out
}

impl ImportMapping {
    /// What the user has said this word of a transaction means.
    pub fn said(&self, action: &str) -> Option<ImportAction> {
        let word = action_word(action);
        self.actions
            .iter()
            .find(|a| a.word == word)
            .map(|a| a.means)
    }

    /// The symbol the user has given for what the file calls `symbol`, or
    /// names `name`.
    pub fn renamed(&self, symbol: &str, name: &str) -> Option<String> {
        let (symbol, name) = (normalize_key(symbol), normalize_key(name));
        self.aliases
            .iter()
            .find(|a| {
                let from = normalize_key(&a.from);
                !from.is_empty() && (from == symbol || from == name)
            })
            .map(|a| normalize_key(&a.to))
            .filter(|to| !to.is_empty())
    }

    pub fn column(&self, field: ImportField) -> Option<usize> {
        self.columns
            .iter()
            .find(|c| c.field == field)
            .map(|c| c.column as usize)
    }

    /// What still has to be said before the file can be read, in words for
    /// the user. Empty when it can.
    pub fn missing(&self) -> Vec<String> {
        let has = |field| self.column(field).is_some();
        let mut out = Vec::new();
        match self.kind {
            ImportKind::Holdings => {
                let one = self
                    .subject
                    .as_deref()
                    .is_some_and(|s| !s.trim().is_empty());
                if !has(ImportField::Symbol) && !has(ImportField::Name) && !one {
                    out.push(
                        "Say which column has the symbol or the name, or which one holding the whole file is of."
                            .to_string(),
                    );
                }
                if !has(ImportField::Quantity) && !has(ImportField::Value) {
                    out.push("Say which column has the quantity, or the value.".to_string());
                }
            }
            ImportKind::Balance => {
                if !has(ImportField::Balance) {
                    out.push("Say which column has the balance.".to_string());
                }
            }
            ImportKind::Activity => {
                let one = self
                    .subject
                    .as_deref()
                    .is_some_and(|s| !s.trim().is_empty());
                if !has(ImportField::Symbol) && !has(ImportField::Name) && !one {
                    out.push("Say which column has the symbol, or the name.".to_string());
                }
                // A list of what was paid and nothing else needs no quantity.
                let payments_only = has(ImportField::Action) && has(ImportField::Amount);
                if !has(ImportField::Quantity) && !payments_only {
                    out.push("Say which column has the quantity.".to_string());
                }
                if !has(ImportField::Date) {
                    out.push("Say which column has the date.".to_string());
                }
            }
        }
        out
    }
}

/// A mapping kept for an account.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ImportSetup {
    /// The account's name, as it was when the setup was kept.
    pub account: String,
    pub mapping: ImportMapping,
}

/// The Settings row the setups are kept in, as one piece of JSON.
pub const SETTING: &str = "import_setups";

/// The setups a Settings cell holds. Text that cannot be read, such as one
/// written by a later version, is as good as none.
pub fn setups_from(text: &str) -> Vec<ImportSetup> {
    serde_json::from_str(text).unwrap_or_default()
}

/// The setups with one more: it takes the place of the one for the same
/// account and a file of the same headings (an account may have one for
/// its positions and another for the lots of one of them). The newest come last; no more than
/// forty are kept.
pub fn with_setup(kept: &[ImportSetup], setup: &ImportSetup) -> Vec<ImportSetup> {
    let mut out: Vec<ImportSetup> = kept
        .iter()
        .filter(|s| {
            !(s.account.trim().eq_ignore_ascii_case(setup.account.trim())
                && s.mapping.kind == setup.mapping.kind
                && s.mapping.headings == setup.mapping.headings)
        })
        .cloned()
        .collect();
    let mut kept = setup.clone();
    kept.mapping.subject = None;
    out.push(kept);
    let extra = out.len().saturating_sub(40);
    out.drain(..extra);
    out
}

/// The setup to read a table with, if one was kept that fits: the one for
/// this account when the file has the same headings, else one for another
/// account whose file had them (two accounts at one bank).
pub fn setup_for(
    kept: &[ImportSetup],
    account: &str,
    table: &ImportTable,
) -> Option<ImportMapping> {
    let fits = |setup: &&ImportSetup| {
        let m = &setup.mapping;
        match m.header {
            Some(_) => table.header.is_some() && headings(table, table.header) == m.headings,
            // Kept for a file without headings: all there is to go by is its width.
            None => table.header.is_none(),
        }
    };
    let own = |setup: &&ImportSetup| setup.account.trim().eq_ignore_ascii_case(account.trim());
    kept.iter()
        .rev()
        .filter(fits)
        .find(own)
        .or_else(|| kept.iter().rev().find(fits))
        .map(|setup| {
            // The headings are where they are in this file, which may have
            // one title line more or fewer than the last.
            let mut mapping = setup.mapping.clone();
            mapping.header = table.header;
            let said = |field| mapping.column(field).is_some();
            if !said(ImportField::Symbol) && !said(ImportField::Name) {
                mapping.subject = table.subject.clone();
            }
            // Kept as "told from the file": this file may tell.
            mapping.day_first = mapping.day_first.or(table.day_first);
            mapping
        })
}

/// The headings of a table, lowered and squeezed, for telling two files of
/// the same shape.
pub fn headings(table: &ImportTable, header: Option<u32>) -> Vec<String> {
    header
        .and_then(|h| table.rows.get(h as usize))
        .map(|row| row.iter().map(|c| squeezed(c)).collect())
        .unwrap_or_default()
}

fn squeezed(text: &str) -> String {
    text.to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Words of other languages that brokers head their columns with, and what
/// they are in the words the fields are known by. Longer phrases first.
const HEADING_WORDS: &[(&str, &str)] = &[
    // Swedish
    ("typ av transaktion", "transaction type"),
    ("vardepapper/beskrivning", "description"),
    ("vardepapper", "security"),
    ("beskrivning", "description"),
    ("antal", "quantity"),
    ("belopp", "amount"),
    ("courtage", "commission"),
    ("transaktionsvaluta", "currency"),
    ("affarsdag", "trade date"),
    ("bokforingsdag", "posting date"),
    ("transaktionstyp", "transaction type"),
    ("total avgift", "fees"),
    ("depa", "account"),
    // Dutch
    ("type mutatie", "transaction type"),
    ("transactietype", "transaction type"),
    ("waarde (netto)", "net amount"),
    ("isin code", "isin"),
    ("naam", "name"),
    ("aantal", "quantity"),
    ("volume", "quantity"),
    ("koers", "price"),
    ("bedrag", "amount"),
    ("omschrijving", "description"),
    ("mutatie", "amount"),
    ("saldo", "balance"),
    ("totaal", "total"),
    ("opmerking", "description"),
    ("kosten", "fees"),
    ("waarde", "value"),
    // French
    ("date de transaction", "trade date"),
    ("date de reglement", "settlement date"),
    ("type de transaction", "transaction type"),
    ("classe d'actif", "asset class"),
    ("montant de l'operation", "amount"),
    ("commission payee", "commission"),
    ("devise du prix", "currency"),
    ("symbole", "symbol"),
    ("produit", "product"),
    ("mouvements", "amount"),
    ("solde", "balance"),
    ("quantite", "quantity"),
    ("prix", "price"),
    ("montant", "amount"),
    ("libelle", "description"),
    ("devise", "currency"),
    // Italian
    ("p.zo medio di carico", "cost per share"),
    ("prezzo medio di carico", "cost per share"),
    ("valore di carico", "cost basis"),
    ("p.zo di mercato", "price"),
    ("valore di mercato", "market value"),
    ("titolo", "security name"),
    ("strumento", "asset type"),
    ("controvalore", "amount"),
    ("commissioni", "commission"),
    ("segno", "side"),
    ("data operazione", "trade date"),
    ("data valuta", "value date"),
    ("tipo operazione", "transaction type"),
    ("importo euro", "amount"),
    ("descrizione", "description"),
    ("quantita", "quantity"),
    ("prezzo", "price"),
    ("importo", "amount"),
    ("divisa", "currency"),
    // German
    ("wertpapier", "security"),
    ("bezeichnung", "description"),
    ("beschreibung", "description"),
    ("anderung", "amount"),
    ("produkt", "product"),
    ("stuck", "quantity"),
    ("anzahl", "quantity"),
    ("preis", "price"),
    ("betrag", "amount"),
    ("wahrung", "currency"),
    ("gebuhren", "fees"),
    ("gebuhr", "fees"),
    ("kurswert", "value"),
    ("kurs", "price"),
    ("buchungstag", "date"),
    ("buchtag", "date"),
    ("buchungsinformationen", "action"),
    ("wertpapiername", "security name"),
    ("einstandskurs", "cost per share"),
    ("einstandswert", "cost basis"),
    ("bewertungskurs", "price"),
    ("kaufkurs", "cost per share"),
    ("kaufwert", "cost basis"),
    ("kaufdatum", "purchase date"),
    ("wert in eur", "market value"),
    ("menge", "quantity"),
    ("ausfuhrungskurs", "price"),
    ("ausfuhrungsdatum", "date"),
    ("orderart", "action"),
    ("gattung", "asset type"),
    ("aktuell", "price"),
    ("whg.", "currency"),
    ("art", "transaction type"),
    ("stuck/nom.", "quantity"),
    // Spanish
    ("fecha", "date"),
    ("cantidad", "quantity"),
    ("precio", "price"),
    ("importe", "amount"),
    ("moneda", "currency"),
    ("descripcion", "description"),
    ("simbolo", "symbol"),
    ("comision", "commission"),
    // Headings run together in English
    ("buying price", "cost per share"),
    // Shared
    ("datum", "date"),
    ("valuta", "currency"),
    ("typ", "type"),
    ("tipo", "type"),
];

/// Letters without their marks, in small letters: "Quantité" is "quantite".
pub(crate) fn folded(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'á' | 'â' | 'ä' | 'å' | 'ã' => 'a',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ò' | 'ó' | 'ô' | 'ö' | 'õ' | 'ø' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            '’' => '\'',
            c => c,
        })
        .collect()
}

/// A heading as it is matched: words run together taken apart
/// ("TradeDate" is "trade date"), marks off the letters, and the words of
/// other languages turned into the ones the fields are known by.
fn matchable(raw: &str) -> String {
    let mut apart = String::new();
    let mut before: Option<char> = None;
    for c in raw.trim().replace('_', " ").chars() {
        if c.is_uppercase() && before.is_some_and(|b| b.is_lowercase()) {
            apart.push(' ');
        }
        apart.push(c);
        before = Some(c);
    }
    let mut text = squeezed(&folded(&apart));
    for (theirs, ours) in HEADING_WORDS {
        if has_word(&text, theirs) {
            text = text.replacen(theirs, ours, 1);
        }
    }
    text
}

/// Whether the figures of a table are written with a comma for the decimal
/// mark: some cell can only be read so ("12,5", "1.234,56", "0,078433") and
/// none can only be read the other way ("12.5", "1,234.56").
fn decimal_comma_of(table: &ImportTable) -> Option<bool> {
    let (mut comma, mut dot) = (false, false);
    for (_, row) in data_rows(table, table.header) {
        for cell in row {
            let text: String = cell
                .trim()
                .trim_start_matches(['-', '+', '(', '$', '€', '£'])
                .trim_end_matches([')', '%'])
                .to_string();
            if text.is_empty()
                || !text
                    .chars()
                    .all(|c| c.is_ascii_digit() || c == ',' || c == '.')
            {
                continue;
            }
            // A date written with dots (15.05.2026) is no figure.
            if !text.contains(',') && text.matches('.').count() == 2 {
                let parts: Vec<&str> = text.split('.').collect();
                if parts[0].len() <= 2 && parts[1].len() <= 2 {
                    continue;
                }
            }
            let after = |mark: char| text.rfind(mark).map(|at| text.len() - at - 1);
            match (after(','), after('.')) {
                (Some(c), Some(d)) if c < d => comma = true,
                (Some(c), Some(d)) if d < c => dot = true,
                (Some(c), None) if c != 3 => comma = true,
                (None, Some(d)) if d != 3 => dot = true,
                _ => {}
            }
        }
    }
    (comma && !dot).then_some(true)
}

/// A first reading of a table: its kind, and a use for each column whose
/// heading says what it is. The user corrects it from there.
pub fn suggest(table: &ImportTable) -> ImportMapping {
    suggest_as(table, None)
}

/// As `suggest`, for a file the user has said the kind of (one given as
/// transactions is read as transactions, whatever its headings look like).
pub fn suggest_as(table: &ImportTable, said: Option<ImportKind>) -> ImportMapping {
    // The headings as a setup keeps them, and as they are matched.
    let kept_names = headings(table, table.header);
    let names: Vec<String> = table
        .header
        .and_then(|h| table.rows.get(h as usize))
        .map(|row| row.iter().map(|c| matchable(c)).collect())
        .unwrap_or_default();
    let pick = |kind: ImportKind| -> Vec<ColumnUse> {
        use ImportField::*;
        // Not the order they are offered in: a field whose words are part of
        // another's ("cost" in "cost per share", "security" in "security
        // type") waits until the other has had its pick.
        let order = match kind {
            ImportKind::Holdings => vec![
                Symbol,
                Quantity,
                UnitCost,
                Cost,
                PurchaseDate,
                Value,
                Price,
                AssetType,
                Currency,
                Note,
                Name,
            ],
            ImportKind::Balance => vec![Balance, Date],
            ImportKind::Activity => vec![
                Date, Symbol, Quantity, Action, Fees, Cost, Amount, Price, AssetType, Currency,
                Name,
            ],
        };
        let mut uses: Vec<ColumnUse> = Vec::new();
        for field in order {
            let free = |column: usize, uses: &[ColumnUse]| {
                !uses.iter().any(|u| u.column as usize == column)
            };
            // The most telling word first: the column headed by just that
            // word, else the first free column that has it ("Quantity"
            // before "Exchange Quantity").
            let found = field.names().iter().find_map(|word| {
                let exact = names
                    .iter()
                    .position(|name| name.trim() == *word)
                    .filter(|column| free(*column, &uses));
                if exact.is_some() {
                    return exact;
                }
                names
                    .iter()
                    .enumerate()
                    .find(|(column, name)| {
                        free(*column, &uses)
                            // "Type" by itself says what a row did; in "Account
                            // Type" or "Security Type" it says something else.
                            && if field == Action && ["type", "transaction"].contains(word) {
                                name.trim() == *word
                            } else if field == Name {
                                // "Instrument Currency" is no name.
                                has_word(name, word)
                                    && !["currency", "type", "id", "date", "exchange"]
                                        .iter()
                                        .any(|w| has_word(name, w))
                            } else if field == Symbol && ["asset", "coin", "market"].contains(word) {
                                name.trim() == *word
                            } else if field == Price {
                                // "Price Currency" is no price.
                                has_word(name, word)
                                    && !name.trim().ends_with("price currency")
                                    && !name.trim().starts_with("currency")
                            } else if field == Cost && kind == ImportKind::Activity {
                                // What one cost is its price, not the cost in all.
                                has_word(name, word)
                                    && !["unit", "per share", "(p)"].iter().any(|w| name.contains(w))
                            } else if field == Currency {
                                // The currency of what was charged is not the row's.
                                has_word(name, word) && !name.contains("fee")
                            } else if field == Fees {
                                // A rate is not what was charged.
                                has_word(name, word)
                                    && !["bps", "rate", "%", "currency", "inclusive"]
                                        .iter()
                                        .any(|w| name.contains(w))
                                    && !name.trim().starts_with("total")
                            } else if field == Amount && *word == "change" {
                                name.trim() == "change"
                            } else if field == Amount && *word == "value" {
                                // "Value", "Value (£)": not "Value date".
                                name.trim() == "value" || name.starts_with("value (")
                            } else if field == Date && *word == "time" {
                                // "Time" by itself, or the time of the
                                // transaction; not a zone or a settlement.
                                name.trim() == "time" || name.starts_with("transaction time")
                            } else if field == AssetType {
                                // An account's type (cash, margin) is not what a
                                // row is.
                                has_word(name, word)
                                    && !["account", "acct", "activity", "order", "transfer", "transaction"]
                                        .iter()
                                        .any(|w| has_word(name, w))
                            } else {
                                has_word(name, word)
                            }
                    })
                    .map(|(column, _)| column)
            });
            if let Some(column) = found {
                uses.push(ColumnUse {
                    column: column as u32,
                    field,
                });
            }
        }
        uses
    };
    let holdings = pick(ImportKind::Holdings);
    let balance = pick(ImportKind::Balance);
    let mut activity = pick(ImportKind::Activity);
    // No heading says what each row did: the column whose cells say Buy and
    // Sell does.
    if !activity.iter().any(|u| u.field == ImportField::Action) {
        let told = (0..names.len()).find(|column| {
            !activity.iter().any(|u| u.column as usize == *column)
                && data_rows(table, table.header).any(|(_, row)| {
                    row.get(*column).is_some_and(|c| {
                        // "Buy", "Market sell", or a sentence that begins
                        // with the word ("Bought 294 ...").
                        let first = c.split_whitespace().next().unwrap_or("");
                        (c.split_whitespace().count() <= 3
                            && matches!(reads_as(c), Some(ImportAction::Buy | ImportAction::Sell)))
                            || matches!(
                                reads_as(first),
                                Some(ImportAction::Buy | ImportAction::Sell)
                            )
                    })
                })
        });
        if let Some(column) = told {
            activity.push(ColumnUse {
                column: column as u32,
                field: ImportField::Action,
            });
        }
    }
    // A column that only says Buy or Sell beside one headed "Type" (Order,
    // Dividend, Top up): the type says more, and the side is still read
    // from the row where the type says nothing.
    let sided = activity.iter().position(|u| {
        u.field == ImportField::Action
            && names
                .get(u.column as usize)
                .is_some_and(|n| ["buy/sell", "buy / sell", "side"].contains(&n.trim()))
    });
    let typed = names
        .iter()
        .position(|n| ["type", "transaction type"].contains(&n.trim()));
    if let (Some(at), Some(column)) = (sided, typed) {
        activity.retain(|u| u.column as usize != column);
        let at = activity
            .iter()
            .position(|u| u.field == ImportField::Action)
            .unwrap_or(at);
        activity[at].column = column as u32;
    }
    let is = |uses: &[ColumnUse], field| uses.iter().any(|u| u.field == field);
    // A balance and no quantity: a bank's list. A day, a quantity and what
    // was paid or done on each row: transactions. Otherwise holdings.
    // A column that says what each row did (Bought, Sold, Dividend) settles
    // it: a positions file has none, whatever else its headings share. A
    // heading that only has "type" in it ("Acct Type", "Security Type") is
    // not that column where the file also says what each row is worth.
    let said_action = activity
        .iter()
        .find(|u| u.field == ImportField::Action)
        .and_then(|u| names.get(u.column as usize))
        .is_some_and(|name| {
            ["type", "transaction", "activity"].contains(&name.trim())
                || [
                    "action",
                    "transaction type",
                    "activity type",
                    "buy/sell",
                    "buy / sell",
                ]
                .iter()
                .any(|word| has_word(name, word))
                || !is(&holdings, ImportField::Value)
        });
    // A day of settlement is of a trade: what is held has none.
    let settles = names
        .iter()
        .any(|n| has_word(n, "settle date") || has_word(n, "settlement date"));
    // A balance for each of several coins is no bank's list.
    let coins = names.iter().any(|n| ["asset", "coin"].contains(&n.trim()));
    // A column of kinds of security ("ETF", "Aktie", "Bond"), none of whose
    // cells says what a row did, is not that column, whatever it is headed.
    let kinds_only = activity
        .iter()
        .find(|u| u.field == ImportField::Action)
        .is_some_and(|u| {
            let cells: Vec<String> = data_rows(table, table.header)
                .filter_map(|(_, row)| row.get(u.column as usize))
                .map(|c| c.trim().to_lowercase())
                .filter(|c| !c.is_empty())
                .collect();
            !cells.is_empty()
                && cells.iter().all(|c| reads_as(c).is_none())
                && cells.iter().any(|c| !asset_type(c).is_empty())
        });
    let said_action = said_action && !kinds_only;
    let kind = if let Some(said) = said {
        said
    } else if is(&balance, ImportField::Balance) && !is(&holdings, ImportField::Quantity) && !coins
    {
        ImportKind::Balance
    } else if is(&activity, ImportField::Date)
        && is(&activity, ImportField::Quantity)
        && !kinds_only
        && (said_action
            || settles
            || ((is(&activity, ImportField::Price) || is(&activity, ImportField::Amount))
                && !is(&holdings, ImportField::Value)
                // A day each lot was bought is a list of lots, not of trades.
                && !is(&holdings, ImportField::PurchaseDate)))
    {
        ImportKind::Activity
    } else {
        ImportKind::Holdings
    };
    let mut columns = match kind {
        ImportKind::Balance => balance,
        ImportKind::Activity => activity,
        ImportKind::Holdings => holdings,
    };
    // A column headed "Type" whose cells only say how the account holds the
    // row (cash, margin, short) is not what the row is.
    // "Valuta" is the currency in some languages and the value date in
    // another: a column of dates is no currency.
    columns.retain(|u| {
        u.field != ImportField::Currency
            || !data_rows(table, table.header)
                .filter_map(|(_, row)| row.get(u.column as usize))
                .any(|c| date(c, Some(true)).is_some())
    });
    columns.retain(|u| {
        u.field != ImportField::AssetType || {
            let cells = data_rows(table, table.header)
                .filter_map(|(_, row)| row.get(u.column as usize))
                .map(|c| c.trim().to_lowercase())
                .filter(|c| !c.is_empty());
            let exact = names
                .get(u.column as usize)
                .is_some_and(|n| n.trim() == "type");
            let kinds = [
                "stock", "equit", "etf", "fund", "bond", "cash", "crypto", "option", "share",
                "securit", "fixed", "money", "aktie", "aandel", "commodit",
            ];
            let all: Vec<String> = cells.collect();
            all.is_empty()
                || (!all.iter().all(|c| {
                    ["cash", "margin", "short", "security", "securities"].contains(&c.as_str())
                }) && (!exact
                    || (all.iter().any(|c| kinds.iter().any(|k| c.contains(k)))
                            // "Stocks/ETF purchase" says what the row did.
                            && !all.iter().any(|c| {
                                matches!(
                                    reads_as(c),
                                    Some(ImportAction::Buy | ImportAction::Sell)
                                )
                            }))))
        }
    });
    let mut mapping = ImportMapping {
        kind,
        header: table.header,
        columns,
        day_first: None,
        decimal_comma: decimal_comma_of(table),
        currency: None,
        headings: kept_names,
        subject: None,
        actions: Vec::new(),
        aliases: Vec::new(),
    };
    // No heading says which column names what each row is of, and one
    // column nothing else took holds symbols and nothing but ("ABC",
    // "ABC/USD", under a heading such as "Details"): that is the column.
    if mapping.kind != ImportKind::Balance
        && mapping.column(ImportField::Symbol).is_none()
        && mapping.column(ImportField::Name).is_none()
    {
        let like_symbol = |cell: &str| {
            let (code, money) = cell.split_once('/').unwrap_or((cell, "USD"));
            (1..=8).contains(&code.len())
                && code.starts_with(|c: char| c.is_ascii_uppercase())
                && code
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '.')
                && money.len() == 3
                && money.chars().all(|c| c.is_ascii_uppercase())
        };
        let found = (0..table.columns as usize)
            .filter(|at| mapping.columns.iter().all(|u| u.column as usize != *at))
            .find(|at| {
                let cells: Vec<&str> = data_rows(table, mapping.header)
                    .filter_map(|(_, row)| row.get(*at).map(|c| c.trim()))
                    .filter(|c| !c.is_empty() && *c != "-")
                    .collect();
                let distinct: std::collections::HashSet<&&str> = cells.iter().collect();
                cells.len() >= 2
                    && distinct.len() >= 2
                    && cells.iter().all(|c| like_symbol(c))
                    // Not a column of currencies.
                    && cells.iter().any(|c| c.contains('/') || !FIAT.contains(c))
            });
        if let Some(at) = found {
            mapping.columns.push(ColumnUse {
                column: at as u32,
                field: ImportField::Symbol,
            });
        }
    }
    // No column says what each row is: the file is one holding's lots, and
    // its title may say whose.
    if mapping.kind == ImportKind::Holdings
        && mapping.column(ImportField::Symbol).is_none()
        && mapping.column(ImportField::Name).is_none()
    {
        mapping.subject = table.subject.clone();
    }
    // Dates that say which way round they are settle it for the file.
    let dated = mapping
        .column(ImportField::Date)
        .or(mapping.column(ImportField::PurchaseDate));
    if let Some(column) = dated {
        let cells: Vec<&str> = data_rows(table, mapping.header)
            .filter_map(|(_, row)| row.get(column).map(String::as_str))
            .collect();
        mapping.day_first = day_first(&cells);
    }
    mapping.day_first = mapping.day_first.or(table.day_first);
    mapping
}

/// Whether a heading has a word, as a word: "price" is in "last price" and
/// in "price ($)", "cost" is not in "costco".
fn has_word(heading: &str, word: &str) -> bool {
    let mut from = 0;
    while let Some(at) = heading[from..].find(word) {
        let (start, end) = (from + at, from + at + word.len());
        let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
        if edge(heading[..start].chars().next_back()) && edge(heading[end..].chars().next()) {
            return true;
        }
        from = end;
    }
    false
}

/// The rows under the header, each with its line in the file (counted from
/// one). Blank rows and a header written again further down are left out.
fn data_rows(
    table: &ImportTable,
    header: Option<u32>,
) -> impl Iterator<Item = (u32, &Vec<String>)> {
    let first = header.map_or(0, |h| h as usize + 1);
    let heading = header.and_then(|h| table.rows.get(h as usize));
    table
        .rows
        .iter()
        .enumerate()
        .skip(first)
        .filter(move |(_, row)| row.iter().any(|c| !c.is_empty()) && Some(*row) != heading)
        .map(|(index, row)| (index as u32 + 1, row))
}

// MARK: What the file says

/// One row of a holdings file, read.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct FileRow {
    /// Its line in the file, counted from one.
    pub line: u32,
    /// Upper case. Empty when the row has none.
    pub symbol: String,
    /// The symbol's cell as the file wrote it, for naming what has no
    /// symbol proper ("Cash & Cash Investments").
    pub label: String,
    pub name: String,
    /// `None` for a row with a value and no quantity: money, held as an amount.
    pub quantity: Option<f64>,
    /// For the whole row.
    pub cost: Option<f64>,
    /// `YYYY-MM-DD`.
    pub bought: Option<String>,
    /// Of one unit.
    pub price: Option<f64>,
    /// Of the whole row.
    pub value: Option<f64>,
    pub currency: Option<String>,
    /// As the file has it.
    pub asset_type: String,
    pub note: String,
    /// True when the row is a bond, a note, a bill or the like: the file
    /// says so, or prices it for a hundred of face.
    #[serde(default)]
    #[cfg_attr(feature = "ffi", uniffi(default = false))]
    pub bond: bool,
    /// For a bond: the day it matures (`YYYY-MM-DD`) and the coupon it pays
    /// a year, as a percent of face, where its description gives them
    /// ("UST NOTE 3.5% DUE 06/30/29"). The user may say them where it does
    /// not.
    #[serde(default)]
    #[cfg_attr(feature = "ffi", uniffi(default = None))]
    pub maturity: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ffi", uniffi(default = None))]
    pub coupon: Option<f64>,
    /// The symbol Google Finance most likely knows it by, where the file
    /// says which exchange it is listed on (`LON:VOD` for a row of `VODl`
    /// on the LSE). To be asked of Google before it is used.
    #[serde(default)]
    #[cfg_attr(feature = "ffi", uniffi(default = None))]
    pub google: Option<String>,
}

/// What a bond's description says of its terms: the day it matures and its
/// coupon. Brokers write "US TREASUR NT 3.5%06/29UST NOTE DUE 06/30/29":
/// the coupon is the figure before the percent sign, the maturity the date
/// after DUE (or MATURES), else the last full date in the text.
pub fn bond_terms(description: &str, day_first: Option<bool>) -> (Option<String>, Option<f64>) {
    let coupon = description.find('%').and_then(|at| {
        let figure: String = description[..at]
            .chars()
            .rev()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        figure
            .parse::<f64>()
            .ok()
            .filter(|c| (0.0..30.0).contains(c))
    });
    let words: Vec<&str> = description.split_whitespace().collect();
    let dated = |word: &str| -> Option<i64> {
        let word = word.trim_matches(|c: char| !c.is_ascii_alphanumeric());
        // A full date: three figures with marks between.
        (word.split(['/', '-', '.']).count() == 3)
            .then(|| date(word, day_first))
            .flatten()
    };
    let after_due = words.windows(2).find_map(|pair| {
        ["DUE", "MATURES", "MATURITY", "MAT"]
            .contains(&pair[0].to_uppercase().as_str())
            .then(|| dated(pair[1]))
            .flatten()
    });
    let maturity = after_due
        .or_else(|| words.iter().rev().find_map(|word| dated(word)))
        .map(dates::iso);
    (maturity, coupon)
}

/// A row that was not taken, and why.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct SkippedRow {
    pub line: u32,
    /// The row's first cells, to know it by.
    pub text: String,
    pub reason: String,
}

/// A file read with a mapping.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ImportExtract {
    pub positions: Vec<FileRow>,
    /// A balance file: the latest balance and its day (`YYYY-MM-DD`, if the
    /// rows are dated).
    pub balance: Option<f64>,
    pub balance_date: Option<String>,
    pub skipped: Vec<SkippedRow>,
    /// What stops the file from being read at all, in words for the user.
    pub problems: Vec<String>,
    /// True when the file is of some holdings' lots and not of the whole
    /// account (it was read with a subject): nothing it leaves out is gone.
    /// Several such files may be put together into one of these.
    #[serde(default)]
    #[cfg_attr(feature = "ffi", uniffi(default = false))]
    pub partial: bool,
    /// What was made of the transactions, holding by holding, in a line each
    /// for the user: how many lots were found, and what they did not explain.
    #[serde(default)]
    #[cfg_attr(feature = "ffi", uniffi(default = []))]
    pub notes: Vec<String>,
    /// Dividends, interest and the like that the transactions list.
    #[serde(default)]
    #[cfg_attr(feature = "ffi", uniffi(default = []))]
    pub payments: Vec<Paid>,
}

/// A payment received, as a file of transactions lists it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Paid {
    pub line: u32,
    /// Upper case; empty for interest on the account's cash.
    pub symbol: String,
    /// `YYYY-MM-DD`.
    pub date: String,
    /// What arrived, after any tax the file lists as withheld from it.
    pub amount: f64,
    /// `Dividend`, `Interest` or `Capital gain`.
    pub kind: String,
    /// What the file calls what paid, for a holding kept under its name.
    #[serde(default)]
    #[cfg_attr(feature = "ffi", uniffi(default = ""))]
    pub name: String,
}

/// Reads the table's rows as the mapping says.
pub fn extract(table: &ImportTable, mapping: &ImportMapping) -> ImportExtract {
    let mut out = ImportExtract {
        problems: mapping.missing(),
        partial: mapping.kind == ImportKind::Holdings
            && mapping
                .subject
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
            && mapping.column(ImportField::Symbol).is_none()
            && mapping.column(ImportField::Name).is_none(),
        ..ImportExtract::default()
    };
    if !out.problems.is_empty() {
        return out;
    }
    // Transactions by themselves: the lots still held are what they come to.
    if mapping.kind == ImportKind::Activity {
        let (found, skipped) = trades(table, mapping);
        let mut made = with_trades(None, &found, &[]);
        made.skipped = skipped;
        return made;
    }
    let cell = |row: &Vec<String>, field: ImportField| -> String {
        mapping
            .column(field)
            .and_then(|c| row.get(c))
            .map(|c| c.trim().to_string())
            .filter(|c| !["--", "-", "n/a", "N/A"].contains(&c.as_str()))
            .unwrap_or_default()
    };
    let figure =
        |row: &Vec<String>, field: ImportField| number(&cell(row, field), mapping.decimal_comma);
    let known_by = |row: &Vec<String>| -> String {
        row.iter()
            .filter(|c| !c.is_empty())
            .take(3)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ")
    };

    if mapping.kind == ImportKind::Balance {
        // The latest row: by its date, and among rows of the same day the
        // one at the newer end of the file.
        let mut rows: Vec<(Option<i64>, f64)> = Vec::new();
        for (line, row) in data_rows(table, mapping.header) {
            match figure(row, ImportField::Balance) {
                Some(balance) => rows.push((
                    date(&cell(row, ImportField::Date), mapping.day_first),
                    balance,
                )),
                None => out.skipped.push(SkippedRow {
                    line,
                    text: known_by(row),
                    reason: "no balance".into(),
                }),
            }
        }
        let days: Vec<i64> = rows.iter().filter_map(|r| r.0).collect();
        let newest_first = days.first() > days.last();
        let latest = match days.iter().max() {
            Some(day) => {
                let mut of_day = rows.iter().filter(|r| r.0 == Some(*day));
                if newest_first {
                    of_day.next()
                } else {
                    of_day.next_back()
                }
            }
            // No dates: the file's last row, as a statement runs.
            None => rows.last(),
        };
        match latest {
            Some((day, balance)) => {
                out.balance = Some(*balance);
                out.balance_date = day.map(dates::iso);
            }
            None => out
                .problems
                .push("No row of the file has a balance.".into()),
        }
        if mapping.column(ImportField::Date).is_some() && days.is_empty() && !rows.is_empty() {
            out.problems.push(
                "The dates could not be read. Say whether the day or the month comes first.".into(),
            );
        }
        return out;
    }

    for (line, row) in data_rows(table, mapping.header) {
        // A file of one holding's lots: every row is that holding's.
        let one = mapping
            .subject
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .filter(|_| {
                mapping.column(ImportField::Symbol).is_none()
                    && mapping.column(ImportField::Name).is_none()
            });
        // Marks a file puts after a symbol for a footnote ("ABCXX**") are no
        // part of it.
        let said = one
            .map_or_else(|| cell(row, ImportField::Symbol), str::to_string)
            .trim_end_matches('*')
            .trim()
            .to_string();
        let name = cell(row, ImportField::Name);
        // The symbol the user gave for it, where the file has another or none.
        let symbol = mapping
            .renamed(&said, &name)
            .unwrap_or_else(|| normalize_key(&said));
        let skip = |reason: &str, out: &mut ImportExtract| {
            out.skipped.push(SkippedRow {
                line,
                text: known_by(row),
                reason: reason.to_string(),
            })
        };
        if symbol.is_empty() && name.is_empty() {
            skip("no symbol or name", &mut out);
            continue;
        }
        let mut quantity = figure(row, ImportField::Quantity);
        let mut value = figure(row, ImportField::Value);
        // The account's money, listed like a holding ("US DOLLAR", 1,250 at a
        // price of 1): an amount, not so many of something.
        let money = symbol.is_empty()
            && [
                "us dollar",
                "us dollars",
                "u.s. dollar",
                "usd",
                "cash",
                "cash balance",
                "euro",
                "eur",
                "british pound",
                "pound sterling",
                "gbp",
                "canadian dollar",
                "cad",
                "swiss franc",
                "chf",
                "australian dollar",
                "aud",
                "japanese yen",
                "jpy",
            ]
            .contains(&name.trim().to_lowercase().as_str())
            && figure(row, ImportField::Price).is_none_or(|p| (p - 1.0).abs() < 1e-9);
        if money {
            value = value.or(quantity);
            quantity = None;
        }
        // A line that adds up the ones above it: named a total, and with no
        // quantity of its own (a fund may have "Total" in its name).
        let label = format!("{symbol} {name}").trim().to_lowercase();
        let adds_up = label.starts_with("total")
            || label.ends_with(" total")
            || [
                "account total",
                "grand total",
                "subtotal",
                "sub total",
                "sub-total",
            ]
            .iter()
            .any(|w| label.contains(w));
        // Or a row one of whose cells is the word, as under a list of lots,
        // where the total has a quantity too.
        let says_total = row.iter().any(|c| {
            [
                "total",
                "totals",
                "account total",
                "grand total",
                "totale",
                "totaal",
                "summe",
                "summe depot",
                "gesamt",
                "somme",
            ]
            .contains(&c.trim().to_lowercase().as_str())
        });
        if (adds_up && quantity.is_none()) || says_total {
            skip("a total", &mut out);
            continue;
        }
        if quantity.is_none() && value.is_none() {
            skip("no quantity or value", &mut out);
            continue;
        }
        if quantity == Some(0.0) {
            skip("a quantity of nothing", &mut out);
            continue;
        }
        // The value in all is what the row is worth; the price of one must
        // agree with it. A bond's price is quoted for every hundred of face
        // (30,000 of a Treasury at 97.12 is worth 29,137, not 2.9 million:
        // a Treasury once came in at a hundred times its worth), so where quantity times price is a
        // hundred times the value, the price and the cost of one are taken
        // for a hundred. The price kept is always the value over the quantity.
        let stated = figure(row, ImportField::Price);
        let per_unit = quantity
            .zip(value)
            .filter(|(q, v)| *q != 0.0 && *v != 0.0)
            .map(|(q, v)| (v / q).abs());
        let near = |ratio: f64, to: f64| (ratio / to - 1.0).abs() < 0.03;
        let by_price = stated
            .zip(per_unit)
            .is_some_and(|(price, unit)| unit > 0.0 && near(price.abs() / unit, 100.0));
        let unit_cost = figure(row, ImportField::UnitCost);
        // No price column to tell by: a cost of one thirty times and more
        // what one is worth is a cost for a hundred, not a loss of 97%.
        let by_cost = stated.is_none()
            && unit_cost
                .zip(per_unit)
                .is_some_and(|(cost, unit)| unit > 0.0 && (30.0..300.0).contains(&(cost / unit)));
        let per_hundred = by_price || by_cost;
        let cost = figure(row, ImportField::Cost).or_else(|| {
            let whole = unit_cost? * quantity?.abs();
            Some(if per_hundred { whole / 100.0 } else { whole })
        });
        // A bond, by what the file calls it or by how it prices it; and its
        // terms, where its description has them.
        let bond =
            !money && (per_hundred || asset_type(&cell(row, ImportField::AssetType)) == "Bonds");
        let terms = if bond {
            bond_terms(&name, mapping.day_first)
        } else {
            (None, None)
        };
        let bought_text = cell(row, ImportField::PurchaseDate);
        let bought = date(&bought_text, mapping.day_first).map(dates::iso);
        let currency = Some(cell(row, ImportField::Currency).to_uppercase())
            .filter(|c| c.len() == 3 && c.bytes().all(|b| b.is_ascii_alphabetic()))
            .or(mapping.currency.clone());
        // A coin listed as a pair goes by the coin and its currency run together.
        let with_dot = coin_symbol(&symbol).or_else(|| {
            Some(symbol.replace('/', "."))
                .filter(|_| symbol.contains('/') && !symbol.starts_with('/'))
        });
        out.positions.push(FileRow {
            line,
            label: said,
            symbol,
            name,
            quantity,
            cost: cost.filter(|c| *c > 0.0),
            bought,
            // The file's own price where it agrees with the value (to half a
            // percent: files round), else what the value comes to for one.
            price: match (stated, per_unit) {
                (Some(price), Some(unit)) if (price.abs() / unit - 1.0).abs() < 0.005 => {
                    Some(price)
                }
                (_, Some(unit)) => Some(unit),
                (price, None) => price,
            },
            value,
            currency,
            asset_type: {
                let said = cell(row, ImportField::AssetType);
                // What is priced for a hundred is a bond, when the file does not say.
                if said.is_empty() && per_hundred {
                    "Bond".to_string()
                } else {
                    said
                }
            },
            note: cell(row, ImportField::Note),
            bond,
            maturity: terms.0,
            coupon: terms.1,
            // A class of share written with a stroke is written with a dot
            // by Google ("BRK/B" is BRK.B).
            google: with_dot,
        });
    }
    if out.positions.is_empty() {
        out.problems
            .push("No row of the file could be read as a holding.".into());
    }
    out
}

// MARK: Transactions

/// The symbol a name ends with in brackets, where it is one: capitals and
/// figures, and not a currency or a class of share.
fn in_brackets(name: &str) -> Option<String> {
    let inside = name.trim().strip_suffix(')')?.rsplit_once('(')?.1;
    let symbol = (2..=8).contains(&inside.len())
        && inside
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '.')
        && inside.chars().any(|c| c.is_ascii_uppercase())
        && ![
            "USD", "EUR", "GBP", "CAD", "CHF", "AUD", "JPY", "ACC", "INC", "DIST", "CASH",
        ]
        .contains(&inside);
    symbol.then(|| inside.to_string())
}

/// A name without the deal a file writes after it ("Some Fund 1000 @
/// 4500.00"), so that every trade of a thing goes by one name.
fn without_deal(name: &str) -> String {
    let Some((before, after)) = name.rsplit_once('@') else {
        return name.to_string();
    };
    let figures = |t: &str| {
        !t.trim().is_empty()
            && t.trim()
                .chars()
                .all(|c| c.is_ascii_digit() || c == '.' || c == ',')
    };
    let Some((kept, amount)) = before.trim_end().rsplit_once(' ') else {
        return name.to_string();
    };
    if figures(after) && figures(amount) {
        kept.trim_end().to_string()
    } else {
        name.to_string()
    }
}

/// Whether a row says of itself that it did not happen: a column headed
/// "Status" that reads cancelled, rejected, pending and the like.
fn not_done(row: &[String], mapping: &ImportMapping) -> bool {
    mapping
        .headings
        .iter()
        .position(|name| name.trim() == "status")
        .and_then(|column| row.get(column))
        .is_some_and(|cell| {
            let cell = folded(cell);
            [
                "cancel", "reject", "pending", "storn", "fail", "expired", "open",
            ]
            .iter()
            .any(|w| cell.contains(w))
        })
}

/// A row's day from another column headed as a date, where its own has
/// none (a dividend with a day of settlement and no day of trade).
fn other_day(row: &[String], mapping: &ImportMapping) -> Option<i64> {
    mapping
        .headings
        .iter()
        .enumerate()
        .filter(|(_, name)| has_word(&matchable(name), "date"))
        .find_map(|(column, _)| date(row.get(column)?, mapping.day_first))
}

/// Stands before a name used where a symbol would be, for something that has
/// none. Never shown: it is taken off again before a row leaves this file.
const NAMED: &str = "\u{1}";

/// One purchase or sale read from a file of transactions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Trade {
    pub line: u32,
    /// Upper case.
    pub symbol: String,
    pub name: String,
    /// `YYYY-MM-DD`.
    pub date: Option<String>,
    /// Above nothing for a purchase, below for a sale.
    pub quantity: f64,
    /// What a purchase cost in all, with what was charged for it; what a
    /// sale brought in. Above nothing either way.
    pub amount: Option<f64>,
    /// Of one unit, as traded.
    pub price: Option<f64>,
    pub currency: Option<String>,
    pub asset_type: String,
    /// Moved in or out with no money for it (a transfer, shares journaled
    /// in). What comes in this way has no day of purchase and no cost: it
    /// was bought somewhere else.
    #[serde(default)]
    #[cfg_attr(feature = "ffi", uniffi(default = false))]
    pub moved: bool,
    /// What the row's shares were worth, whatever kind of row it is: by
    /// this an exchange out of one fund is matched to the one into another.
    #[serde(default)]
    #[cfg_attr(feature = "ffi", uniffi(default = None))]
    pub value: Option<f64>,
    /// True for a row of a stock split: the shares it adds (or takes away)
    /// are spread over the lots held on its day, whose costs stay as they
    /// were.
    #[serde(default)]
    #[cfg_attr(feature = "ffi", uniffi(default = false))]
    pub split: bool,
}

/// A share written with the currency it trades in after a stroke
/// ("ABC/USD", where the row says it is a stock or a fund) goes by the
/// symbol alone. A coin's pair is left as it is.
fn listed_symbol(symbol: &str, kind: &str) -> String {
    match symbol.split_once('/') {
        Some((code, money))
            if asset_type(kind) == "Stocks" && !code.is_empty() && FIAT.contains(&money.trim()) =>
        {
            code.trim().to_string()
        }
        _ => symbol.to_string(),
    }
}

/// Reads a table's rows as purchases and sales. A table of transactions
/// says which is which by a word (Buy, Sold) or by the sign of the quantity;
/// rows that are neither (a dividend, a fee, a transfer of cash) are left
/// out, as are trades of one currency for another. A table of a holding's
/// lots (a day, a quantity and a cost on each row) is read as purchases.
pub fn trades(table: &ImportTable, mapping: &ImportMapping) -> (Vec<Trade>, Vec<SkippedRow>) {
    let cell = |row: &Vec<String>, field: ImportField| -> String {
        mapping
            .column(field)
            .and_then(|c| row.get(c))
            .map(|c| c.trim().to_string())
            .filter(|c| !["--", "-", "n/a", "N/A"].contains(&c.as_str()))
            .unwrap_or_default()
    };
    let figure =
        |row: &Vec<String>, field: ImportField| number(&cell(row, field), mapping.decimal_comma);
    // Whether the money column leaves out what was charged ("Proceeds"), or
    // is what left the account in all ("Amount").
    let gross = mapping
        .column(ImportField::Amount)
        .and_then(|c| mapping.headings.get(c))
        .is_some_and(|h| h.contains("proceeds") || h.contains("gross"));
    let lots = mapping.kind == ImportKind::Holdings;
    // No column says what each row did and no quantity is below nothing:
    // money out is a purchase and money in a sale.
    let by_money = !lots
        && mapping.column(ImportField::Action).is_none()
        && mapping.column(ImportField::Amount).is_some()
        && !data_rows(table, mapping.header)
            .any(|(_, row)| figure(row, ImportField::Quantity).is_some_and(|q| q < 0.0));
    // A price given in pence ("Unit cost (p)") is a hundredth of that.
    let pence = [ImportField::Price, ImportField::UnitCost].iter().any(|f| {
        mapping
            .column(*f)
            .and_then(|c| mapping.headings.get(c))
            .is_some_and(|h| h.contains("(p)") || has_word(h, "pence"))
    });
    let one = mapping
        .subject
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .filter(|_| mapping.column(ImportField::Symbol).is_none());
    let mut out = Vec::new();
    let mut skipped = Vec::new();
    for (line, row) in data_rows(table, mapping.header) {
        let mut skip = |reason: &str| {
            skipped.push(SkippedRow {
                line,
                text: row
                    .iter()
                    .filter(|c| !c.is_empty())
                    .take(4)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", "),
                reason: reason.to_string(),
            })
        };
        let symbol = listed_symbol(
            &normalize_key(&one.map_or_else(|| cell(row, ImportField::Symbol), str::to_string)),
            &cell(row, ImportField::AssetType),
        );
        // The symbol the user gave for it; else its own; else, for a fund with
        // none (a college savings plan's portfolio), its name.
        if not_done(row, mapping) {
            skip("cancelled, or not yet done");
            continue;
        }
        let name = without_deal(&cell(row, ImportField::Name));
        // No symbol of its own, and a name that ends with one in brackets
        // ("Some ETF Distributing (ABC)").
        let symbol = if symbol.is_empty() {
            in_brackets(&name).unwrap_or_default()
        } else {
            symbol
        };
        let symbol = match mapping.renamed(&symbol, &name) {
            Some(given) => given,
            None if symbol.is_empty() => Some(normalize_key(&name))
                .filter(|name| !name.is_empty())
                .map(|name| format!("{NAMED}{name}"))
                .unwrap_or_default(),
            None => symbol,
        };
        let kind = cell(row, ImportField::AssetType);
        let lower = kind.to_lowercase();
        if ["forex", "fx", "currency"]
            .iter()
            .any(|w| has_word(&lower, w))
        {
            skip("one currency for another");
            continue;
        }
        if row
            .iter()
            .any(|c| ["total", "totals", "subtotal"].contains(&c.trim().to_lowercase().as_str()))
        {
            skip("a total");
            continue;
        }
        // Bought, sold or moved: as the user said of the word, else by the
        // words in it; with no word at all, by the sign of the quantity.
        let action = cell(row, ImportField::Action).to_lowercase();
        let said = mapping.said(&action);
        let means = said
            .or_else(|| reads_as(&action))
            .or_else(|| side_of(row).filter(|_| !action.is_empty()));
        let sold = means == Some(ImportAction::Sell);
        let bought = means == Some(ImportAction::Buy);
        let moved = matches!(means, Some(ImportAction::MovedIn | ImportAction::MovedOut));
        // A stock split, unless the user said the word means something else.
        let split = said.is_none() && has_word(&action, "split");
        // The file says what each row did and this one says nothing: not
        // guessed at.
        if !lots && action.is_empty() && mapping.column(ImportField::Action).is_some() {
            skip("does not say what it did");
            continue;
        }
        if !lots && !action.is_empty() && !sold && !bought && !moved {
            skip(&match means {
                None => format!("not known what it is ({})", cell(row, ImportField::Action)),
                Some(_) => format!(
                    "not a purchase or a sale ({})",
                    cell(row, ImportField::Action)
                ),
            });
            continue;
        }
        let Some(mut quantity) = figure(row, ImportField::Quantity).filter(|q| *q != 0.0) else {
            skip("no quantity");
            continue;
        };
        if symbol.is_empty() {
            skip("no symbol");
            continue;
        }
        if by_money {
            match figure(row, ImportField::Amount) {
                Some(money) if money > 0.0 => quantity = -quantity.abs(),
                Some(money) if money < 0.0 => quantity = quantity.abs(),
                _ => {
                    skip("no money on the row");
                    continue;
                }
            }
        }
        if !lots && sold {
            quantity = -quantity.abs();
        } else if !lots && bought {
            quantity = quantity.abs();
        } else if !lots && moved {
            // Which way: as the user said; else "Exchange Out", "Transfer
            // In" by their word; else the sign the quantity carries.
            let word = |wanted: &str| {
                action
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|w| w == wanted)
            };
            if said == Some(ImportAction::MovedOut)
                || (said.is_none()
                    && (word("out")
                        || action.contains("auslieferung")
                        || action.contains("ausgang")))
            {
                quantity = -quantity.abs();
            } else if said == Some(ImportAction::MovedIn) || (said.is_none() && word("in")) {
                quantity = quantity.abs();
            } else if said.is_none() && (word("send") || word("sent")) {
                quantity = -quantity.abs();
            } else if split && word("close") {
                // A split written as the old shares closed and the new opened.
                quantity = -quantity.abs();
            } else if split && word("open") {
                quantity = quantity.abs();
            }
        }
        let date_field = if lots {
            ImportField::PurchaseDate
        } else {
            ImportField::Date
        };
        let day = date(&cell(row, date_field), mapping.day_first)
            .or_else(|| other_day(row, mapping))
            .map(dates::iso);
        // In a list of lots the price is today's; what one cost is its own
        // column.
        let price = if lots {
            figure(row, ImportField::UnitCost)
        } else {
            figure(row, ImportField::Price).or(figure(row, ImportField::UnitCost))
        };
        let price = price.map(|p| if pence { p / 100.0 } else { p });
        let fees = figure(row, ImportField::Fees).map_or(0.0, f64::abs);
        let money = figure(row, ImportField::Amount).map(f64::abs);
        // No price on the row: what the money comes to for one.
        let price = price.or_else(|| money.filter(|m| *m > 0.0).map(|m| m / quantity.abs()));
        // What a purchase cost: as the file's cost says; else the money of
        // the row (with what was charged, where the money leaves it out);
        // else the quantity at its price, with what was charged.
        let cost = figure(row, ImportField::Cost)
            .map(f64::abs)
            .filter(|c| *c > 0.0)
            .or_else(|| money.map(|m| if gross { m + fees } else { m }))
            .or_else(|| Some(price?.abs() * quantity.abs() + fees));
        // Money far from the quantity at its price is money in another
        // currency (a broker's "net amount" in the account's own, for a
        // share priced in pounds): the price is what it cost, in its own.
        let at_price = price.map(|p| p.abs() * quantity.abs()).filter(|v| *v > 0.0);
        let cost = match (cost, at_price) {
            // A bond's price is for a hundred of face: its money is right.
            (Some(cost), Some(at_price)) if (at_price / cost / 100.0 - 1.0).abs() <= 0.05 => {
                Some(cost)
            }
            (Some(cost), Some(at_price)) if (cost / at_price - 1.0).abs() > 0.05 => Some(at_price),
            (cost, _) => cost,
        };
        let proceeds = money
            .map(|m| if gross { (m - fees).max(0.0) } else { m })
            .or_else(|| Some(price?.abs() * quantity.abs() - fees));
        out.push(Trade {
            line,
            symbol,
            name,
            date: day,
            quantity,
            amount: if moved {
                None
            } else if quantity > 0.0 {
                cost
            } else {
                proceeds
            },
            price,
            currency: Some(cell(row, ImportField::Currency).to_uppercase())
                .filter(|c| c.len() == 3 && c.bytes().all(|b| b.is_ascii_alphabetic()))
                .or(mapping.currency.clone()),
            asset_type: kind,
            moved,
            value: money.or(at_price).filter(|v| *v > 0.0),
            split,
        });
    }
    (out, skipped)
}

/// A lot still held, as the transactions leave it.
#[derive(Debug, Clone, PartialEq)]
pub struct OpenLot {
    pub date: Option<String>,
    pub quantity: f64,
    pub cost: Option<f64>,
}

/// The lots each symbol is left with after its purchases and sales, in the
/// order they were bought. A sale takes from the oldest lots first, as
/// brokers do unless told otherwise; one that sells more than the
/// transactions ever bought (they begin after the purchase) takes what there
/// is and no more.
pub fn open_lots(trades: &[Trade]) -> std::collections::BTreeMap<String, Vec<OpenLot>> {
    let mut ordered: Vec<&Trade> = trades.iter().collect();
    // By day; within a day in the file's order turned to oldest first where
    // it runs newest first, and purchases before sales where days tie.
    let newest_first = {
        let days: Vec<&str> = trades.iter().filter_map(|t| t.date.as_deref()).collect();
        days.first() > days.last()
    };
    ordered.sort_by(|a, b| {
        let in_file = if newest_first {
            b.line.cmp(&a.line)
        } else {
            a.line.cmp(&b.line)
        };
        a.date.cmp(&b.date).then(in_file)
    });
    // Shares moved out and moved in again are no change of what was bought
    // and when:
    // - a journal entry and its reverse within the same symbol: dropped, both;
    // - a change of name, out under the old symbol and the same number in
    //   under the new on the same day: the lots go over with their days;
    // - an exchange of one fund for another on the same day, worth the same
    //   (a college savings plan's portfolio changed for another): the lots
    //   go over with their days and costs, their quantities turned into the
    //   new fund's at the rate of the exchange. Several funds may go into
    //   one.
    let mut dropped: std::collections::HashSet<usize> = Default::default();
    // For a row moved out: the symbol its lots go to, and how many of the
    // new for each one of the old.
    let mut renamed: std::collections::HashMap<usize, (String, f64)> = Default::default();
    let day = |t: &Trade| t.date.as_deref().and_then(dates::parse_iso);
    for (i, gone) in ordered.iter().enumerate() {
        if !gone.moved || gone.split || gone.quantity >= 0.0 {
            continue;
        }
        let j = (0..ordered.len()).find(|j| {
            let back = ordered[*j];
            back.moved
                && !back.split
                && back.quantity > 0.0
                && !dropped.contains(j)
                && back.symbol == gone.symbol
                && (back.quantity + gone.quantity).abs() <= 1e-6 * back.quantity.max(1.0)
                && matches!((day(gone), day(back)), (Some(a), Some(b)) if (a - b).abs() <= 10)
        });
        if let Some(j) = j {
            dropped.insert(i);
            dropped.insert(j);
        }
    }
    let near = |a: f64, b: f64| (a - b).abs() <= 0.01 * a.abs().max(b.abs()).max(1.0);
    for (j, come) in ordered.iter().enumerate() {
        if !come.moved || come.split || come.quantity <= 0.0 || dropped.contains(&j) {
            continue;
        }
        // What went out of something else the same day, not yet spoken for.
        let outs: Vec<usize> = (0..ordered.len())
            .filter(|i| {
                let gone = ordered[*i];
                gone.moved
                    && !gone.split
                    && gone.quantity < 0.0
                    && gone.symbol != come.symbol
                    && !dropped.contains(i)
                    && !renamed.contains_key(i)
                    && day(gone).is_some()
                    && day(gone) == day(come)
            })
            .collect();
        let same_number = outs
            .iter()
            .copied()
            .find(|i| near(-ordered[*i].quantity * 100.0, come.quantity * 100.0));
        let same_worth = outs
            .iter()
            .copied()
            .find(|i| matches!((ordered[*i].value, come.value), (Some(a), Some(b)) if near(a, b)));
        let all_worth: Option<f64> = outs.iter().map(|i| ordered[*i].value).sum();
        let from: Vec<usize> = if let Some(i) = same_worth.or(same_number) {
            vec![i]
        } else if outs.len() > 1
            && matches!((all_worth, come.value), (Some(a), Some(b)) if near(a, b))
        {
            outs
        } else {
            continue;
        };
        dropped.insert(j);
        for i in &from {
            let gone = ordered[*i];
            // Its part of what came in, by worth where several went into one.
            let part = match (gone.value, come.value) {
                (Some(a), Some(b)) if from.len() > 1 && b > 0.0 => a / b,
                _ => 1.0,
            };
            renamed.insert(
                *i,
                (come.symbol.clone(), come.quantity * part / -gone.quantity),
            );
        }
    }
    // A split that also changes the symbol (a reverse split under a new
    // code): the old shares taken out under one symbol and the new put in
    // under another, the same day. The lots go over with their days and
    // costs, at the rate of the split. Only where the day has one such pair.
    let split_rows: Vec<usize> = (0..ordered.len()).filter(|i| ordered[*i].split).collect();
    for &j in &split_rows {
        let come = ordered[j];
        if come.quantity <= 0.0 || day(come).is_none() {
            continue;
        }
        let same_day: Vec<usize> = split_rows
            .iter()
            .copied()
            .filter(|i| *i != j && ordered[*i].date == come.date)
            .collect();
        // The new symbol has only this row that day, and one other symbol
        // has only shares going out.
        if same_day.iter().any(|i| ordered[*i].symbol == come.symbol) {
            continue;
        }
        let outs: Vec<usize> = same_day
            .iter()
            .copied()
            .filter(|i| ordered[*i].quantity < 0.0)
            .collect();
        let [i] = outs[..] else { continue };
        let gone = ordered[i];
        if same_day
            .iter()
            .any(|k| *k != i && ordered[*k].symbol == gone.symbol)
            || same_day.len() != 1
        {
            continue;
        }
        dropped.insert(j);
        renamed.insert(i, (come.symbol.clone(), come.quantity / -gone.quantity));
    }
    let mut out: std::collections::BTreeMap<String, Vec<OpenLot>> = Default::default();
    let mut split_done: std::collections::HashSet<usize> = Default::default();
    for (at, trade) in ordered.iter().enumerate() {
        if dropped.contains(&at) {
            continue;
        }
        let lots = out.entry(trade.symbol.clone()).or_default();
        if trade.split && !renamed.contains_key(&at) {
            // All the split's rows of that day together (the shares added;
            // or the old closed and the new opened) are what it changes the
            // holding by. Spread over the lots held, whose costs stay.
            if split_done.contains(&at) {
                continue;
            }
            let mut by = 0.0;
            for (other, row) in ordered.iter().enumerate() {
                if row.split && row.symbol == trade.symbol && row.date == trade.date {
                    by += row.quantity;
                    split_done.insert(other);
                }
            }
            let held: f64 = lots.iter().map(|l| l.quantity).sum();
            if held > 1e-9 && held + by > 1e-9 {
                let rate = (held + by) / held;
                for lot in lots.iter_mut() {
                    lot.quantity *= rate;
                }
            } else if held <= 1e-9 && by > 1e-9 {
                // Nothing known to be held: what the split added has no day.
                lots.push(OpenLot {
                    date: None,
                    quantity: by,
                    cost: None,
                });
            }
            continue;
        }
        if trade.quantity > 0.0 {
            lots.push(OpenLot {
                date: trade.date.clone().filter(|_| !trade.moved),
                quantity: trade.quantity,
                cost: trade.amount,
            });
            continue;
        }
        let mut to_go = -trade.quantity;
        let mut taken: Vec<OpenLot> = Vec::new();
        while to_go > 1e-9 {
            let Some(first) = lots.first_mut() else { break };
            if first.quantity <= to_go + 1e-9 {
                to_go -= first.quantity;
                taken.push(lots.remove(0));
            } else {
                let left = first.quantity - to_go;
                let part = OpenLot {
                    date: first.date.clone(),
                    quantity: to_go,
                    cost: first.cost.map(|cost| cost * to_go / first.quantity),
                };
                first.cost = first.cost.map(|cost| cost * left / first.quantity);
                first.quantity = left;
                taken.push(part);
                to_go = 0.0;
            }
        }
        // Under a new name: what went out is what is held under it.
        if let Some((new, rate)) = renamed.get(&at) {
            if to_go > 1e-9 {
                // More than the transactions ever bought: the rest has no day.
                taken.push(OpenLot {
                    date: None,
                    quantity: to_go,
                    cost: None,
                });
            }
            for lot in &mut taken {
                lot.quantity *= rate;
            }
            out.entry(new.clone()).or_default().extend(taken);
        }
    }
    out.retain(|_, lots| !lots.is_empty());
    out
}

/// What a file says of a security apart from how much of it is held: its
/// name, where it is listed, and the symbol it goes by there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Instrument {
    /// As the file's other tables have it, upper case.
    pub symbol: String,
    pub name: String,
    /// As the file writes it: `LSE`, `NASDAQ`.
    pub exchange: String,
    /// The symbol on that exchange, where the file's own differs (`VOD` for `VODl`).
    pub listed_as: String,
}

/// The symbol Google Finance most likely has for something listed on an
/// exchange, as brokers name exchanges. `None` for a US listing, which
/// Google finds without, and for an exchange not known here.
pub fn google_symbol(exchange: &str, symbol: &str) -> Option<String> {
    let prefix = match exchange.trim().to_uppercase().as_str() {
        "LSE" | "LSEETF" | "LSEIOB1" | "LON" | "XLON" => "LON",
        "TSE" | "TSX" | "XTSE" => "TSE",
        "VENTURE" | "TSXV" => "CVE",
        "IBIS" | "IBIS2" | "XETRA" | "XETR" | "ETR" => "ETR",
        "FWB" | "FWB2" | "FRA" | "XFRA" => "FRA",
        "SBF" | "EPA" | "XPAR" => "EPA",
        "AEB" | "AMS" | "XAMS" => "AMS",
        "EBS" | "SWX" | "VIRTX" | "XSWX" => "SWX",
        "BM" | "BME" | "XMAD" => "BME",
        "BVME" | "BIT" | "XMIL" => "BIT",
        "ENEXT.BE" | "EBR" | "XBRU" => "EBR",
        "SFB" | "STO" | "XSTO" => "STO",
        "CPH" | "XCSE" => "CPH",
        "OSE" | "OSL" | "XOSL" => "OSL",
        "HEX" | "HEL" | "XHEL" => "HEL",
        "SEHK" | "HKG" | "XHKG" => "HKG",
        "ASX" | "XASX" => "ASX",
        "TSEJ" | "TYO" | "XTKS" => "TYO",
        "SGX" | "SES" | "XSES" => "SGX",
        "NSE" | "XNSE" => "NSE",
        "BSE" | "XBOM" => "BOM",
        "ADX" | "XADS" => "ADX",
        "DFM" | "XDFM" => "DFM",
        "TADAWUL" | "XSAU" => "TADAWUL",
        "JSE" | "XJSE" => "JSE",
        "KSE" | "KRX" | "XKRX" => "KRX",
        "TWSE" | "TPE" | "XTAI" => "TPE",
        "NZE" | "NZX" | "XNZE" => "NZE",
        "MEXI" | "BMV" | "XMEX" => "BMV",
        "BOVESPA" | "B3" | "BVMF" => "BVMF",
        _ => return None,
    };
    let symbol = symbol.trim().to_uppercase();
    (!symbol.is_empty()).then(|| format!("{prefix}:{symbol}"))
}

/// Puts the lots the transactions give in place of the one row a positions
/// file has for a holding. The positions are what is held: transactions are
/// used only to say when it was bought and for how much.
///
/// - Lots that add up to the position take its place.
/// - Fewer (the transactions begin after some of it was bought): the lots
///   found, and one more row without a day for the rest, at what the
///   position's cost leaves over theirs.
/// - More (a sale or a transfer out is missing from them): the oldest lots
///   are dropped until what is left adds up.
///
/// Without positions the lots themselves are what is held, as far as the
/// transactions can say: the reading is partial, so nothing the app has is
/// put up as gone, and the user is told to check the quantities.
pub fn with_trades(
    positions: Option<&ImportExtract>,
    trades: &[Trade],
    instruments: &[Instrument],
) -> ImportExtract {
    // What has no symbol goes by its name, here as among the trades.
    let named = positions.map(|held| {
        let mut held = held.clone();
        for row in &mut held.positions {
            if row.symbol.is_empty() && !row.name.is_empty() {
                row.symbol = format!("{NAMED}{}", normalize_key(&row.name));
            }
        }
        held
    });
    let mut out = fit_trades(named.as_ref(), trades, instruments);
    for row in &mut out.positions {
        if let Some(name) = row.symbol.strip_prefix(NAMED) {
            if row.name.is_empty() {
                row.name = name.to_string();
            }
            if row.label.is_empty() || row.label.starts_with(NAMED) {
                row.label = row.name.clone();
            }
            row.symbol = String::new();
        }
    }
    for note in &mut out.notes {
        *note = note.replace(NAMED, "");
    }
    out
}

fn fit_trades(
    positions: Option<&ImportExtract>,
    trades: &[Trade],
    instruments: &[Instrument],
) -> ImportExtract {
    let mut lots = open_lots(trades);
    let instrument = |symbol: &str| instruments.iter().find(|i| i.symbol == symbol);
    let google = |symbol: &str| {
        let Some(known) = instrument(symbol) else {
            return coin_symbol(symbol);
        };
        let listed = if known.listed_as.is_empty() {
            symbol
        } else {
            known.listed_as.as_str()
        };
        google_symbol(&known.exchange, listed)
    };
    let plain = |n: f64| {
        let text = format!("{n:.6}");
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    };
    let lot_row = |like: &FileRow, lot: &OpenLot| FileRow {
        quantity: Some(lot.quantity),
        cost: lot.cost.filter(|c| *c > 0.0),
        bought: lot.date.clone(),
        value: None,
        ..like.clone()
    };
    let mut out = ImportExtract::default();
    let Some(positions) = positions else {
        // No positions: what the transactions leave is all there is to go by.
        out.partial = true;
        for (symbol, held) in &lots {
            let last = trades.iter().rev().find(|t| &t.symbol == symbol);
            let like = FileRow {
                line: last.map_or(0, |t| t.line),
                symbol: symbol.clone(),
                label: symbol.clone(),
                name: instrument(symbol)
                    .map(|i| i.name.clone())
                    .filter(|n| !n.is_empty())
                    .or(last.map(|t| t.name.clone()))
                    .unwrap_or_default(),
                quantity: None,
                cost: None,
                bought: None,
                // The price of its latest day in the transactions.
                price: trades
                    .iter()
                    .filter(|t| &t.symbol == symbol && t.price.is_some())
                    .max_by(|a, b| a.date.cmp(&b.date))
                    .and_then(|t| t.price)
                    .map(f64::abs),
                value: None,
                currency: last.and_then(|t| t.currency.clone()),
                asset_type: last.map(|t| t.asset_type.clone()).unwrap_or_default(),
                note: String::new(),
                bond: false,
                maturity: None,
                coupon: None,
                google: google(symbol),
            };
            let total: f64 = held.iter().map(|l| l.quantity).sum();
            out.notes.push(format!(
                "{symbol}: {} lot{} from the transactions, {} in all. Check that against what you hold.",
                held.len(),
                if held.len() == 1 { "" } else { "s" },
                plain(total)
            ));
            out.positions
                .extend(held.iter().map(|lot| lot_row(&like, lot)));
        }
        if trades.is_empty() {
            out.problems
                .push("There are no purchases or sales in the transactions given.".into());
        } else if out.positions.is_empty() {
            out.problems.push(
                "The transactions leave nothing held: every purchase in them was sold again."
                    .into(),
            );
        }
        return out;
    };
    out.balance = positions.balance;
    out.balance_date = positions.balance_date.clone();
    out.skipped = positions.skipped.clone();
    out.problems = positions.problems.clone();
    out.partial = positions.partial;
    let mut done: Vec<&str> = Vec::new();
    let mut missing: Vec<String> = Vec::new();
    for position in &positions.positions {
        let mut like = position.clone();
        if like.google.is_none() {
            like.google = google(&like.symbol);
        }
        if like.name.is_empty() {
            if let Some(known) = instrument(&like.symbol) {
                like.name = known.name.clone();
            }
        }
        let Some(held) = position.quantity else {
            out.positions.push(like);
            continue;
        };
        if done.contains(&position.symbol.as_str()) {
            continue;
        }
        // The transactions' lots for it: by the same symbol, or the same without its exchange.
        // By the same symbol; or the same without its exchange; or by the
        // symbol Google has for it, which is what the app keeps a holding
        // under once it was looked up.
        let key = Some(position.symbol.clone())
            .filter(|k| lots.contains_key(k))
            .or_else(|| {
                lots.keys()
                    .find(|k| {
                        bare(k) == bare(&position.symbol)
                            || k.strip_prefix(NAMED) == Some(position.symbol.as_str())
                            || google(k).is_some_and(|g| {
                                g == position.symbol || Some(&g) == position.google.as_ref()
                            })
                    })
                    .cloned()
            });
        let found = key
            .as_ref()
            .and_then(|k| lots.remove(k))
            .filter(|_| !position.symbol.is_empty() && position.bought.is_none());
        let Some(mut found) = found else {
            // Held, and the transactions say nothing of it: said, not passed over (Isaac, 2026-12-05).
            if !position.symbol.is_empty()
                && position.bought.is_none()
                && !done.contains(&position.symbol.as_str())
            {
                missing.push(position.symbol.clone());
            }
            out.positions.push(like);
            continue;
        };
        done.push(position.symbol.as_str());
        // A positions file with several rows for the symbol: their sum is what is held.
        let held: f64 = positions
            .positions
            .iter()
            .filter(|p| p.symbol == position.symbol)
            .filter_map(|p| p.quantity)
            .sum::<f64>()
            .max(held);
        let cost_held: Option<f64> = positions
            .positions
            .iter()
            .filter(|p| p.symbol == position.symbol)
            .map(|p| p.cost)
            .sum();
        let mut sum: f64 = found.iter().map(|l| l.quantity).sum();
        let symbol = &position.symbol;
        // More held than the transactions bought, and something sold in
        // them: what was held before they begin is the oldest, so a sale
        // took from that first. Worked out again with that earlier stock in
        // front; what is left of it is the lot without a day.
        let key = key.unwrap_or_default();
        let own: Vec<Trade> = trades.iter().filter(|t| t.symbol == key).cloned().collect();
        let earlier = held - own.iter().map(|t| t.quantity).sum::<f64>();
        if sum < held - 1e-6 * held.abs().max(1.0)
            && earlier > 1e-9
            && own.iter().any(|t| t.quantity < 0.0)
            && own.iter().all(|t| t.date.is_some())
            && open_lots(&own).remove(&key).as_ref() == Some(&found)
        {
            let mut seeded = own.clone();
            seeded.push(Trade {
                line: 0,
                symbol: key.clone(),
                name: String::new(),
                date: None,
                quantity: earlier,
                amount: None,
                price: None,
                currency: None,
                asset_type: String::new(),
                moved: true,
                value: None,
                split: false,
            });
            let mut again = open_lots(&seeded).remove(&key).unwrap_or_default();
            if again
                .first()
                .is_some_and(|l| l.date.is_none() && l.cost.is_none())
            {
                again.remove(0);
            }
            found = again;
            sum = found.iter().map(|l| l.quantity).sum();
        }
        if sum > held + 1e-6 * held.abs().max(1.0) {
            // More than is held: the oldest go, as a sale not in the file would have taken them.
            let mut over = sum - held;
            while over > 1e-9 {
                let Some(first) = found.first_mut() else {
                    break;
                };
                if first.quantity <= over + 1e-9 {
                    over -= first.quantity;
                    found.remove(0);
                } else {
                    let left = first.quantity - over;
                    first.cost = first.cost.map(|c| c * left / first.quantity);
                    first.quantity = left;
                    over = 0.0;
                }
            }
            out.notes.push(format!(
                "{symbol}: the transactions come to {}, more than the {} held, so the oldest purchases were taken as sold.",
                plain(sum),
                plain(held)
            ));
            sum = found.iter().map(|l| l.quantity).sum();
        }
        let short = held - sum;
        // Lots that came with no cost (shares moved in) share what the
        // position's cost leaves over the others', where all is accounted for.
        if short.abs() <= 1e-6 * held.abs().max(1.0) && found.iter().any(|l| l.cost.is_none()) {
            let known: f64 = found.iter().filter_map(|l| l.cost).sum();
            let bare: f64 = found
                .iter()
                .filter(|l| l.cost.is_none())
                .map(|l| l.quantity)
                .sum();
            if let Some(left) = cost_held.map(|all| all - known).filter(|c| *c > 0.0) {
                for lot in found.iter_mut().filter(|l| l.cost.is_none()) {
                    lot.cost = Some(left * lot.quantity / bare);
                }
            }
        }
        out.positions
            .extend(found.iter().map(|lot| lot_row(&like, lot)));
        if short > 1e-6 * held.abs().max(1.0) {
            // What the transactions do not reach: one lot without a day.
            let known: Option<f64> = found.iter().map(|l| l.cost).sum();
            out.positions.push(FileRow {
                quantity: Some(short),
                cost: cost_held
                    .zip(known)
                    .map(|(all, lots)| all - lots)
                    .filter(|c| *c > 0.0),
                bought: None,
                value: None,
                ..like.clone()
            });
            out.notes.push(format!(
                "{symbol}: the transactions explain {} of {}. The rest is one lot without a date: they begin after it was bought.",
                plain(sum),
                plain(held)
            ));
        } else {
            out.notes.push(format!(
                "{symbol}: {} lot{} from the transactions.",
                found.len(),
                if found.len() == 1 { "" } else { "s" }
            ));
        }
    }
    missing.dedup();
    for symbol in missing.into_iter().rev() {
        out.notes.insert(
            0,
            format!(
                "{symbol}: nothing in the transactions. It comes in as one lot without a date: it was bought before they begin, or was transferred in."
            ),
        );
    }
    out
}

// MARK: A file laid out in sections

/// One table of a file that holds several, each row saying which it is of
/// (a broker's activity statement: "Open Positions,Data,...",
/// "Trades,Data,...").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ImportSection {
    pub name: String,
    /// The section's heading row and its rows of data, without the two
    /// cells that name the section and the kind of row.
    pub table: ImportTable,
}

/// The tables of a file laid out in sections: the first cell of every row
/// names its section and the second says whether the row is its heading,
/// data or a total. Empty for any other file. A section with two headings
/// (trades of shares, then of currencies) is two tables.
pub fn sections(bytes: &[u8]) -> Vec<ImportSection> {
    let text = decode(bytes);
    let rows = cells(&text, separator(&text));
    let kinds = ["header", "data", "total", "subtotal"];
    let marked = rows
        .iter()
        .filter(|r| r.len() >= 2 && kinds.contains(&r[1].to_lowercase().as_str()))
        .count();
    let filled = rows.iter().filter(|r| !r.is_empty()).count();
    let headers = rows
        .iter()
        .filter(|r| r.len() >= 2 && r[1].eq_ignore_ascii_case("header"))
        .count();
    if headers < 2 || marked * 10 < filled * 6 {
        return Vec::new();
    }
    // The day the statement is of: the end of its period, where it says.
    let dated = |text: &str| -> Option<i64> {
        let words: Vec<&str> = text
            .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
            .filter(|w| !w.is_empty())
            .collect();
        words
            .windows(3)
            .filter_map(|three| date(&three.join(" "), None))
            .next_back()
            .or_else(|| words.iter().rev().find_map(|w| date(w, None)))
    };
    let period = rows
        .iter()
        .filter(|r| r.len() >= 4 && r[1].eq_ignore_ascii_case("data"))
        .filter(|r| r[2].to_lowercase().contains("period"))
        .find_map(|r| dated(&r[3]));
    let statement_date = period.map(dates::iso);

    let mut out: Vec<ImportSection> = Vec::new();
    for row in &rows {
        if row.len() < 3 {
            continue;
        }
        let rest = row[2..].to_vec();
        match row[1].to_lowercase().as_str() {
            "header" => out.push(ImportSection {
                name: row[0].clone(),
                table: ImportTable {
                    rows: vec![rest],
                    header: Some(0),
                    columns: 0,
                    statement_date: statement_date.clone(),
                    day_first: None,
                    subject: None,
                },
            }),
            "data" => {
                if let Some(last) = out.last_mut().filter(|s| s.name == row[0]) {
                    last.table.rows.push(rest);
                }
            }
            _ => {}
        }
    }
    for section in &mut out {
        let table = &mut section.table;
        table.columns = table.rows.iter().map(Vec::len).max().unwrap_or(0) as u32;
        let every: Vec<&str> = table.rows.iter().flatten().map(String::as_str).collect();
        table.day_first = day_first(&every);
    }
    out.retain(|s| s.table.rows.len() > 1);
    out
}

/// What a file holds for the import, whatever its layout: the positions,
/// the transactions, and what it says of each security.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ImportFile {
    /// What the account holds, or a bank's list. `None` when the file is
    /// transactions and nothing else.
    pub positions: Option<ImportTable>,
    /// Tables of transactions (or of a holding's lots).
    pub activity: Vec<ImportTable>,
    pub instruments: Vec<Instrument>,
}

/// Reads a file's bytes and finds in it what the import uses. A plain file
/// is one table, of positions or of transactions as its headings say. A
/// file in sections is looked through for each: the positions are the table
/// of holdings named for them, or the first; transactions are every table
/// with a day, a symbol and a quantity on each row; and a table with a
/// symbol and an exchange says what each security is.
/// The tables of a file that holds two or more, one under the other, each
/// with its own headings and an empty line between (a college savings
/// plan's download: what is held, then the transactions). Empty for a file
/// of one table.
fn stacked(bytes: &[u8]) -> Vec<ImportTable> {
    let text = decode(bytes);
    let rows = cells(&text, separator(&text));
    let mut blocks: Vec<Vec<Vec<String>>> = vec![Vec::new()];
    for row in rows {
        if row.iter().all(|c| c.trim().is_empty()) {
            blocks.push(Vec::new());
        } else if let Some(last) = blocks.last_mut() {
            last.push(row);
        }
    }
    let filled = |row: &Vec<String>| row.iter().filter(|c| !c.trim().is_empty()).count();
    blocks.retain(|b| b.len() >= 2 && filled(&b[0]) >= 3);
    if blocks.len() < 2 || blocks.windows(2).all(|two| two[0][0] == two[1][0]) {
        return Vec::new();
    }
    blocks
        .into_iter()
        .map(|rows| {
            let every: Vec<&str> = rows.iter().flatten().map(String::as_str).collect();
            let day_first = day_first(&every);
            let mut table = ImportTable {
                columns: rows.iter().map(Vec::len).max().unwrap_or(0) as u32,
                header: Some(0),
                statement_date: None,
                day_first,
                subject: None,
                rows,
            };
            spell_out(&mut table);
            table
        })
        .collect()
}

pub fn read_file(bytes: &[u8]) -> ImportFile {
    let found = sections(bytes);
    let tables = if found.is_empty() {
        stacked(bytes)
    } else {
        Vec::new()
    };
    if !tables.is_empty() {
        let mut out = ImportFile {
            positions: None,
            activity: Vec::new(),
            instruments: Vec::new(),
        };
        for table in tables {
            let mapping = suggest(&table);
            let has = |field| mapping.column(field).is_some();
            if mapping.kind == ImportKind::Balance {
                // The account's cash, listed beside its trades: nothing of
                // it is a holding, but what was paid into it is income.
                if let Some(paid) = paid_into_cash(&table, &mapping) {
                    out.activity.push(paid);
                }
            } else if mapping.kind == ImportKind::Activity {
                out.activity.push(table);
            } else if out.positions.is_none()
                && mapping.kind == ImportKind::Holdings
                && (has(ImportField::Quantity) || has(ImportField::Value))
            {
                out.positions = Some(table);
            }
        }
        if out.positions.is_some() || !out.activity.is_empty() {
            return out;
        }
    }
    if found.is_empty() {
        let table = read(bytes);
        let activity = suggest(&table).kind == ImportKind::Activity;
        return ImportFile {
            positions: (!activity).then(|| table.clone()),
            activity: if activity { vec![table] } else { Vec::new() },
            instruments: Vec::new(),
        };
    }
    let mut out = ImportFile {
        positions: None,
        activity: Vec::new(),
        instruments: Vec::new(),
    };
    let mut holdings: Vec<&ImportSection> = Vec::new();
    // What was paid, from the sections that list it: a day, a description
    // that begins with the symbol ("ABC(US0000000000) Cash Dividend ..."),
    // and an amount. Written out as a table of transactions of its own.
    let mut paid: Vec<Vec<String>> = Vec::new();
    for section in &found {
        let table = &section.table;
        let titled = section.name.to_lowercase();
        let word = if titled.contains("withholding") || titled.contains("tax") {
            Some("Withholding Tax")
        } else if titled.contains("dividend") {
            Some("Dividend")
        } else if titled == "interest" || titled.ends_with(" interest") {
            Some("Interest")
        } else {
            None
        };
        let names = headings(table, table.header);
        let at = |words: &[&str]| {
            names
                .iter()
                .position(|n| words.iter().any(|w| has_word(n, w)))
        };
        if let (Some(word), Some(day), Some(what), Some(amount), None) = (
            word,
            at(&["date"]),
            at(&["description"]),
            at(&["amount"]),
            at(&["symbol", "quantity"]),
        ) {
            let currency = at(&["currency"]);
            for (_, row) in data_rows(table, table.header) {
                let cell = |c: usize| row.get(c).map_or("", |c| c.trim());
                if row
                    .iter()
                    .any(|c| c.trim().to_lowercase().starts_with("total"))
                    || date(cell(day), None).is_none()
                {
                    continue;
                }
                // The symbol: what stands before the first bracket, where
                // that is one word.
                let symbol = cell(what)
                    .split_once('(')
                    .map(|(before, _)| before.trim())
                    .filter(|s| !s.is_empty() && s.len() <= 12 && !s.contains(' '))
                    .unwrap_or("");
                paid.push(vec![
                    cell(day).to_string(),
                    word.to_string(),
                    symbol.to_string(),
                    cell(what).to_string(),
                    String::new(),
                    cell(amount).to_string(),
                    currency.map_or("", cell).to_string(),
                ]);
            }
            continue;
        }
        let names = headings(table, table.header);
        let column = |words: &[&str]| {
            names
                .iter()
                .position(|name| words.iter().any(|w| has_word(name, w)))
        };
        let mapping = suggest(table);
        let has = |field| mapping.column(field).is_some();
        // Rows of what was charged or paid for a trade (a table of fees, of
        // tax, of dividends) have a day, a symbol and a quantity too, and
        // are not trades: taken for them, every purchase would count twice.
        let beside_trades = [
            "fee",
            "tax",
            "commission",
            "dividend",
            "interest",
            "accrual",
            "lending",
            "summary",
        ]
        .iter()
        .any(|w| titled.contains(w));
        if mapping.kind == ImportKind::Activity && has(ImportField::Symbol) && !beside_trades {
            out.activity.push(table.clone());
        } else if mapping.kind == ImportKind::Holdings
            && has(ImportField::Symbol)
            && has(ImportField::Quantity)
            && (has(ImportField::Value) || has(ImportField::Cost))
        {
            holdings.push(section);
        } else if let (Some(symbol), Some(exchange)) = (
            column(&["symbol"]),
            column(&["listing exch", "listing exchange", "exchange"]),
        ) {
            // What each security is: its name, its exchange, its symbol there.
            let name = column(&["description", "name"]);
            let listed = column(&["underlying", "local symbol", "ticker"]);
            for (_, row) in data_rows(table, table.header) {
                let at = |c: Option<usize>| {
                    c.and_then(|c| row.get(c))
                        .map(|c| c.trim())
                        .unwrap_or("")
                        .to_string()
                };
                let key = normalize_key(&at(Some(symbol)));
                if !key.is_empty() {
                    out.instruments.push(Instrument {
                        symbol: key,
                        name: at(name),
                        exchange: at(Some(exchange)),
                        listed_as: at(listed),
                    });
                }
            }
        }
    }
    // The positions: the table named for them, else the first that reads as holdings.
    out.positions = holdings
        .iter()
        .find(|s| {
            let name = s.name.to_lowercase();
            name.contains("position") || name.contains("holding")
        })
        .or(holdings.first())
        .map(|s| s.table.clone());
    if !paid.is_empty() {
        let mut rows = vec![[
            "Date",
            "Action",
            "Symbol",
            "Description",
            "Quantity",
            "Amount",
            "Currency",
        ]
        .map(String::from)
        .to_vec()];
        rows.extend(paid);
        let like = out.positions.as_ref().or(out.activity.first());
        out.activity.push(ImportTable {
            columns: 7,
            header: Some(0),
            statement_date: like.and_then(|t| t.statement_date.clone()),
            day_first: like.and_then(|t| t.day_first),
            subject: None,
            rows,
        });
    }
    out
}

/// The dividends and interest among the rows of an account's cash, where a
/// file lists the cash in a table of its own and says what each row was in
/// words ("DIV: ABC.XLON.GB @ GBP 0.41", "Cash Account Interest"), as a
/// table of transactions. A row that takes a dividend back ("Reversal of
/// DIV: ...") takes one such dividend out. `None` where there are none.
fn paid_into_cash(table: &ImportTable, mapping: &ImportMapping) -> Option<ImportTable> {
    let names: Vec<String> = headings(table, table.header)
        .iter()
        .map(|n| matchable(n))
        .collect();
    let at = |words: &[&str]| names.iter().position(|n| words.contains(&n.trim()));
    let (day, what, amount) = (
        mapping.column(ImportField::Date)?,
        at(&["details", "description", "transaction", "narrative", "text"])?,
        at(&["amount", "value"])?,
    );
    let mut rows: Vec<Vec<String>> = Vec::new();
    for (_, row) in data_rows(table, table.header) {
        let cell = |c: usize| row.get(c).map_or("", |c| c.trim());
        let text = cell(what);
        let lower = text.to_lowercase();
        if let Some(of) = lower.strip_prefix("reversal of ") {
            // The latest such dividend of that amount is taken back.
            let back = rows.iter().rposition(|r| {
                r[3].to_lowercase() == of
                    && number(&r[5], mapping.decimal_comma)
                        .zip(number(cell(amount), mapping.decimal_comma))
                        .is_some_and(|(a, b)| (a + b).abs() < 0.005)
            });
            if let Some(back) = back {
                rows.remove(back);
            }
            continue;
        }
        let word = if lower.starts_with("div:") || lower.contains("dividend") {
            "Dividend"
        } else if lower.contains("interest") {
            "Interest"
        } else {
            continue;
        };
        // "DIV: ABC.XLON.GB @ ...": the symbol is what stands before the
        // first dot.
        let symbol = text
            .split_once(':')
            .map(|(_, after)| after.trim())
            .and_then(|after| after.split(['.', ' ']).next())
            .filter(|s| {
                word == "Dividend"
                    && !s.is_empty()
                    && s.len() <= 8
                    && s.chars()
                        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
            })
            .unwrap_or("");
        rows.push(vec![
            cell(day).to_string(),
            word.to_string(),
            symbol.to_string(),
            text.to_string(),
            String::new(),
            cell(amount).to_string(),
            String::new(),
        ]);
    }
    if rows.is_empty() {
        return None;
    }
    rows.insert(
        0,
        [
            "Date",
            "Action",
            "Symbol",
            "Description",
            "Quantity",
            "Amount",
            "Currency",
        ]
        .map(String::from)
        .to_vec(),
    );
    Some(ImportTable {
        columns: 7,
        header: Some(0),
        statement_date: table.statement_date.clone(),
        day_first: mapping.day_first.or(table.day_first),
        subject: None,
        rows,
    })
}

/// A table of transactions and how it is to be read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ImportActivity {
    pub table: ImportTable,
    pub mapping: ImportMapping,
}

/// Puts tables of transactions that have the same headings together as one
/// (a year's download each, given together), its rows in the order of their
/// days, the most recent first, so that what is shown is all that was found. A row
/// that an earlier table already had, cell for cell, is left out: downloads
/// whose periods overlap would count a purchase twice. Tables with headings
/// of their own stay as they are.
pub fn stitch(activity: &[ImportActivity]) -> Vec<ImportActivity> {
    let heading = |a: &ImportActivity| -> Vec<String> {
        a.mapping
            .header
            .and_then(|h| a.table.rows.get(h as usize))
            .map(|row| row.iter().map(|c| c.trim().to_lowercase()).collect())
            .unwrap_or_default()
    };
    let mut out: Vec<ImportActivity> = Vec::new();
    let mut headings: Vec<Vec<String>> = Vec::new();
    for one in activity {
        let own = heading(one);
        let at = headings
            .iter()
            .position(|h| !own.is_empty() && *h == own && one.mapping.kind == ImportKind::Activity);
        let rows: Vec<Vec<String>> = data_rows(&one.table, one.mapping.header)
            .map(|(_, row)| row.clone())
            .collect();
        match at {
            Some(at) => {
                let into = &mut out[at];
                let known: std::collections::HashSet<Vec<String>> =
                    into.table.rows.iter().skip(1).cloned().collect();
                into.table
                    .rows
                    .extend(rows.into_iter().filter(|row| !known.contains(row)));
                into.table.statement_date = into
                    .table
                    .statement_date
                    .clone()
                    .max(one.table.statement_date.clone());
                into.table.day_first = into.table.day_first.or(one.table.day_first);
                into.mapping.day_first = into.mapping.day_first.or(one.mapping.day_first);
            }
            None => {
                // Headings first and the rows under them, whatever stood above.
                let mut table = one.table.clone();
                let mut mapping = one.mapping.clone();
                if let Some(h) = one.mapping.header {
                    let top = one.table.rows.get(h as usize).cloned().unwrap_or_default();
                    table.rows = std::iter::once(top).chain(rows).collect();
                    table.header = Some(0);
                    mapping.header = Some(0);
                }
                headings.push(own);
                out.push(ImportActivity { table, mapping });
            }
        }
    }
    for one in &mut out {
        let Some(column) = one.mapping.column(ImportField::Date) else {
            continue;
        };
        if one.mapping.header != Some(0) || one.mapping.kind != ImportKind::Activity {
            continue;
        }
        let order = one.mapping.day_first.or(one.table.day_first);
        let day = |row: &Vec<String>| row.get(column).and_then(|c| date(c, order));
        let top = one.table.rows.remove(0);
        // By day, the most recent first (Isaac, 2026-12-05), what has none
        // last; rows of a day stay in the order given.
        one.table
            .rows
            .sort_by_key(|row| day(row).map_or((1, 0), |d| (0, -d)));
        one.table.rows.insert(0, top);
        one.table.columns = one.table.rows.iter().map(Vec::len).max().unwrap_or(0) as u32;
    }
    out
}

/// What the import makes of the files given: the positions as read with
/// their mapping (if there are any), with the lots that the transactions
/// give put in place of each holding's one row.
pub fn assemble(
    positions: Option<&ImportExtract>,
    activity: &[ImportActivity],
    instruments: &[Instrument],
) -> ImportExtract {
    let mut all: Vec<Trade> = Vec::new();
    let mut skipped: Vec<SkippedRow> = Vec::new();
    let mut problems: Vec<String> = Vec::new();
    let mut paid: Vec<Paid> = Vec::new();
    for ImportActivity { table, mapping } in activity {
        let missing = mapping.missing();
        if mapping.kind == ImportKind::Balance || !missing.is_empty() {
            problems.push(
                missing
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "A file given as transactions is a bank's list.".into()),
            );
            continue;
        }
        paid.extend(payments(table, mapping));
        let (found, left) = trades(table, mapping);
        // Each file's rows keep their place among the others'.
        let base = all.len() as u32 * 100_000;
        all.extend(found.into_iter().map(|t| Trade {
            line: t.line + base,
            ..t
        }));
        skipped.extend(left);
    }
    if all.is_empty() && activity.is_empty() {
        return positions.cloned().unwrap_or_default();
    }
    let mut out = with_trades(positions, &all, instruments);
    // Rows of transactions left out are not listed one by one: a statement
    // has hundreds that are no purchase or sale. Their count is said.
    if !skipped.is_empty() {
        out.notes.push(format!(
            "{} of the transactions' rows {} no purchase or sale and {} left out.",
            skipped.len(),
            if skipped.len() == 1 { "was" } else { "were" },
            if skipped.len() == 1 { "was" } else { "were" }
        ));
    }
    out.problems.extend(problems);
    out.payments = paid;
    out
}

/// What the app holds in an account, as a positions file would say it: a
/// row for each holding with a symbol, of all it has there and what that
/// cost. This is what transactions given by themselves are fitted to.
pub fn held_in_app(view: &PortfolioView, account: &str) -> ImportExtract {
    let here = |lot: &&crate::valuation::LotView| {
        lot.account.trim().eq_ignore_ascii_case(account.trim()) && !lot.fee
    };
    let mut out = ImportExtract {
        partial: true,
        ..ImportExtract::default()
    };
    for holding in view
        .holdings
        .iter()
        .filter(|h| !h.debt && !h.key.is_empty())
    {
        let lots: Vec<_> = holding.lots.iter().filter(here).collect();
        let quantity: f64 = lots.iter().filter_map(|l| l.quantity).sum();
        if lots.is_empty() || quantity <= 0.0 {
            continue;
        }
        out.positions.push(FileRow {
            line: 0,
            symbol: normalize_key(&holding.key),
            label: holding.key.clone(),
            name: holding.name.clone(),
            quantity: Some(quantity),
            cost: lots.iter().map(|l| l.cost_basis).sum(),
            bought: None,
            price: None,
            value: None,
            currency: Some(holding.currency.clone()).filter(|c| !c.is_empty()),
            asset_type: holding.asset_type.clone(),
            note: String::new(),
            bond: false,
            maturity: None,
            coupon: None,
            google: None,
        });
    }
    out
}

/// Leaves the app's own lots alone where the files know no better: a
/// holding of the same quantity whose lots in the app all have their day
/// and cost, or more of them than the files could date (the transactions
/// begin later than an earlier import's did). Its rows become the app's
/// lots as they are, so nothing is proposed for it.
fn keep_better(view: &PortfolioView, account: &str, out: &mut ImportExtract) {
    for holding in view.holdings.iter().filter(|h| !h.key.is_empty()) {
        let key = normalize_key(&holding.key);
        let places: Vec<usize> = (0..out.positions.len())
            .filter(|at| {
                let row = &out.positions[*at];
                row.symbol == key || row.google.as_deref() == Some(key.as_str())
            })
            .collect();
        let Some(first) = places.first().copied() else {
            continue;
        };
        if places
            .iter()
            .any(|at| out.positions[*at].quantity.is_none())
        {
            continue;
        }
        let lots: Vec<_> = holding
            .lots
            .iter()
            .filter(|l| l.account.trim().eq_ignore_ascii_case(account.trim()) && !l.fee)
            .filter(|l| l.quantity.is_some())
            .collect();
        let sum = |dated: bool| -> f64 {
            lots.iter()
                .filter(|l| !dated || l.purchase_date.is_some())
                .filter_map(|l| l.quantity)
                .sum()
        };
        let file = |dated: bool| -> f64 {
            places
                .iter()
                .map(|at| &out.positions[*at])
                .filter(|row| !dated || row.bought.is_some())
                .filter_map(|row| row.quantity)
                .sum()
        };
        let near = |a: f64, b: f64| (a - b).abs() <= 1e-6 * a.abs().max(1.0);
        // Also where the files say nothing of its lots at all (Isaac,
        // 2026-12-05: lots the app has and the transactions do not are no
        // cause for alarm): the app's stand.
        if lots.is_empty() || !near(sum(false), file(false)) {
            continue;
        }
        let complete = lots
            .iter()
            .all(|l| l.purchase_date.is_some() && l.cost_basis.is_some());
        if !complete && file(true) >= sum(true) - 1e-9 {
            continue;
        }
        let like = out.positions[first].clone();
        for at in places.iter().rev() {
            out.positions.remove(*at);
        }
        let rows: Vec<FileRow> = lots
            .iter()
            .map(|lot| FileRow {
                quantity: lot.quantity,
                cost: lot.cost_basis,
                bought: lot.purchase_date.clone(),
                value: None,
                ..like.clone()
            })
            .collect();
        let at = first.min(out.positions.len());
        out.positions.splice(at..at, rows);
    }
}

/// What the files given come to, for an account of the app's.
///
/// - Positions alone: as they are read.
/// - Positions and transactions: each holding's lots from the transactions.
/// - Transactions alone: fitted to what the app holds in the account, so
///   that its holdings gain their lots; what the transactions leave held
///   that the app does not have there is left alone. Into an account the
///   app has nothing in, what they leave held is offered, to be checked.
///
/// In every case a holding whose lots the app already knows as well or
/// better is left as it is.
pub fn merge(
    view: &PortfolioView,
    account: &str,
    positions: Option<&ImportExtract>,
    activity: &[ImportActivity],
    instruments: &[Instrument],
) -> ImportExtract {
    let mut out = match positions {
        Some(positions) => assemble(Some(positions), activity, instruments),
        None => {
            let app = held_in_app(view, account);
            let alone = assemble(None, activity, instruments);
            if app.positions.is_empty() {
                alone
            } else {
                let mut fitted = assemble(Some(&app), activity, instruments);
                // What the transactions leave held that the app has not in
                // the account is left alone (Isaac, 2026-12-05): they are
                // fitted to what is held, and say nothing new of it. Only an
                // account with nothing in the app takes them as they are.
                fitted
                    .notes
                    .retain(|n| !n.contains("nothing in the transactions"));
                fitted.problems.extend(
                    alone
                        .problems
                        .iter()
                        .filter(|p| !p.contains("leave nothing held"))
                        .cloned(),
                );
                fitted.partial = true;
                fitted
            }
        }
    };
    keep_better(view, account, &mut out);
    out
}

// MARK: Income in the transactions

/// The payments a table of transactions lists: rows whose action says
/// dividend, interest, distribution, coupon or capital gain, with money
/// coming in. A row of tax withheld on the same day from the same thing is
/// taken off its payment. Interest paid out (on a margin loan) is no income.
pub fn payments(table: &ImportTable, mapping: &ImportMapping) -> Vec<Paid> {
    if mapping.kind != ImportKind::Activity || mapping.column(ImportField::Action).is_none() {
        return Vec::new();
    }
    let cell = |row: &Vec<String>, field: ImportField| -> String {
        mapping
            .column(field)
            .and_then(|c| row.get(c))
            .map(|c| c.trim().to_string())
            .unwrap_or_default()
    };
    let mut out: Vec<Paid> = Vec::new();
    let mut taxes: Vec<(String, String, f64)> = Vec::new();
    for (line, row) in data_rows(table, mapping.header) {
        if not_done(row, mapping) {
            continue;
        }
        let action = folded(&cell(row, ImportField::Action));
        let says = |words: &[&str]| words.iter().any(|w| action.contains(w));
        let Some(amount) = number(&cell(row, ImportField::Amount), mapping.decimal_comma) else {
            continue;
        };
        let Some(day) = date(&cell(row, ImportField::Date), mapping.day_first)
            .or_else(|| other_day(row, mapping))
            .map(dates::iso)
        else {
            continue;
        };
        let symbol = listed_symbol(
            &normalize_key(&cell(row, ImportField::Symbol)),
            &cell(row, ImportField::AssetType),
        );
        let symbol = mapping
            .renamed(&symbol, &cell(row, ImportField::Name))
            .unwrap_or(symbol);
        // What the user said of the word comes first: income, or not.
        let said = mapping.said(&action);
        if said.is_some_and(|means| means != ImportAction::Income) {
            continue;
        }
        if says(&[
            "tax",
            "withh",
            "kallskatt",
            "belasting",
            "steuer",
            "impot",
            "ritenuta",
            "rit.",
        ]) {
            taxes.push((symbol, day, amount.abs()));
            continue;
        }
        // "Reinvest Shares" is the purchase; "Reinvest Dividend" the payment.
        if says(&["reinvest shares", "buy", "sell", "sold", "bought"]) || amount <= 0.0 {
            continue;
        }
        // Brokers shorten it: "Qual Div Reinvest", "Non-Qualified Div".
        let word = |wanted: &[&str]| {
            action
                .split(|c: char| !c.is_alphanumeric())
                .any(|w| wanted.contains(&w))
        };
        let kind = if says(&["cap gain", "capital gain"]) {
            "Capital gain"
        } else if says(&["dividend", "distribution", "utdelning", "provento"])
            || word(&["div", "divs", "dist"])
        {
            "Dividend"
        } else if says(&["interest", "coupon", "interet", "interes", "zinsen"])
            || word(&["rente", "ranta", "cedola"])
        {
            "Interest"
        } else if said == Some(ImportAction::Income) {
            "Dividend"
        } else {
            continue;
        };
        out.push(Paid {
            line,
            symbol,
            date: day,
            amount,
            kind: kind.to_string(),
            name: cell(row, ImportField::Name),
        });
    }
    for (symbol, day, tax) in taxes {
        if let Some(paid) = out
            .iter_mut()
            .find(|p| p.symbol == symbol && p.date == day && p.amount > tax)
        {
            paid.amount -= tax;
        }
    }
    out
}

/// What the transactions' payments would add to one holding.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ImportIncome {
    pub holding_id: String,
    pub title: String,
    /// Every payment of the holding once these are added: what is recorded
    /// already and the new ones, ready to be saved.
    pub payments: Vec<crate::valuation::Distribution>,
    /// How many of them are new, and what they come to.
    pub added: u32,
    pub total: f64,
    /// What one unit pays over a year, worked out from the last year's
    /// dividends, where the holding has no estimate of its own yet.
    pub dividend: Option<f64>,
    /// The months those dividends came in; empty for every month.
    pub pay_months: Vec<u32>,
    /// For cash that pays every month (a money market fund, a savings
    /// account): the yearly rate its latest month's payment comes to on
    /// what is held now, in percent, where it has no estimate yet.
    #[serde(default)]
    #[cfg_attr(feature = "ffi", uniffi(default = None))]
    pub yield_pct: Option<f64>,
}

/// What becomes of one payment the files list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum ImportPaidFate {
    /// Recorded on a holding the app has in the account.
    Added,
    /// The app has it already: the same day and amount.
    Recorded,
    /// Its holding is not in the app yet and is among the import's changes:
    /// recorded once that change is taken.
    WithItsHolding,
    /// Nothing in the account to record it on.
    LeftOut,
}

/// One payment of the files as the list of changes shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ImportPaidLine {
    /// The holding's name in the app, or what the file calls what paid.
    pub title: String,
    /// `YYYY-MM-DD`.
    pub date: String,
    pub amount: f64,
    /// `Dividend`, `Interest` or `Capital gain`.
    pub kind: String,
    pub fate: ImportPaidFate,
}

/// The payments of an import, holding by holding, and how many could not be
/// placed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ImportIncomeFound {
    pub holdings: Vec<ImportIncome>,
    /// Every payment of the files, one by one, with what becomes of it.
    #[serde(default)]
    #[cfg_attr(feature = "ffi", uniffi(default = []))]
    pub lines: Vec<ImportPaidLine>,
    /// Payments for something the app does not hold (sold since, or not
    /// taken in), or interest with nowhere to go.
    pub left_out: u32,
}

/// Fits the payments the transactions list to the app's holdings. One the
/// app has already (the same day and amount) is not added again. Interest
/// with no symbol goes to the account's cash, where the account has just one
/// holding of cash. Where a holding has no estimate of its income and the
/// payments cover most of a year, what one unit pays in a year is worked out
/// from the last twelve months of dividends, leaving out any that stands
/// far above the others (a special dividend), over what is held now.
pub fn income(view: &PortfolioView, account: &str, extract: &ImportExtract) -> ImportIncomeFound {
    let here = |h: &&HoldingView| {
        h.lots
            .iter()
            .any(|l| l.account.trim().eq_ignore_ascii_case(account.trim()))
    };
    let cash: Vec<&HoldingView> = view
        .holdings
        .iter()
        .filter(here)
        .filter(|h| h.asset_type.eq_ignore_ascii_case("cash") && !h.debt)
        .collect();
    // What the file calls it, and what the app keeps it under where a row of
    // the import says (a symbol put right for Google).
    let known_as = |symbol: &str| -> Vec<String> {
        let mut names = vec![symbol.to_string()];
        names.extend(
            extract
                .positions
                .iter()
                .filter(|row| row.label == symbol || row.symbol == symbol)
                .flat_map(|row| [Some(row.symbol.clone()), row.google.clone()])
                .flatten(),
        );
        names
    };
    let holding_of = |paid: &Paid| -> Option<&HoldingView> {
        if paid.symbol.is_empty() {
            return (cash.len() == 1).then(|| cash[0]);
        }
        let names = known_as(&paid.symbol);
        // Kept under its symbol; or under its symbol and the account's name,
        // as a second account's holding of the same thing is; or under its
        // name, as one held at a typed price may be.
        let named = normalize_key(&paid.name);
        let same = |h: &&HoldingView| {
            let key = normalize_key(&h.key);
            names
                .iter()
                .any(|n| key == *n || key.starts_with(&format!("{n} (")))
                || (!named.is_empty() && (key == named || normalize_key(&h.name) == named))
        };
        let near = |h: &&HoldingView| names.iter().any(|n| bare(&h.key) == bare(n));
        view.holdings
            .iter()
            .filter(here)
            .find(same)
            .or_else(|| view.holdings.iter().filter(here).find(near))
    };
    let mut found: Vec<ImportIncome> = Vec::new();
    let mut left_out = 0;
    let mut lines: Vec<ImportPaidLine> = Vec::new();
    for paid in &extract.payments {
        let Some(holding) = holding_of(paid) else {
            left_out += 1;
            // A holding this import brings in has its payments once it is there.
            let coming = !paid.symbol.is_empty()
                && extract
                    .positions
                    .iter()
                    .any(|row| row.symbol == paid.symbol || row.label == paid.symbol);
            lines.push(ImportPaidLine {
                title: [&paid.symbol, &paid.name]
                    .into_iter()
                    .find(|t| !t.is_empty())
                    .cloned()
                    .unwrap_or_else(|| "The account's cash".to_string()),
                date: paid.date.clone(),
                amount: paid.amount,
                kind: paid.kind.clone(),
                fate: if coming {
                    ImportPaidFate::WithItsHolding
                } else {
                    ImportPaidFate::LeftOut
                },
            });
            continue;
        };
        let at = match found.iter().position(|f| f.holding_id == holding.id) {
            Some(at) => at,
            None => {
                found.push(ImportIncome {
                    holding_id: holding.id.clone(),
                    title: if holding.name.is_empty() {
                        holding.key.clone()
                    } else {
                        holding.name.clone()
                    },
                    payments: holding.distributions.clone(),
                    added: 0,
                    total: 0.0,
                    dividend: None,
                    pay_months: Vec::new(),
                    yield_pct: None,
                });
                found.len() - 1
            }
        };
        let entry = &mut found[at];
        let there = entry
            .payments
            .iter()
            .any(|d| d.date == paid.date && (d.amount - paid.amount).abs() < 0.005);
        lines.push(ImportPaidLine {
            title: entry.title.clone(),
            date: paid.date.clone(),
            amount: paid.amount,
            kind: paid.kind.clone(),
            fate: if there {
                ImportPaidFate::Recorded
            } else {
                ImportPaidFate::Added
            },
        });
        if there {
            continue;
        }
        entry.payments.push(crate::valuation::Distribution {
            date: paid.date.clone(),
            amount: paid.amount,
            kind: paid.kind.clone(),
            note: account.to_string(),
        });
        entry.added += 1;
        entry.total += paid.amount;
    }
    for entry in &mut found {
        entry.payments.sort_by(|a, b| a.date.cmp(&b.date));
        let Some(holding) = view.holdings.iter().find(|h| h.id == entry.holding_id) else {
            continue;
        };
        let estimated = holding.dividend.is_some()
            || holding.yield_pct.is_some()
            || holding.income_monthly.is_some()
            || holding.bond.is_some();
        if estimated || holding.quantity <= 0.0 {
            continue;
        }
        // Cash that pays month after month (a money market fund, whose
        // balance and rate both move): the latest month's payment says
        // most about what it pays now. A year's worth at that pace, over
        // what is held today.
        if holding.asset_type.eq_ignore_ascii_case("cash") && !holding.debt {
            let mut months: std::collections::BTreeMap<i64, f64> = Default::default();
            for paid in &entry.payments {
                let kind = paid.kind.to_lowercase();
                if !(kind.contains("dividend") || kind.contains("interest")) {
                    continue;
                }
                let (Some(year), Some(month)) = (
                    paid.date.get(..4).and_then(|y| y.parse::<i64>().ok()),
                    paid.date.get(5..7).and_then(|m| m.parse::<i64>().ok()),
                ) else {
                    continue;
                };
                *months.entry(year * 12 + month).or_default() += paid.amount;
            }
            let worth = holding.quantity * holding.price.unwrap_or(1.0);
            if let Some((&latest, &paid)) = months.iter().next_back() {
                // A rhythm: the two months before it paid too.
                let steady =
                    months.contains_key(&(latest - 1)) && months.contains_key(&(latest - 2));
                let rate = paid * 12.0 / worth * 100.0;
                if steady && worth > 0.0 && rate > 0.0 && rate <= 25.0 {
                    entry.yield_pct = Some((rate * 100.0).round() / 100.0);
                }
            }
            continue;
        }
        if holding.price_source.as_deref() != Some("ticker") {
            continue;
        }
        let dividends: Vec<(i64, f64)> = entry
            .payments
            .iter()
            .filter(|d| d.kind.eq_ignore_ascii_case("dividend"))
            .filter_map(|d| Some((dates::parse_iso(&d.date)?, d.amount)))
            .collect();
        let (Some(first), Some(last)) = (
            dividends.iter().map(|d| d.0).min(),
            dividends.iter().map(|d| d.0).max(),
        ) else {
            continue;
        };
        // A pace to go by (a bond fund pays every month, most shares every
        // quarter): what one unit got in its latest payments, at that pace
        // for a year. Each payment is over what was held on its day, as far
        // as the lots' days say, so that a holding added to since is not
        // made to look as if it paid less.
        let held_on = |day: i64| {
            let then: f64 = holding
                .lots
                .iter()
                .filter(|l| {
                    l.purchase_date
                        .as_deref()
                        .and_then(dates::parse_iso)
                        .is_none_or(|bought| bought <= day)
                })
                .filter_map(|l| l.quantity)
                .sum();
            if then > 0.0 {
                then
            } else {
                holding.quantity
            }
        };
        let mut by_month: std::collections::BTreeMap<i64, f64> = Default::default();
        for (day, amount) in &dividends {
            let iso = dates::iso(*day);
            let (Some(year), Some(month)) = (
                iso.get(..4).and_then(|y| y.parse::<i64>().ok()),
                iso.get(5..7).and_then(|m| m.parse::<i64>().ok()),
            ) else {
                continue;
            };
            *by_month.entry(year * 12 + month - 1).or_default() += amount / held_on(*day);
        }
        let middle = |mut values: Vec<f64>| {
            values.sort_by(|a, b| a.total_cmp(b));
            let half = values.len() / 2;
            if values.len() % 2 == 1 {
                values[half]
            } else {
                (values[half - 1] + values[half]) / 2.0
            }
        };
        if let Some(&latest) = by_month.keys().next_back() {
            let at = |back: i64| by_month.get(&(latest - back)).copied();
            let paced = if let (Some(a), Some(b), Some(c)) = (at(0), at(1), at(2)) {
                // Every month: the middle one of the last three, twelve times.
                Some((middle(vec![a, b, c]) * 12.0, Vec::new()))
            } else if at(1).is_none() && at(2).is_none() && at(3).is_some() {
                // Every quarter: the last four at most, and the months they come in.
                let quarters: Vec<f64> = (0..4).filter_map(|q| at(q * 3)).collect();
                let months = (0..4)
                    .map(|q| ((latest - q * 3).rem_euclid(12) + 1) as u32)
                    .collect::<std::collections::BTreeSet<u32>>();
                Some((middle(quarters) * 4.0, months.into_iter().collect()))
            } else {
                None
            };
            if let Some((yearly, months)) = paced.filter(|(yearly, _)| *yearly > 0.0) {
                entry.dividend = Some((yearly * 10_000.0).round() / 10_000.0);
                entry.pay_months = months;
                continue;
            }
        }
        // Most of a year of them, or there is no saying what a year pays.
        if last - first < 240 {
            continue;
        }
        let mut year: Vec<(i64, f64)> = dividends
            .iter()
            .filter(|d| d.0 > last - 365)
            .copied()
            .collect();
        let mut sizes: Vec<f64> = year.iter().map(|d| d.1).collect();
        sizes.sort_by(|a, b| a.total_cmp(b));
        let median = sizes[sizes.len() / 2];
        year.retain(|d| d.1 <= median * 3.0);
        let paid: f64 = year.iter().map(|d| d.1).sum();
        if paid <= 0.0 {
            continue;
        }
        entry.dividend = Some((paid / holding.quantity * 10_000.0).round() / 10_000.0);
        let mut months: Vec<u32> = year
            .iter()
            .filter_map(|d| dates::iso(d.0).get(5..7)?.parse().ok())
            .collect();
        months.sort_unstable();
        months.dedup();
        if months.len() < 12 {
            entry.pay_months = months;
        }
    }
    // Nothing new to record and nothing to estimate: nothing to do. A
    // holding whose payments are all there already still gets its estimate.
    found.retain(|f| f.added > 0 || f.dividend.is_some() || f.yield_pct.is_some());
    ImportIncomeFound {
        holdings: found,
        lines,
        left_out,
    }
}

/// A lot given for a holding beside the files: typed, or from a lot
/// details download.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct LotGiven {
    /// `YYYY-MM-DD`.
    pub bought: String,
    pub quantity: f64,
    /// What the whole lot cost.
    pub cost: Option<f64>,
}

/// What lots given for a holding are, where the user has said.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum LotsReading {
    /// A list of the holding's lots that includes ones already known from
    /// the transactions: those are passed over, the rest are new.
    WithKnown,
    /// Only what was missing: every one of them is a lot not yet known.
    OnlyMissing,
}

/// How lots given for a holding were taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum LotsFit {
    /// Put in: `note` says how.
    Placed,
    /// They can be read two ways that give different lots: the user is to
    /// say which ([`LotsReading`]). Nothing is changed.
    Ask,
    /// They cannot be this holding's: `note` says why. Nothing is changed.
    Refused,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct LotsPlaced {
    pub extract: ImportExtract,
    pub fit: LotsFit,
    pub note: String,
}

/// Puts lots given for a holding into what the files made of it. `key` is
/// its symbol, or its name where it has none.
///
/// A lot details download usually lists every lot of the holding, also the
/// ones the transactions already gave, and sometimes only what the user
/// knows was missing; nothing in it says which. So:
/// - lots that add up to the whole holding are its lots: they take the
///   place of every row of it;
/// - otherwise a lot of the same day and quantity as one already known is
///   that lot, and is passed over; what is left goes in place of what has
///   no date, and where it is less than that, the rest stays one lot without
///   a date;
/// - where lots match known ones and yet all of them would also fit in what
///   has no date, both readings hold and the user is asked;
/// - more than there is room for is refused, with the figures.
pub fn place_lots(
    extract: &ImportExtract,
    key: &str,
    lots: &[LotGiven],
    reading: Option<LotsReading>,
) -> LotsPlaced {
    let answer =
        |fit: LotsFit, note: String, extract: ImportExtract| LotsPlaced { extract, fit, note };
    let refuse = |note: String| answer(LotsFit::Refused, note, extract.clone());
    let short = |n: f64| {
        let text = format!("{n:.6}");
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    };
    let places: Vec<usize> = extract
        .positions
        .iter()
        .enumerate()
        .filter(|(_, row)| {
            let own = if row.symbol.is_empty() {
                &row.name
            } else {
                &row.symbol
            };
            (own == key || own.ends_with(&format!(":{key}"))) && row.quantity.is_some()
        })
        .map(|(at, _)| at)
        .collect();
    let lots: Vec<&LotGiven> = lots.iter().filter(|l| l.quantity > 0.0).collect();
    let (Some(&first), false) = (places.first(), lots.is_empty()) else {
        return refuse(format!("{key} is not among the holdings here"));
    };
    let quantity = |at: usize| extract.positions[at].quantity.unwrap_or(0.0);
    let held: f64 = places.iter().map(|at| quantity(*at)).sum();
    let near = |a: f64, b: f64| (a - b).abs() <= 1e-6 * held.abs().max(1.0);
    let (dated, undated): (Vec<usize>, Vec<usize>) = places
        .iter()
        .partition(|at| extract.positions[**at].bought.is_some());
    let open: f64 = undated.iter().map(|at| quantity(*at)).sum();
    let given: f64 = lots.iter().map(|l| l.quantity).sum();

    // Which of the lots given are ones already known: the same day and
    // quantity, one for one; then, day by day, where what is left of the
    // day adds up to the same on both sides (an order filled in two parts
    // is one lot in some downloads and two in others).
    let mut known_left: Vec<usize> = dated.clone();
    let mut is_known = vec![false; lots.len()];
    for (index, lot) in lots.iter().enumerate() {
        if let Some(found) = known_left.iter().position(|at| {
            extract.positions[*at].bought.as_deref() == Some(lot.bought.as_str())
                && near(quantity(*at), lot.quantity)
        }) {
            known_left.remove(found);
            is_known[index] = true;
        }
    }
    let mut days: Vec<&str> = lots.iter().map(|l| l.bought.as_str()).collect();
    days.sort_unstable();
    days.dedup();
    for day in days {
        let theirs: f64 = lots
            .iter()
            .zip(&is_known)
            .filter(|(l, known)| !**known && l.bought == day)
            .map(|(l, _)| l.quantity)
            .sum();
        let ours: f64 = known_left
            .iter()
            .filter(|at| extract.positions[**at].bought.as_deref() == Some(day))
            .map(|at| quantity(*at))
            .sum();
        if theirs > 0.0 && ours > 0.0 && near(theirs, ours) {
            for (lot, known) in lots.iter().zip(is_known.iter_mut()) {
                if lot.bought == day {
                    *known = true;
                }
            }
            known_left.retain(|at| extract.positions[*at].bought.as_deref() != Some(day));
        }
    }
    let known = is_known.iter().filter(|k| **k).count();
    let fresh: Vec<&LotGiven> = lots
        .iter()
        .zip(&is_known)
        .filter(|(_, known)| !**known)
        .map(|(l, _)| *l)
        .collect();
    let fresh_sum: f64 = fresh.iter().map(|l| l.quantity).sum();

    // Rows for lots, after the holding's own row; `rest` stays without a date.
    let model = extract.positions[*undated.first().unwrap_or(&first)].clone();
    let rows_for = |put: &[&LotGiven], rest: f64, rest_cost: Option<f64>| {
        let mut rows: Vec<FileRow> = put
            .iter()
            .map(|lot| FileRow {
                quantity: Some(lot.quantity),
                cost: lot.cost,
                bought: Some(lot.bought.clone()),
                value: None,
                ..model.clone()
            })
            .collect();
        if rest > 1e-6 * held.abs().max(1.0) {
            rows.push(FileRow {
                quantity: Some(rest),
                cost: rest_cost.filter(|c| *c > 0.0),
                bought: None,
                value: None,
                ..model.clone()
            });
        }
        rows
    };
    let cost_of = |rows: &[usize]| -> Option<f64> {
        rows.iter()
            .map(|at| extract.positions[*at].cost)
            .sum::<Option<f64>>()
    };
    let cost_given = |put: &[&LotGiven]| put.iter().map(|l| l.cost).sum::<Option<f64>>();
    let replace = |taken: &[usize], rows: Vec<FileRow>| {
        let mut out = extract.clone();
        let at = taken.iter().copied().min().unwrap_or(first);
        for index in taken.iter().rev() {
            out.positions.remove(*index);
        }
        let at = at.min(out.positions.len());
        out.positions.splice(at..at, rows);
        out
    };
    let count = |n: usize| format!("{n} lot{}", if n == 1 { "" } else { "s" });

    // All of them in place of what has no date.
    let as_missing = || {
        let rest_cost = cost_of(&undated).zip(cost_given(&lots)).map(|(a, b)| a - b);
        answer(
            LotsFit::Placed,
            format!("{key}: {}", count(lots.len())),
            replace(&undated, rows_for(&lots, open - given, rest_cost)),
        )
    };
    // Those not already known in place of what has no date.
    let as_rest = || {
        let rest_cost = cost_of(&undated)
            .zip(cost_given(&fresh))
            .map(|(a, b)| a - b);
        answer(
            LotsFit::Placed,
            format!(
                "{key}: {} already known from the transactions, {} new",
                count(known),
                count(fresh.len())
            ),
            replace(&undated, rows_for(&fresh, open - fresh_sum, rest_cost)),
        )
    };
    let missing_fits = given <= open || near(given, open);
    let rest_fits = fresh_sum <= open || near(fresh_sum, open);

    if given > held && !near(given, held) {
        return refuse(format!(
            "{key}: the lots add up to {}, more than the {} held, so they are not used",
            short(given),
            short(held)
        ));
    }
    // The whole holding, lot for lot: these are its lots, whatever the
    // transactions made of it.
    if near(given, held) && reading != Some(LotsReading::OnlyMissing) {
        return answer(
            LotsFit::Placed,
            format!("{key}: {}, all of it", count(lots.len())),
            replace(&places, rows_for(&lots, 0.0, None)),
        );
    }
    if open <= 1e-6 * held.abs().max(1.0) {
        return refuse(format!("{key} has nothing without a date here"));
    }
    match reading {
        Some(LotsReading::OnlyMissing) if missing_fits => as_missing(),
        Some(LotsReading::OnlyMissing) => refuse(format!(
            "{key}: the lots add up to {}; only {} is without a date",
            short(given),
            short(open)
        )),
        Some(LotsReading::WithKnown) | None if known == 0 && missing_fits => as_missing(),
        Some(LotsReading::WithKnown) if rest_fits => as_rest(),
        None if known > 0 && rest_fits && missing_fits => answer(
            LotsFit::Ask,
            format!(
                "{key}: {} of these {} the transactions already gave",
                known,
                if known == 1 {
                    "is the same as a lot"
                } else {
                    "are the same as lots"
                }
            ),
            extract.clone(),
        ),
        None if known > 0 && rest_fits => as_rest(),
        _ if known > 0 => refuse(format!(
            "{key}: besides {} the transactions already gave, the lots add up to {}; only {} is without a date",
            count(known),
            short(fresh_sum),
            short(open)
        )),
        _ => refuse(format!(
            "{key}: the lots add up to {}; {} is without a date and {} is held, and none of them is a lot the transactions gave",
            short(given),
            short(open),
            short(held)
        )),
    }
}

// MARK: What the list of changes asks about

/// The kind the user chose for a row of the file, by the row's symbol or,
/// where it has none, its name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct KindSaid {
    pub key: String,
    pub preset: ImportPreset,
}

/// What a row goes by among the changes: its symbol, or its name where it
/// has none (a college savings plan's portfolio).
pub fn row_key(row: &FileRow) -> String {
    if row.symbol.is_empty() {
        row.name.clone()
    } else {
        row.symbol.clone()
    }
}

/// Cash has no lots to ask for: it earns no return on its price, so when it
/// came makes no difference. A bank account, a deposit, a money market fund
/// (as the user said, else as the row reads), or anything whose asset type
/// is cash.
pub fn is_cash(row: &FileRow, said: &[KindSaid]) -> bool {
    let key = row_key(row);
    let kind = said
        .iter()
        .find(|k| k.key == key)
        .map(|k| k.preset)
        .unwrap_or_else(|| preset_of(row));
    matches!(
        kind,
        ImportPreset::Bank | ImportPreset::MoneyMarket | ImportPreset::Deposit
    ) || row.asset_type.to_lowercase().contains("cash")
}

/// A holding some of which came in without a day of purchase.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ImportUndated {
    /// Its symbol, or its name where it has none.
    pub symbol: String,
    /// Empty where the name is what it goes by.
    pub name: String,
    /// How much of it has no day.
    pub quantity: f64,
}

/// The holdings of a reading that have something without a day of
/// purchase, in the file's order, with how much: what the user is asked,
/// once, to type lots or give lot details for. Cash is not among them.
pub fn undated(extract: &ImportExtract, said: &[KindSaid]) -> Vec<ImportUndated> {
    let mut out: Vec<ImportUndated> = Vec::new();
    for row in &extract.positions {
        let key = row_key(row);
        let Some(quantity) = row.quantity else {
            continue;
        };
        if row.bought.is_some() || key.is_empty() || is_cash(row, said) {
            continue;
        }
        match out.iter_mut().find(|u| u.symbol == key) {
            Some(known) => known.quantity += quantity,
            None => out.push(ImportUndated {
                symbol: key,
                name: if row.symbol.is_empty() {
                    String::new()
                } else {
                    row.name.clone()
                },
                quantity,
            }),
        }
    }
    out
}

/// The same, of the holdings the import would change. A holding the app
/// already has as the files have it is not asked about: its undated lot is
/// the app's own, of before this import, and may not be in the files at all
/// (transactions of one month say nothing of what was bought years ago).
pub fn undated_changing(
    extract: &ImportExtract,
    said: &[KindSaid],
    proposals: &[ImportProposal],
) -> Vec<ImportUndated> {
    let changing: Vec<String> = proposals
        .iter()
        .filter(|p| p.change != ImportChange::Same)
        .filter_map(|p| extract.positions.get(p.position? as usize))
        .map(row_key)
        .collect();
    undated(extract, said)
        .into_iter()
        .filter(|u| changing.contains(&u.symbol))
        .collect()
}

/// True while some holding of the reading has no lot to its name: a row
/// with a quantity and no day it was bought, or no cost. Cash does not count.
pub fn lots_missing(extract: &ImportExtract, said: &[KindSaid]) -> bool {
    extract.positions.iter().any(|row| {
        row.quantity.is_some()
            && (row.bought.is_none() || row.cost.is_none())
            && !is_cash(row, said)
    })
}

/// A date from the table's column of dates that could be either way round,
/// when no date there settles it ("05/09/2025" where none has a figure over
/// twelve). None when one does, or when the dates are not written as
/// figures with a mark between: nothing to ask.
pub fn doubtful_date(table: &ImportTable, mapping: &ImportMapping) -> Option<String> {
    let column = mapping
        .column(ImportField::PurchaseDate)
        .or(mapping.column(ImportField::Date))?;
    let mut sample: Option<String> = None;
    for (_, row) in data_rows(table, mapping.header) {
        let Some(cell) = row.get(column) else {
            continue;
        };
        let parts: Vec<Option<u32>> = cell
            .split(['/', '-', '.'])
            .take(3)
            .map(|part| {
                let figures: String = part.chars().take_while(char::is_ascii_digit).collect();
                figures.parse().ok()
            })
            .collect();
        let [Some(a), Some(b), _] = parts[..] else {
            continue;
        };
        // A year first is no doubt at all.
        if a > 31 || b > 31 || a.to_string().len() > 2 {
            continue;
        }
        if a > 12 || b > 12 {
            return None;
        }
        if a != b && sample.is_none() {
            sample = Some(cell.clone());
        }
    }
    sample
}

/// A lot as the user typed it on the list of changes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct LotTyped {
    /// The day as typed.
    pub date: String,
    /// The same as `YYYY-MM-DD`, where the app could read it (dates are
    /// typed in the format chosen in the app).
    pub bought: Option<String>,
    pub quantity: String,
    /// What the whole lot cost. May be empty.
    pub cost: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum LotsTyped {
    /// The lots, to be placed (`place_lots`). None where every row was empty.
    Lots { lots: Vec<LotGiven> },
    /// Why they cannot be used, in words for the user.
    Refused { reason: String },
}

/// Checks the lots typed for a holding of which `open` has no day: every
/// row with something on it needs a date and a quantity, and together they
/// may not be more than what is open. `example` is a date as the app
/// writes one, for the message. Rows left empty are passed over.
pub fn typed_lots(rows: &[LotTyped], open: f64, example: &str) -> LotsTyped {
    let refused = |reason: String| LotsTyped::Refused { reason };
    let plain = |n: f64| {
        let text = format!("{n:.6}");
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    };
    let mut lots = Vec::new();
    for row in rows {
        let day = row.date.trim();
        if day.is_empty() && row.quantity.trim().is_empty() {
            continue;
        }
        let Some(bought) = row.bought.clone().filter(|b| dates::parse_iso(b).is_some()) else {
            let what = if day.is_empty() {
                "A lot has no date".to_string()
            } else {
                format!("{day} is not a date")
            };
            return refused(format!("{what}. Write it like {example}."));
        };
        let Some(quantity) = number(&row.quantity, None).filter(|q| *q > 0.0) else {
            return refused("Each lot needs its quantity.".into());
        };
        lots.push(LotGiven {
            bought,
            quantity,
            cost: number(&row.cost, None).filter(|c| *c > 0.0),
        });
    }
    let total: f64 = lots.iter().map(|l| l.quantity).sum();
    if total > open + 1e-6 * open.max(1.0) {
        return refused(format!(
            "These add up to {}; only {} is without a date.",
            plain(total),
            plain(open)
        ));
    }
    LotsTyped::Lots { lots }
}

/// Sets how much of something is held, where the user knows and the files
/// do not say (transactions with no positions beside them). `key` is its
/// symbol, or its name where it has none. More than the rows come to: the
/// rest is one lot without a day. Fewer: what has no day goes first, then
/// the oldest lots, as a sale the transactions do not show would have taken
/// them.
pub fn held_now(extract: &ImportExtract, key: &str, quantity: f64) -> ImportExtract {
    let mut out = extract.clone();
    let of = |row: &FileRow| {
        let own = if row.symbol.is_empty() {
            &row.name
        } else {
            &row.symbol
        };
        normalize_key(own) == normalize_key(key) && row.quantity.is_some()
    };
    let places: Vec<usize> = (0..out.positions.len())
        .filter(|at| of(&out.positions[*at]))
        .collect();
    let Some(first) = places.first().copied() else {
        return out;
    };
    let have: f64 = places
        .iter()
        .filter_map(|at| out.positions[*at].quantity)
        .sum();
    if quantity > have + 1e-9 {
        let more = quantity - have;
        match places
            .iter()
            .find(|at| out.positions[**at].bought.is_none())
        {
            Some(at) => {
                let row = &mut out.positions[*at];
                row.quantity = row.quantity.map(|q| q + more);
                row.cost = None;
            }
            None => {
                let mut row = out.positions[first].clone();
                row.quantity = Some(more);
                row.cost = None;
                row.bought = None;
                row.value = None;
                // After the holding's last row, so the lots stay together.
                let last = places.last().copied().unwrap_or(first);
                out.positions.insert(last + 1, row);
            }
        }
    } else if quantity < have - 1e-9 {
        let mut over = have - quantity.max(0.0);
        // What has no day first, then by day, oldest first.
        let mut order = places.clone();
        order.sort_by(|a, b| out.positions[*a].bought.cmp(&out.positions[*b].bought));
        let mut gone: Vec<usize> = Vec::new();
        for at in order {
            if over <= 1e-9 {
                break;
            }
            let row = &mut out.positions[at];
            let has = row.quantity.unwrap_or(0.0);
            if has <= over + 1e-9 {
                over -= has;
                gone.push(at);
            } else {
                let left = has - over;
                row.cost = row.cost.map(|c| c * left / has);
                row.quantity = Some(left);
                over = 0.0;
            }
        }
        gone.sort_unstable();
        for at in gone.into_iter().rev() {
            out.positions.remove(at);
        }
    }
    out
}

// MARK: What would change

/// What taking a row of the file would do to the account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum ImportChange {
    /// Something the app does not have: a new holding.
    Add,
    /// The app has the holding, and not in this account: a first lot here.
    AddHere,
    /// More of it than the app has in this account: a lot for the difference.
    More,
    /// Less of it than the app has: something was sold, and the file cannot
    /// say which lot or for how much. Always confirmed by the user.
    Less,
    /// In the app's account and not in the file: sold out, or held somewhere
    /// the file does not cover. Always confirmed by the user.
    Gone,
    /// An amount held as a value (cash): the value is set.
    SetValue,
    /// The file has the holding's lots, each with its day, and they are not
    /// the lots the app has: the app's lots in this account are replaced by
    /// the file's.
    Lots,
    /// The same quantity, and the file says what the app does not know: it
    /// is a bond, with a day it matures. Taking it records that.
    Bond,
    /// The same in both.
    Same,
}

/// One change put to the user.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ImportProposal {
    pub change: ImportChange,
    /// The row of the file it comes from, by its place in `ImportExtract.positions`.
    /// `None` for `Gone`, which comes from no row.
    pub position: Option<u32>,
    /// The holding in the app it is about. `None` for `Add`.
    pub holding_id: Option<String>,
    /// What to call it on the list.
    pub title: String,
    /// The quantity, or for `SetValue` the value, the app has in the account.
    pub from: Option<f64>,
    /// And what the file has.
    pub to: Option<f64>,
    /// True when the change must be agreed to row by row and is not ticked
    /// to start with: anything that takes away, and anything the app has
    /// news of that is later than the file.
    pub confirm: bool,
    /// Why, in a line for the user. Empty when there is nothing to say.
    pub caution: String,
}

/// A symbol as it is compared: without the exchange a spreadsheet or a
/// broker may put before or after it (`NASDAQ:AAPL`, `AAPL.O` is left as it
/// is: a dot may be part of a symbol).
fn bare(symbol: &str) -> String {
    let upper = normalize_key(symbol);
    upper.rsplit(':').next().unwrap_or(&upper).to_string()
}

/// The quantity, cost and latest news the app has of a holding in an
/// account. The news is its latest purchase there, or the day its value was
/// last confirmed, whichever is later.
fn held(holding: &HoldingView, account: &str) -> (f64, Option<f64>, Option<i64>) {
    let lots: Vec<_> = holding
        .lots
        .iter()
        .filter(|l| l.account.trim().eq_ignore_ascii_case(account.trim()))
        .collect();
    let quantity = lots.iter().filter_map(|l| l.quantity).sum();
    let cost = lots
        .iter()
        .all(|l| l.cost_basis.is_some())
        .then(|| lots.iter().filter_map(|l| l.cost_basis).sum());
    let news = lots
        .iter()
        .filter_map(|l| l.purchase_date.as_deref().and_then(dates::parse_iso))
        .chain(holding.reviewed.as_deref().and_then(dates::parse_iso))
        .max();
    (quantity, cost, news)
}

fn differs(a: f64, b: f64) -> bool {
    (a - b).abs() > 1e-6 * a.abs().max(b.abs()).max(1.0)
}

/// Compares a holdings file with what the app has in `account` and says
/// what taking it would change. `statement` is the day the file is of (from
/// the file, or as the user said), `YYYY-MM-DD`: where the app has later
/// news of a holding than that, the change is flagged and left unticked.
///
/// Rows of the file with the same symbol are lots of one holding and are
/// compared together.
pub fn reconcile(
    view: &PortfolioView,
    account: &str,
    extract: &ImportExtract,
    statement: Option<&str>,
) -> Vec<ImportProposal> {
    let statement = statement.and_then(dates::parse_iso);
    let in_account = |holding: &HoldingView| {
        holding
            .lots
            .iter()
            .any(|l| l.account.trim().eq_ignore_ascii_case(account.trim()))
    };
    // Which holding of the app a row is: by symbol, else by name.
    let find = |position: &FileRow| -> Option<&HoldingView> {
        let by = |text: &str, exact: bool| {
            let wanted = if exact {
                normalize_key(text)
            } else {
                bare(text)
            };
            (!wanted.is_empty())
                .then(|| {
                    let matches = |h: &&HoldingView| {
                        let same = |own: &str| {
                            (if exact { normalize_key(own) } else { bare(own) }) == wanted
                        };
                        same(&h.key) || (exact && same(&h.name))
                    };
                    // One in this account before one elsewhere.
                    view.holdings
                        .iter()
                        .filter(matches)
                        .find(|h| in_account(h))
                        .or_else(|| view.holdings.iter().find(matches))
                })
                .flatten()
        };
        // By its symbol; by the one Google has for it, which is what the
        // app keeps it under once it has been looked up; else by its name.
        by(&position.symbol, false)
            .or_else(|| by(position.google.as_deref()?, false))
            .or_else(|| by(&position.name, true))
    };
    let stale = |news: Option<i64>| -> Option<String> {
        let (news, statement) = (news?, statement?);
        (news > statement).then(|| {
            format!(
                "The app has news of this from {}, after the file's {}.",
                dates::iso(news),
                dates::iso(statement)
            )
        })
    };

    let mut out: Vec<ImportProposal> = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    let mut done: Vec<usize> = Vec::new();
    for (index, position) in extract.positions.iter().enumerate() {
        if done.contains(&index) {
            continue;
        }
        // The other rows of the same thing: its lots.
        let same = |other: &FileRow| {
            if position.symbol.is_empty() {
                other.symbol.is_empty() && other.name.eq_ignore_ascii_case(&position.name)
            } else {
                other.symbol == position.symbol
            }
        };
        let rows: Vec<usize> = (index..extract.positions.len())
            .filter(|i| same(&extract.positions[*i]))
            .collect();
        done.extend(&rows);
        let title = if position.symbol.is_empty() {
            position.name.clone()
        } else if position.name.is_empty() {
            // Words in the symbol's column ("Cash & Cash Investments") as the file wrote them.
            if has_ticker(position) || position.label.is_empty() {
                position.symbol.clone()
            } else {
                position.label.clone()
            }
        } else {
            format!("{} · {}", position.symbol, position.name)
        };
        let total = |pick: fn(&FileRow) -> Option<f64>| -> Option<f64> {
            let found: Vec<f64> = rows
                .iter()
                .filter_map(|i| pick(&extract.positions[*i]))
                .collect();
            (!found.is_empty()).then(|| found.iter().sum())
        };
        let quantity = total(|p| p.quantity);
        let value = total(|p| p.value);
        let found = find(position);
        if let Some(holding) = found {
            seen.push(holding.id.as_str());
        }
        let mut proposal = ImportProposal {
            change: ImportChange::Add,
            position: Some(index as u32),
            holding_id: found.map(|h| h.id.clone()),
            title,
            from: None,
            to: quantity,
            confirm: false,
            caution: String::new(),
        };
        match (found, quantity) {
            (None, _) => {
                proposal.to = quantity.or(value);
            }
            // Held as an amount: the value is what is compared.
            (Some(holding), None) => {
                // In its own currency, as the file has it.
                let now = holding.price.map(|price| price * holding.quantity);
                proposal.from = now;
                proposal.to = value;
                proposal.change = match (now, value) {
                    (Some(a), Some(b)) if !differs(a, b) => ImportChange::Same,
                    _ => ImportChange::SetValue,
                };
                if proposal.change == ImportChange::SetValue {
                    if let Some(why) = stale(held(holding, account).2) {
                        proposal.confirm = true;
                        proposal.caution = why;
                    }
                }
            }
            (Some(holding), Some(quantity)) => {
                let (have, _, news) = held(holding, account);
                // Nothing here yet is no figure to show.
                proposal.from = in_account(holding).then_some(have);
                // Rows with their days are the holding's lots in full. Where
                // the app's lots here are not those, they are replaced.
                // Some with a day and the rest without (transactions that
                // do not reach back all the way) are lots too: what has no
                // day counts as one lot, in the file and in the app.
                let dated = rows.iter().any(|i| extract.positions[*i].bought.is_some());
                let together = |lots: Vec<(String, i64)>| -> Vec<(String, i64)> {
                    let loose: i64 = lots.iter().filter(|l| l.0.is_empty()).map(|l| l.1).sum();
                    let mut out: Vec<_> = lots.into_iter().filter(|l| !l.0.is_empty()).collect();
                    if loose != 0 {
                        out.push((String::new(), loose));
                    }
                    out.sort();
                    out
                };
                let in_file: Vec<(String, i64)> = rows
                    .iter()
                    .map(|i| &extract.positions[*i])
                    .map(|p| {
                        (
                            p.bought.clone().unwrap_or_default(),
                            (p.quantity.unwrap_or(0.0) * 1e6).round() as i64,
                        )
                    })
                    .collect();
                let in_app: Vec<(String, i64)> = holding
                    .lots
                    .iter()
                    .filter(|l| l.account.trim().eq_ignore_ascii_case(account.trim()))
                    .map(|l| {
                        (
                            l.purchase_date.clone().unwrap_or_default(),
                            (l.quantity.unwrap_or(0.0) * 1e6).round() as i64,
                        )
                    })
                    .collect();
                let in_file = together(in_file);
                let in_app = together(in_app);
                proposal.change = if !in_account(holding) {
                    ImportChange::AddHere
                } else if dated && in_file != in_app {
                    ImportChange::Lots
                } else if !differs(have, quantity) {
                    ImportChange::Same
                } else if quantity > have {
                    ImportChange::More
                } else {
                    ImportChange::Less
                };
                // The same quantity, held at a price typed by hand, and worth
                // something else in the file: the price is brought up to date.
                // (This is also what puts right a bond first taken at a price
                // for a hundred.)
                if proposal.change == ImportChange::Same
                    && holding.price_source.as_deref() == Some("manual")
                {
                    let in_app = holding.price.map(|price| price * have);
                    if let (Some(now), Some(file)) = (in_app, value) {
                        if (now - file).abs() > 0.005 * now.abs().max(file.abs()).max(1.0) {
                            proposal.change = ImportChange::SetValue;
                            proposal.from = Some(now);
                            proposal.to = Some(file);
                        }
                    }
                }
                // What the app holds as a plain value and the file knows for a
                // bond: said on the row, whatever else changes, and a change
                // of its own where nothing else does.
                if let (None, Some(terms)) = (&holding.bond, terms_of(position)) {
                    let says = format!(
                        "The file says it is a bond that matures on {}{}: taking this records it, so the app knows when it matures and what it pays.",
                        terms.maturity_date,
                        terms
                            .coupon_pct
                            .map_or(String::new(), |c| format!(" and pays {c}% a year"))
                    );
                    if matches!(proposal.change, ImportChange::Same | ImportChange::SetValue) {
                        proposal.change = ImportChange::Bond;
                    }
                    proposal.caution = says;
                }
                if proposal.change == ImportChange::Lots {
                    let (was, now) = (in_app.len(), in_file.len());
                    let before = std::mem::take(&mut proposal.caution);
                    proposal.caution = format!(
                        "The app has {was} lot{} of this here and the file {now}, each with its day and cost: taking it puts the file's in their place.",
                        if was == 1 { "" } else { "s" }
                    );
                    if !before.is_empty() {
                        proposal.caution = format!("{} {before}", proposal.caution);
                    }
                    // Less in all than the app has is asked about, as ever.
                    if quantity < have && differs(have, quantity) {
                        proposal.confirm = true;
                        proposal
                            .caution
                            .push_str(" The file has less in all, and no sale is recorded.");
                    }
                }
                if proposal.change == ImportChange::Less {
                    proposal.confirm = true;
                    proposal.caution = "The file has less than the app. It cannot say which lot was sold or for how much: taking it shortens the oldest lots and records no sale.".into();
                }
                if !matches!(proposal.change, ImportChange::Same) {
                    if let Some(why) = stale(news) {
                        proposal.confirm = true;
                        proposal.caution = if proposal.caution.is_empty() {
                            why
                        } else {
                            format!("{why} {}", proposal.caution)
                        };
                    }
                }
            }
        }
        out.push(proposal);
    }
    // Lots say nothing of what is not among them. A file of lots (every row
    // has its day), or one read for a holding by name, adds detail to the
    // holdings it has: one it leaves out keeps what the account's own file
    // gave it, and is never put up as gone (Isaac, 2026-12-04). Only a file
    // of positions, a row to each holding without days, is the whole account.
    let one_holding = extract.partial
        || (!extract.positions.is_empty() && extract.positions.iter().all(|p| p.bought.is_some()));
    // What the app has in the account and the file does not mention.
    for holding in view
        .holdings
        .iter()
        .filter(|h| in_account(h) && !one_holding)
    {
        if seen.contains(&holding.id.as_str()) {
            continue;
        }
        let (have, _, news) = held(holding, account);
        if have == 0.0 {
            continue;
        }
        let name = if holding.name.trim().is_empty() || holding.name == holding.key {
            holding.key.clone()
        } else {
            format!("{} · {}", holding.key, holding.name)
        };
        let mut caution =
            "It is in this account in the app and not in the file. Taking this removes it from the account and records no sale.".to_string();
        if let Some(why) = stale(news) {
            caution = format!("{why} {caution}");
        }
        out.push(ImportProposal {
            change: ImportChange::Gone,
            position: None,
            holding_id: Some(holding.id.clone()),
            title: name,
            from: Some(have),
            to: Some(0.0),
            confirm: true,
            caution,
        });
    }
    out
}

// MARK: Taking a change

/// One thing done to the spreadsheet to take a change. The app does them in
/// order, with the calls it has for a holding and its lots.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
// Boxing the larger variant would not pass through the bindings.
#[allow(clippy::large_enum_variant)]
pub enum ImportStep {
    AddHolding {
        holding: crate::edits::NewHolding,
        lots: Vec<crate::edits::NewLot>,
    },
    AddLot {
        holding_id: String,
        lot: crate::edits::NewLot,
    },
    /// What is left of a lot part of which was sold, and what that part cost.
    ShortenLot {
        lot_id: String,
        quantity: f64,
        cost: Option<f64>,
    },
    DeleteLot {
        lot_id: String,
    },
    /// An amount held as a value: the value of one unit, typed by hand.
    SetPrice {
        holding_id: String,
        price: f64,
    },
    /// A holding the app has as a plain value is a bond: its terms, and its
    /// price for a hundred of face where the file gives one.
    MakeBond {
        holding_id: String,
        terms: crate::edits::BondTerms,
        price: Option<f64>,
    },
}

/// A row's terms as the app keeps a bond's. `None` without a day it matures.
/// A coupon is taken to be paid twice a year, as Treasuries and most bonds do.
fn terms_of(row: &FileRow) -> Option<crate::edits::BondTerms> {
    let coupon = row.coupon.filter(|c| *c > 0.0);
    Some(crate::edits::BondTerms {
        maturity_date: row.maturity.clone()?,
        coupon_pct: coupon,
        coupon_frequency: coupon.map(|_| 2.0),
        identifier: if has_code(&row.symbol) {
            row.symbol.clone()
        } else {
            String::new()
        },
    })
}

/// Whether a symbol is a bond's code (nine characters, or twelve), not a name.
fn has_code(symbol: &str) -> bool {
    matches!(symbol.len(), 9 | 12) && symbol.chars().all(|c| c.is_ascii_alphanumeric())
}

/// A bond's price for a hundred of face, from rows of the file: what they
/// are worth over their face.
fn price_for_hundred(rows: &[&FileRow]) -> Option<f64> {
    let face: f64 = rows.iter().filter_map(|row| row.quantity).sum();
    let value: f64 = rows.iter().filter_map(|row| row.value).sum();
    if face != 0.0 && value != 0.0 {
        Some(value / face * 100.0)
    } else {
        rows.first()?.price.map(|price| price * 100.0)
    }
}

/// The rows of the file a proposal stands for: the one it names and the
/// others of the same thing.
fn rows_of<'a>(extract: &'a ImportExtract, proposal: &ImportProposal) -> Vec<&'a FileRow> {
    let Some(first) = proposal
        .position
        .and_then(|i| extract.positions.get(i as usize))
    else {
        return Vec::new();
    };
    extract
        .positions
        .iter()
        .filter(|other| {
            if first.symbol.is_empty() {
                other.symbol.is_empty() && other.name.eq_ignore_ascii_case(&first.name)
            } else {
                other.symbol == first.symbol
            }
        })
        .collect()
}

/// Whether a row can be followed by its symbol: one word of letters and
/// figures, as an exchange lists things. Anything else (a row of cash, a
/// fund known by a long name) is held at the value the file gives.
pub fn has_ticker(row: &FileRow) -> bool {
    let symbol = row.symbol.as_str();
    row.quantity.is_some()
        && row.maturity.is_none()
        && !symbol.is_empty()
        && symbol.len() <= 12
        && symbol
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".:-/".contains(c))
}

/// What kind of holding a row of a file is brought in as: the app's presets
/// that a bank's or a broker's file can hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum ImportPreset {
    /// Followed by its symbol: Google gives its price.
    Market,
    /// Held at a value typed by hand: the file's price.
    Plain,
    /// A bond, a note or a bill: face, a day it matures, a coupon.
    Bond,
    /// A fund or an ETF of bonds: followed by its symbol like a share, of
    /// asset type Bonds, with a yield and no day it matures.
    BondFund,
    /// A money market fund: cash, in units worth one each.
    MoneyMarket,
    /// A bank account: an amount.
    Bank,
    /// A deposit or a CD: cash until a day.
    Deposit,
    /// A property, at a value typed by hand.
    RealEstate,
    /// A stake in a private fund.
    PrivateFund,
    /// A thing owned and not invested: a car, a watch. Left out of target plans.
    Personal,
    /// Money owed: a card's balance, a loan.
    Debt,
    /// Money owed on a property.
    Mortgage,
}

/// Whether a name (or a name with what a file calls its kind) is a fund or
/// an ETF of bonds: a word for bonds and a word for a fund, both. A bond by
/// itself has no word for a fund; a money market fund is looked for before.
pub fn is_bond_fund(text: &str) -> bool {
    let text = format!(
        " {} ",
        text.to_lowercase().replace(['-', ',', '.', '&'], " ")
    );
    let has = |words: &[&str]| words.iter().any(|w| text.contains(w));
    has(&[
        " bond",
        "treasur",
        " muni ",
        "municipal",
        "fixed income",
        " tips ",
        "aggregate",
        "high yield",
        " gilt",
        " t bill",
        "floating rate",
        " credit ",
    ]) && has(&[" etf", " fund", " index", " trust ", "portfolio", " ucits"])
        && !has(&["money market", "money mkt", " mmf", "money fund", "sweep"])
}

/// The kind a row most likely is, from what the file calls it and how it
/// prices it. The words are looked for in its description and its asset
/// type (Isaac, 2026-12-04: "name matching on presets"). The user may say
/// otherwise; and one taken for followed by its symbol still has to be one
/// Google knows.
pub fn preset_of(row: &FileRow) -> ImportPreset {
    let text = format!(" {} {} {} ", row.name, row.label, row.asset_type).to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| text.contains(w));
    // What is owed, by its words or by an amount below nothing.
    if has(&["mortgage", "home loan"]) {
        return ImportPreset::Mortgage;
    }
    if has(&[
        "credit card",
        " loan",
        "line of credit",
        "margin balance",
        "margin loan",
        " debt",
    ]) || (row.quantity.is_none()
        && row.value.is_some_and(|v| v < 0.0)
        && !has(&[" dollar", " cash ", " euro ", " pound", " franc ", " yen "]))
    {
        return ImportPreset::Debt;
    }
    if row.quantity.is_none() {
        return ImportPreset::Bank;
    }
    let deposit = has(&[
        "certificate of deposit",
        " cd ",
        " cds ",
        "cert dep",
        "time deposit",
        "term deposit",
    ]);
    // Before the bonds: a money market fund of Treasuries has their name in its own.
    let money = has(&[
        "money market",
        "money mkt",
        " mmf",
        "sweep",
        "money fund",
        " money ",
    ]);
    let bond_words = has(&[
        " bond",
        " note ",
        " notes ",
        " nt ",
        " bill ",
        " bills ",
        "t-bill",
        "treasur",
        "debenture",
        "muni ",
        "municipal",
        "fixed income",
    ]) && !has(&[" etf", " fund", "index"]);
    if deposit {
        ImportPreset::Deposit
    } else if money && !row.bond {
        ImportPreset::MoneyMarket
    } else if !row.bond && has_ticker(row) && is_bond_fund(&text) {
        ImportPreset::BondFund
    } else if row.bond || bond_words {
        ImportPreset::Bond
    } else if has_ticker(row) {
        ImportPreset::Market
    } else {
        ImportPreset::Plain
    }
}

/// What has to be done to take a proposal. `preset` is the kind a new
/// holding is to be, as the user chose; `None` leaves it to what the row
/// reads as ([`preset_of`]). `asset_type_typed` is the user's own word for
/// its asset type, in place of the one the kind gives. `statement` (`YYYY-MM-DD`) dates what the file gives no date.
/// Nothing for a change of `Same`.
pub fn steps(
    view: &PortfolioView,
    account: &str,
    extract: &ImportExtract,
    proposal: &ImportProposal,
    preset: Option<ImportPreset>,
    asset_type_typed: Option<&str>,
    statement: Option<&str>,
) -> Vec<ImportStep> {
    use crate::edits::{NewHolding, NewLot, PriceInput};
    // The day the file is of no longer dates a lot; kept for the callers.
    let _ = statement;
    let rows = rows_of(extract, proposal);
    let holding = proposal
        .holding_id
        .as_deref()
        .and_then(|id| view.holdings.iter().find(|h| h.id == id));
    let here =
        |lot: &&crate::valuation::LotView| lot.account.trim().eq_ignore_ascii_case(account.trim());
    let lot = |quantity: f64, bought: Option<String>, cost: Option<f64>| NewLot {
        quantity,
        // A lot whose day the file does not give has none (Isaac, 2026-12-05:
        // the file's day made it read as bought today). Without one it is
        // left out of returns and comes up as missing a detail.
        purchase_date: bought,
        cost_basis: cost.filter(|c| *c > 0.0),
        account: Some(account.to_string()),
        owner: None,
        pieces: None,
        note: None,
        planned: false,
        fee: false,
    };
    let lots_of_file = || -> Vec<NewLot> {
        let mut lots: Vec<NewLot> = rows
            .iter()
            .filter(|row| row.bought.is_some())
            .filter_map(|row| Some(lot(row.quantity?, row.bought.clone(), row.cost)))
            .collect();
        // What has no day is one lot, of all of it, at what it cost where
        // every part says.
        let undated: Vec<_> = rows
            .iter()
            .filter(|row| row.bought.is_none() && row.quantity.is_some())
            .collect();
        if !undated.is_empty() {
            let quantity: f64 = undated.iter().filter_map(|row| row.quantity).sum();
            let cost: Option<f64> = undated.iter().map(|row| row.cost).sum();
            lots.push(lot(quantity, None, cost));
        }
        lots
    };
    let mut out = Vec::new();
    match proposal.change {
        // A bond's terms alone: recorded at the end, as for any change.
        ImportChange::Same | ImportChange::Bond => {}
        ImportChange::Lots => {
            let Some(holding) = holding else { return out };
            // The file's lots in, the app's lots here out: one save of the holding.
            for lot in lots_of_file() {
                out.push(ImportStep::AddLot {
                    holding_id: holding.id.clone(),
                    lot,
                });
            }
            for lot in holding.lots.iter().filter(here) {
                out.push(ImportStep::DeleteLot {
                    lot_id: lot.id.clone(),
                });
            }
        }
        ImportChange::Add => {
            let Some(first) = rows.first() else {
                return out;
            };
            let value: f64 = rows.iter().filter_map(|row| row.value).sum();
            let quantity: f64 = rows.iter().filter_map(|row| row.quantity).sum();
            let no_quantity = rows.iter().all(|row| row.quantity.is_none());
            // What kind of holding it is to be: as the user said, else as the
            // row reads. One that cannot be what was asked falls back: a row
            // without a symbol is not followed, one without a quantity is an amount.
            use ImportPreset::*;
            let preset = match preset.unwrap_or_else(|| preset_of(first)) {
                Market | BondFund if no_quantity || first.symbol.is_empty() => Plain,
                // With no quantity it is an amount, whatever it is an amount of.
                Market | BondFund | Plain | Bond | MoneyMarket | Deposit if no_quantity => Bank,
                other => other,
            };
            let followed = matches!(preset, Market | BondFund);
            let owed = matches!(preset, Debt | Mortgage);
            // An amount: one unit, worth the lot of it. A debt is always one,
            // and so is anything with no quantity.
            let amount = preset == Bank || owed || no_quantity;
            // A bond or a deposit with its day of maturity carries its terms;
            // without one it is a plain value of that kind, to be completed.
            let bond = matches!(preset, ImportPreset::Bond | ImportPreset::Deposit)
                .then(|| terms_of(first))
                .flatten();
            let named = if first.name.is_empty() {
                first.label.clone()
            } else {
                first.name.clone()
            };
            // A symbol Google follows is the key. Anything else goes by its
            // name, with the account's when another holding has it already.
            let mut key = if followed || (!no_quantity && !first.symbol.is_empty()) {
                first.symbol.clone()
            } else {
                named.clone()
            };
            if view
                .holdings
                .iter()
                .any(|h| normalize_key(&h.key) == normalize_key(&key))
            {
                key = format!("{key} ({account})");
            }
            let unit = first
                .price
                .or((quantity != 0.0 && value != 0.0).then(|| value / quantity))
                .unwrap_or(0.0);
            let price = if followed {
                PriceInput::Ticker
            } else if bond.is_some() {
                PriceInput::Manual(price_for_hundred(&rows).unwrap_or(100.0))
            } else if amount {
                // With a quantity too (a fund's units, say): what it is worth in all.
                // What is owed is written as a figure above nothing.
                PriceInput::Manual((if value != 0.0 { value } else { unit * quantity }).abs())
            } else {
                PriceInput::Manual(unit)
            };
            let kind = asset_type(&first.asset_type);
            let (asset, subtype) = match preset {
                ImportPreset::Bond => ("Bonds", String::new()),
                ImportPreset::BondFund => ("Bonds", "Funds".to_string()),
                ImportPreset::Deposit => ("Cash", "CDs".to_string()),
                ImportPreset::MoneyMarket => ("Cash", "Money market".to_string()),
                ImportPreset::Bank => ("Cash", bank_kind(&first.asset_type).to_string()),
                ImportPreset::RealEstate => ("Real estate", String::new()),
                ImportPreset::PrivateFund => ("Private equity", "Funds".to_string()),
                ImportPreset::Personal => ("Personal", String::new()),
                ImportPreset::Debt => ("Debt", String::new()),
                ImportPreset::Mortgage => ("Debt", "Mortgage".to_string()),
                ImportPreset::Market | ImportPreset::Plain => {
                    (if kind.is_empty() { "Stocks" } else { kind }, String::new())
                }
            };
            // The user's own word for what it is, where one was typed: the
            // asset type is free text in the app, and so it is here.
            let typed = asset_type_typed.map(str::trim).filter(|t| !t.is_empty());
            out.push(ImportStep::AddHolding {
                holding: NewHolding {
                    notes: String::new(),
                    key,
                    name: Some(named)
                        .filter(|n| !n.is_empty() && !followed || !first.name.is_empty()),
                    asset_type: typed.unwrap_or(asset).to_string(),
                    subtype,
                    theme: String::new(),
                    debt: owed,
                    currency: first.currency.clone(),
                    price,
                    yield_pct: None,
                    income_monthly: None,
                    dividend: None,
                    pay_months: Vec::new(),
                    tax_kind: None,
                    not_investable: preset == Personal,
                    commitment: None,
                    contract_price: None,
                    counts_as: Vec::new(),
                    bond,
                    secured_by: None,
                },
                lots: if amount {
                    // One unit, worth the amount.
                    vec![lot(1.0, None, None)]
                } else {
                    lots_of_file()
                },
            });
        }
        ImportChange::AddHere | ImportChange::More => {
            let Some(holding) = holding else { return out };
            let have: f64 = holding
                .lots
                .iter()
                .filter(here)
                .filter_map(|l| l.quantity)
                .sum();
            let cost_here: Option<f64> = holding
                .lots
                .iter()
                .filter(here)
                .map(|l| l.cost_basis)
                .sum::<Option<f64>>();
            let file_cost: Option<f64> = rows.iter().map(|row| row.cost).sum::<Option<f64>>();
            let dated = rows.iter().any(|row| row.bought.is_some());
            if have == 0.0 && (dated || rows.len() > 1) {
                // Nothing here yet and the file has the lots: as they are.
                for lot in lots_of_file() {
                    out.push(ImportStep::AddLot {
                        holding_id: holding.id.clone(),
                        lot,
                    });
                }
            } else if let Some(to) = proposal.to {
                // One lot for the difference, at what the file's cost leaves
                // over the app's.
                let cost = file_cost
                    .zip(cost_here.or((have == 0.0).then_some(0.0)))
                    .map(|(file, app)| file - app);
                // Nothing when the app has it already: a change taken once
                // and asked for again (after a pause Google asked for).
                if to - have > 1e-9 {
                    out.push(ImportStep::AddLot {
                        holding_id: holding.id.clone(),
                        lot: lot(to - have, None, cost),
                    });
                }
            }
        }
        ImportChange::Less | ImportChange::Gone => {
            let Some(holding) = holding else { return out };
            let mut lots: Vec<_> = holding.lots.iter().filter(here).collect();
            // The oldest first; one with no date counts as the oldest.
            lots.sort_by(|a, b| a.purchase_date.cmp(&b.purchase_date));
            let have: f64 = lots.iter().filter_map(|l| l.quantity).sum();
            let mut to_go = have - proposal.to.unwrap_or(0.0);
            for lot in lots {
                let quantity = lot.quantity.unwrap_or(0.0);
                if to_go <= 1e-9 || quantity <= 0.0 {
                    continue;
                }
                if quantity <= to_go + 1e-9 {
                    out.push(ImportStep::DeleteLot {
                        lot_id: lot.id.clone(),
                    });
                    to_go -= quantity;
                } else {
                    let left = quantity - to_go;
                    out.push(ImportStep::ShortenLot {
                        lot_id: lot.id.clone(),
                        quantity: left,
                        cost: lot.cost_basis.map(|cost| cost * left / quantity),
                    });
                    to_go = 0.0;
                }
            }
        }
        ImportChange::SetValue => {
            let (Some(holding), Some(to)) = (holding, proposal.to) else {
                return out;
            };
            // Of one unit: by the file's own quantity where it has one, else
            // by all the app holds of it (an amount is one unit).
            let in_file: f64 = rows.iter().filter_map(|row| row.quantity).sum();
            let units = if in_file != 0.0 {
                in_file
            } else {
                holding.quantity
            };
            if units != 0.0 {
                out.push(ImportStep::SetPrice {
                    holding_id: holding.id.clone(),
                    // A bond's price is typed for a hundred of face.
                    price: to / units * if holding.bond.is_some() { 100.0 } else { 1.0 },
                });
            }
        }
    }
    // Whatever else the change did: a holding the app has as a plain value,
    // which the file knows for a bond, is made one.
    if let (Some(holding), Some(first)) = (holding, rows.first()) {
        if holding.bond.is_none() && proposal.change != ImportChange::Gone {
            if let Some(terms) = terms_of(first) {
                out.push(ImportStep::MakeBond {
                    holding_id: holding.id.clone(),
                    terms,
                    price: price_for_hundred(&rows),
                });
            }
        }
    }
    out
}

/// The kind of bank account in what a file, or the app for it, calls an
/// amount of money: the app's own words for the subtype. Empty when it
/// does not say.
pub fn bank_kind(file_says: &str) -> &'static str {
    let text = file_says.to_lowercase();
    if text.contains("check") || text.contains("current account") {
        "Checking"
    } else if text.contains("saving") {
        "Savings"
    } else {
        ""
    }
}

/// The app's asset type for what a file calls a kind of security. Empty
/// when the file's word says nothing the app knows.
pub fn asset_type(file_says: &str) -> &'static str {
    let text = file_says.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| text.contains(w));
    if has(&["crypto", "digital asset"]) {
        "Crypto"
    } else if has(&["cash", "money market", "sweep", "deposit"]) {
        "Cash"
    } else if has(&[
        "bond",
        "fixed income",
        "treasur",
        "note",
        "bill",
        "cd",
        "anleihe",
        "obligat",
        "obbligaz",
    ]) {
        "Bonds"
    } else if has(&[
        "equity", "stock", "etf", "fund", "adr", "share", "aktie", "fonds", "azion", "action",
    ]) {
        "Stocks"
    } else {
        ""
    }
}

// MARK: A file of several accounts

/// The column that says which account each row is of, where a file has
/// rows of more than one: headed as an account's name or number, with more
/// than one thing in it.
fn account_column(table: &ImportTable) -> Option<usize> {
    let names: Vec<String> = table
        .header
        .and_then(|h| table.rows.get(h as usize))
        .map(|row| row.iter().map(|c| matchable(c)).collect())
        .unwrap_or_default();
    [
        "account name",
        "account",
        "account number",
        "account #",
        "account no",
        "account id",
        "konto",
        "portefeuille",
        "portfolio",
    ]
    .iter()
    .filter_map(|word| names.iter().position(|n| n.trim() == *word))
    .find(|column| {
        let mut seen: Vec<&str> = Vec::new();
        for (_, row) in data_rows(table, table.header) {
            let cell = row.get(*column).map_or("", |c| c.trim());
            if !cell.is_empty() && !seen.contains(&cell) {
                seen.push(cell);
            }
        }
        seen.len() > 1
    })
}

/// The accounts whose rows the files given hold, where they hold more than
/// one's: the user says which one is being imported. Empty otherwise.
pub fn accounts_in(gathered: &ImportGathered) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let tables = gathered
        .positions
        .iter()
        .chain(gathered.activity.iter().map(|a| &a.table));
    for table in tables {
        let Some(column) = account_column(table) else {
            continue;
        };
        for (_, row) in data_rows(table, table.header) {
            let cell = row.get(column).map_or("", |c| c.trim());
            if !cell.is_empty() && !out.iter().any(|known| known == cell) {
                out.push(cell.to_string());
            }
        }
    }
    out
}

/// The files given, with only the rows of one account left in the tables
/// that hold several accounts' rows.
pub fn only_account(gathered: &ImportGathered, account: &str) -> ImportGathered {
    let keep = |table: &ImportTable| -> ImportTable {
        let Some(column) = account_column(table) else {
            return table.clone();
        };
        let first = table.header.map_or(0, |h| h as usize + 1);
        let mut out = table.clone();
        out.rows = table
            .rows
            .iter()
            .enumerate()
            .filter(|(at, row)| *at < first || row.get(column).is_some_and(|c| c.trim() == account))
            .map(|(_, row)| row.clone())
            .collect();
        out
    };
    let mut out = gathered.clone();
    out.positions = gathered.positions.as_ref().map(keep);
    for one in &mut out.activity {
        one.table = keep(&one.table);
    }
    out
}

// MARK: The files as they are given

/// A file as the user gave it: its name, what is in it, and whether it was
/// given as transactions (true) or as positions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ImportGiven {
    pub name: String,
    pub bytes: Vec<u8>,
    pub as_transactions: bool,
}

/// How much of something a file given as transactions says is held, in a
/// table of its own: a start for "Held now", for the user to put right.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ImportHint {
    /// The symbol, or the name of what has none, in capitals.
    pub key: String,
    pub quantity: f64,
    pub price: Option<f64>,
}

/// What the files given so far come to, before anything is asked.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ImportGathered {
    /// What the account holds, or a bank's list.
    pub positions: Option<ImportTable>,
    /// The name of the file the positions came from.
    pub positions_name: String,
    /// True when the positions are a bank's list that was given as
    /// transactions.
    pub bank_in_transactions: bool,
    /// The tables of transactions, those of the same headings as one.
    pub activity: Vec<ImportActivity>,
    pub activity_names: Vec<String>,
    pub instruments: Vec<Instrument>,
    pub hints: Vec<ImportHint>,
    /// Why a file was not taken, or where it went, in words for the user.
    pub problem: Option<String>,
}

/// A symbol a file's name begins with: one of the account's holdings, or a
/// short word all in capitals.
pub fn symbol_in_name(name: &str, holdings: &[String]) -> Option<String> {
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let word = stem
        .split(|c: char| !(c.is_alphanumeric() || c == '.'))
        .find(|w| !w.is_empty())?;
    let upper = word.to_uppercase();
    let held = holdings.iter().any(|key| {
        let key = key.to_uppercase();
        key == upper || key.ends_with(&format!(":{upper}"))
    });
    let capitals =
        word.chars().count() <= 6 && word == upper && word.chars().any(char::is_alphabetic);
    (held || capitals).then_some(upper)
}

/// Takes files in, whichever of the two boxes each was given in. Each is
/// looked through for both kinds of thing: its positions, where the import
/// has none yet, and its transactions. Files given as transactions give
/// only their transactions: a table of what is held in one of them is a
/// hint of how much is held and never the positions. `kept` are the setups
/// kept for the spreadsheet and `holdings` the keys of what it holds.
pub fn gather(
    before: &ImportGathered,
    files: &[ImportGiven],
    kept: &[ImportSetup],
    account: &str,
    holdings: &[String],
) -> ImportGathered {
    let mut out = before.clone();
    out.problem = None;
    let mut files: Vec<&ImportGiven> = files.iter().collect();
    files.sort_by(|a, b| a.name.cmp(&b.name));
    let named = |names: &mut Vec<String>, name: &str| {
        if !names.iter().any(|n| n == name) {
            names.push(name.to_string());
        }
    };
    for given in files {
        let name = given.name.as_str();
        let file = read_file(&given.bytes);
        let held = file
            .positions
            .filter(|table| table.rows.iter().any(|row| row.len() > 1));
        if held.is_none() && file.activity.is_empty() {
            out.problem = Some(format!(
                "{name} has no columns to read. It should be a CSV, as the bank or broker gives it."
            ));
            break;
        }
        out.instruments.extend(file.instruments.iter().cloned());
        let own_activity = !file.activity.is_empty();
        if own_activity {
            // As kept before for this account (what its words mean, which
            // way round its dates are), else as the headings say.
            out.activity
                .extend(file.activity.iter().map(|table| ImportActivity {
                    table: table.clone(),
                    mapping: setup_for(kept, account, table).unwrap_or_else(|| suggest(table)),
                }));
            named(&mut out.activity_names, name);
        }
        let Some(held) = held else {
            // Given as positions and read as transactions: said, since the
            // Positions box stays empty.
            if !given.as_transactions {
                out.problem = Some(format!(
                    "{name} reads as transactions, so it is under Transactions. If it is what the account holds, say so on the next screen under More about how the file is read."
                ));
            }
            continue;
        };
        let read = suggest(&held);
        let lots =
            read.kind == ImportKind::Holdings && read.column(ImportField::PurchaseDate).is_some();
        if given.as_transactions && !own_activity && lots {
            // A table of a holding's lots, given as transactions, is
            // purchases.
            let mut own = read;
            if own.subject.is_none() && own.column(ImportField::Symbol).is_none() {
                own.subject = symbol_in_name(name, holdings);
            }
            out.activity.push(ImportActivity {
                table: held,
                mapping: own,
            });
            named(&mut out.activity_names, name);
        } else if given.as_transactions {
            // A file with one table whose headings are not known is read as
            // transactions where it has a date and a quantity to go by.
            let forced = suggest_as(&held, Some(ImportKind::Activity));
            if !own_activity
                && forced.column(ImportField::Date).is_some()
                && forced.column(ImportField::Quantity).is_some()
            {
                out.activity.push(ImportActivity {
                    table: held,
                    mapping: forced,
                });
                named(&mut out.activity_names, name);
            } else if read.kind == ImportKind::Holdings
                && (own_activity
                    || extract(&held, &read)
                        .positions
                        .iter()
                        .any(|row| row.quantity.is_some()))
            {
                for row in extract(&held, &read).positions {
                    let Some(quantity) = row.quantity else {
                        continue;
                    };
                    let key = if row.symbol.is_empty() {
                        row.name.to_uppercase()
                    } else {
                        row.symbol.to_uppercase()
                    };
                    out.hints.retain(|h| h.key != key);
                    out.hints.push(ImportHint {
                        key,
                        quantity,
                        price: row.price,
                    });
                }
                if !own_activity {
                    out.problem = Some(format!("{name} has no transactions in it."));
                }
            } else if read.kind == ImportKind::Balance && out.positions.is_none() {
                // A bank's transactions with a running balance are
                // transactions to whoever gives them, and are read for the
                // balance whichever box they are given in.
                out.positions = Some(held);
                out.positions_name = name.to_string();
                out.bank_in_transactions = true;
            } else if !own_activity {
                // Its headings are not known: taken as transactions all the
                // same, for the user to say which column is what. Never a
                // dead end.
                out.activity.push(ImportActivity {
                    table: held,
                    mapping: forced,
                });
                named(&mut out.activity_names, name);
            }
        } else if out.positions.is_none() {
            out.positions = Some(held);
            out.positions_name = name.to_string();
        } else if !own_activity {
            out.problem = Some(format!(
                "Positions were given already ({}). Start again to give another file.",
                out.positions_name
            ));
        }
    }
    // Several files of the same headings (a year's download each) are one
    // table, in the order of their days.
    out.activity = stitch(&out.activity);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A holding of 100: two lots the transactions gave, and 40 that came
    /// from another broker with no day.
    fn partly_dated() -> ImportExtract {
        let row = |bought: Option<&str>, quantity: f64, cost: Option<f64>| FileRow {
            symbol: "ZZT".into(),
            name: "Zz Top".into(),
            quantity: Some(quantity),
            cost,
            bought: bought.map(str::to_string),
            ..FileRow::default()
        };
        ImportExtract {
            positions: vec![
                row(Some("2024-03-01"), 25.0, Some(2500.0)),
                row(Some("2024-06-01"), 35.0, Some(3900.0)),
                row(None, 40.0, Some(3000.0)),
            ],
            ..ImportExtract::default()
        }
    }

    fn given(lots: &[(&str, f64, f64)]) -> Vec<LotGiven> {
        lots.iter()
            .map(|(bought, quantity, cost)| LotGiven {
                bought: bought.to_string(),
                quantity: *quantity,
                cost: Some(*cost),
            })
            .collect()
    }

    fn lots_of(extract: &ImportExtract) -> Vec<(Option<&str>, f64)> {
        extract
            .positions
            .iter()
            .map(|r| (r.bought.as_deref(), r.quantity.unwrap_or(0.0)))
            .collect()
    }

    #[test]
    fn lot_details_of_the_whole_holding_take_the_place_of_every_row() {
        // The download lists all three lots, the two known ones among them.
        let all = given(&[
            ("2021-02-10", 40.0, 2800.0),
            ("2024-03-01", 25.0, 2500.0),
            ("2024-06-01", 35.0, 3900.0),
        ]);
        let placed = place_lots(&partly_dated(), "ZZT", &all, None);
        assert_eq!(placed.fit, LotsFit::Placed);
        assert_eq!(
            lots_of(&placed.extract),
            vec![
                (Some("2021-02-10"), 40.0),
                (Some("2024-03-01"), 25.0),
                (Some("2024-06-01"), 35.0)
            ]
        );
        assert_eq!(placed.extract.positions[0].cost, Some(2800.0));
    }

    #[test]
    fn only_the_missing_lots_go_in_place_of_what_has_no_date() {
        let missing = given(&[("2021-02-10", 30.0, 2100.0), ("2021-05-10", 10.0, 700.0)]);
        let placed = place_lots(&partly_dated(), "ZZT", &missing, None);
        assert_eq!(placed.fit, LotsFit::Placed);
        assert_eq!(
            lots_of(&placed.extract),
            vec![
                (Some("2024-03-01"), 25.0),
                (Some("2024-06-01"), 35.0),
                (Some("2021-02-10"), 30.0),
                (Some("2021-05-10"), 10.0)
            ]
        );
    }

    #[test]
    fn a_list_that_repeats_known_lots_and_does_not_reach_the_whole_fills_what_it_can() {
        // Known lots repeated, and 30 of the 40 that had no date: more
        // than the 40 in all, so it can only be a list with known ones in it.
        let some = given(&[
            ("2024-03-01", 25.0, 2500.0),
            ("2024-06-01", 35.0, 3900.0),
            ("2021-02-10", 30.0, 2100.0),
        ]);
        let placed = place_lots(&partly_dated(), "ZZT", &some, None);
        assert_eq!(placed.fit, LotsFit::Placed);
        assert!(placed.note.contains("2 lots already known"));
        assert_eq!(
            lots_of(&placed.extract),
            vec![
                (Some("2024-03-01"), 25.0),
                (Some("2024-06-01"), 35.0),
                (Some("2021-02-10"), 30.0),
                (None, 10.0)
            ]
        );
        // What the rest cost is what the undated part cost less the new lot.
        assert_eq!(placed.extract.positions[3].cost, Some(900.0));
    }

    #[test]
    fn lots_that_could_be_known_ones_or_more_of_the_same_day_are_asked_about() {
        // 25 on a day the transactions have 25: the same lot, or another?
        let one = given(&[("2024-03-01", 25.0, 2500.0), ("2021-02-10", 10.0, 700.0)]);
        let asked = place_lots(&partly_dated(), "ZZT", &one, None);
        assert_eq!(asked.fit, LotsFit::Ask);
        assert_eq!(asked.extract, partly_dated());
        let with_known = place_lots(&partly_dated(), "ZZT", &one, Some(LotsReading::WithKnown));
        assert_eq!(
            lots_of(&with_known.extract),
            vec![
                (Some("2024-03-01"), 25.0),
                (Some("2024-06-01"), 35.0),
                (Some("2021-02-10"), 10.0),
                (None, 30.0)
            ]
        );
        let only = place_lots(&partly_dated(), "ZZT", &one, Some(LotsReading::OnlyMissing));
        assert_eq!(
            lots_of(&only.extract),
            vec![
                (Some("2024-03-01"), 25.0),
                (Some("2024-06-01"), 35.0),
                (Some("2024-03-01"), 25.0),
                (Some("2021-02-10"), 10.0),
                (None, 5.0)
            ]
        );
    }

    #[test]
    fn an_order_filled_in_two_parts_is_still_the_lot_already_known() {
        let split = given(&[
            ("2024-03-01", 10.0, 1000.0),
            ("2024-03-01", 15.0, 1500.0),
            ("2024-06-01", 35.0, 3900.0),
            ("2021-02-10", 30.0, 2100.0),
        ]);
        let placed = place_lots(&partly_dated(), "ZZT", &split, None);
        assert_eq!(placed.fit, LotsFit::Placed);
        assert_eq!(placed.extract.positions.len(), 4);
        assert_eq!(placed.extract.positions[3].quantity, Some(10.0));
    }

    #[test]
    fn lots_there_is_no_room_for_are_refused_with_the_figures() {
        let too_many = given(&[("2021-02-10", 140.0, 9000.0)]);
        let refused = place_lots(&partly_dated(), "ZZT", &too_many, None);
        assert_eq!(refused.fit, LotsFit::Refused);
        assert!(refused.note.contains("140") && refused.note.contains("100"));
        // More than has no date, none of them known, and not the whole.
        let odd = given(&[("2021-02-10", 55.0, 4000.0)]);
        let refused = place_lots(&partly_dated(), "ZZT", &odd, None);
        assert_eq!(refused.fit, LotsFit::Refused);
        assert_eq!(refused.extract, partly_dated());
        assert_eq!(
            place_lots(&partly_dated(), "NOPE", &odd, None).fit,
            LotsFit::Refused
        );
    }

    fn day(text: &str) -> i64 {
        dates::parse_iso(text).unwrap()
    }

    #[test]
    fn figures_are_read_as_banks_write_them() {
        let cases = [
            ("$1,234.56", Some(1234.56)),
            ("(123.45)", Some(-123.45)),
            ("-$5.00", Some(-5.0)),
            ("1.234,56", Some(1234.56)),
            ("12,5", Some(12.5)),
            ("1,234", Some(1234.0)),
            ("12.5%", Some(12.5)),
            ("1,234.56 CR", Some(1234.56)),
            ("1,234.56 DR", Some(-1234.56)),
            ("€ 1 234,50", Some(1234.5)),
            ("17", Some(17.0)),
            ("0.0001", Some(0.0001)),
            ("--", None),
            ("N/A", None),
            ("", None),
            ("APPLE INC", None),
            ("AB12", None),
        ];
        for (text, expected) in cases {
            assert_eq!(number(text, None), expected, "{text}");
        }
        // Said outright, a lone comma before three digits is the decimal mark.
        assert_eq!(number("1,234", Some(true)), Some(1.234));
    }

    #[test]
    fn dates_are_read_as_files_write_them() {
        let d = day("2026-11-19");
        for text in [
            "2026-11-19",
            "2026/11/19",
            "11/19/2026",
            "19/11/2026",
            "19.11.2026",
            "19 Nov 2026",
            "Nov 19, 2026",
            "19-Nov-26",
            "November 19, 2026",
            "11/19/2026 as of 11/18/2026",
            "2026-11-19T15:02:36.329Z",
            "20261119",
        ] {
            assert_eq!(date(text, None), Some(d), "{text}");
        }
        // Either way round: only when told.
        assert_eq!(date("03/04/2026", None), None);
        assert_eq!(date("03/04/2026", Some(false)), Some(day("2026-03-04")));
        assert_eq!(date("03/04/2026", Some(true)), Some(day("2026-04-03")));
        // Not dates.
        for text in [
            "",
            "APPLE INC",
            "17",
            "1,234.56",
            "31/02/2026",
            "Card No 4033",
        ] {
            assert_eq!(date(text, None), None, "{text}");
        }
        assert_eq!(day_first(&["03/04/2026", "19/04/2026"]), Some(true));
        assert_eq!(day_first(&["03/04/2026", "04/19/2026"]), Some(false));
        assert_eq!(day_first(&["03/04/2026"]), None);
    }

    #[test]
    fn cells_keep_what_quotes_hold() {
        let rows = cells(
            "a,\"b, with a comma\",\"said \"\"so\"\"\"\r\n\"two\nlines\",2,\n\nlast",
            ',',
        );
        assert_eq!(rows[0], vec!["a", "b, with a comma", "said \"so\""]);
        assert_eq!(rows[1], vec!["two\nlines", "2"]);
        assert!(rows[2].is_empty());
        assert_eq!(rows[3], vec!["last"]);
        assert_eq!(separator("a;b;c\n1;2;3\n4;5;6"), ';');
        assert_eq!(separator("a\tb\n1\t2"), '\t');
        assert_eq!(separator("\"Positions, as of today\"\na,b,c\n1,2,3"), ',');
        // A mark at the start, and UTF-16.
        assert_eq!(decode(&[0xEF, 0xBB, 0xBF, b'a']), "a");
        assert_eq!(decode(&[0xFF, 0xFE, b'a', 0, b'b', 0]), "ab");
    }

    /// A broker's positions as they come: a title with the day, a blank
    /// line, headings in mixed case, a row of cash and a total.
    const POSITIONS: &str = "\"Positions for account Individual ...123 as of 03:15 PM ET, 2026/12/04\"\n\
\n\
\"Symbol\",\"Description\",\"Qty (Quantity)\",\"Price\",\"Mkt Val (Market Value)\",\"Cost Basis\",\"Security Type\"\n\
\"AAPL\",\"APPLE INC\",\"17\",\"$346.85\",\"$5,896.45\",\"$2,400.00\",\"Equity\"\n\
\"VTI\",\"VANGUARD TOTAL STOCK MARKET ETF\",\"100.5\",\"$300.00\",\"$30,150.00\",\"$21,000.00\",\"ETFs & Closed End Funds\"\n\
\"Cash & Cash Investments\",\"--\",\"--\",\"--\",\"$1,234.56\",\"--\",\"Cash and Money Market\"\n\
\"Account Total\",\"--\",\"--\",\"--\",\"$37,281.01\",\"$23,400.00\",\"--\"\n";

    #[test]
    fn a_brokers_positions_are_read_without_being_told_how() {
        let table = read(POSITIONS.as_bytes());
        assert_eq!(table.header, Some(2));
        assert_eq!(table.statement_date.as_deref(), Some("2026-12-04"));
        let mapping = suggest(&table);
        assert_eq!(mapping.kind, ImportKind::Holdings);
        let at = |field| mapping.column(field);
        assert_eq!(
            (
                at(ImportField::Symbol),
                at(ImportField::Name),
                at(ImportField::Quantity),
                at(ImportField::Price),
                at(ImportField::Value),
                at(ImportField::Cost),
                at(ImportField::AssetType)
            ),
            (
                Some(0),
                Some(1),
                Some(2),
                Some(3),
                Some(4),
                Some(5),
                Some(6)
            )
        );
        assert!(mapping.missing().is_empty());

        let got = extract(&table, &mapping);
        assert!(got.problems.is_empty(), "{:?}", got.problems);
        assert_eq!(got.positions.len(), 3);
        let apple = &got.positions[0];
        assert_eq!((apple.symbol.as_str(), apple.line), ("AAPL", 4));
        assert_eq!(apple.quantity, Some(17.0));
        assert_eq!(apple.cost, Some(2400.0));
        assert_eq!(apple.price, Some(346.85));
        // Cash has a value and no quantity; the total is left out and said so.
        let cash = &got.positions[2];
        assert_eq!((cash.quantity, cash.value), (None, Some(1234.56)));
        assert_eq!(asset_type(&cash.asset_type), "Cash");
        assert_eq!(got.skipped.len(), 1);
        assert_eq!(got.skipped[0].reason, "a total");
    }

    #[test]
    fn a_banks_list_gives_its_latest_balance() {
        // Newest first, two rows on the latest day: the upper one is the later.
        let text = "Details,Posting Date,Description,Amount,Type,Balance,Check or Slip #\n\
DEBIT,12/03/2026,COFFEE,-4.50,DEBIT_CARD,1995.50,,\n\
CREDIT,12/03/2026,PAYROLL,2000.00,ACH_CREDIT,2000.00,,\n\
DEBIT,11/28/2026,RENT,-1500.00,ACH_DEBIT,0.00,,\n";
        let table = read(text.as_bytes());
        let mapping = suggest(&table);
        assert_eq!(mapping.kind, ImportKind::Balance);
        assert_eq!(mapping.day_first, Some(false));
        let got = extract(&table, &mapping);
        assert_eq!(got.balance, Some(1995.5));
        assert_eq!(got.balance_date.as_deref(), Some("2026-12-03"));

        // Oldest first: the lower one.
        let text = "Date;Text;Balance\n28.11.2026;Rent;0,00\n03.12.2026;Pay;2.000,00\n03.12.2026;Coffee;1.995,50\n";
        let table = read(text.as_bytes());
        let got = extract(&table, &suggest(&table));
        assert_eq!(got.balance, Some(1995.5));
        assert_eq!(got.balance_date.as_deref(), Some("2026-12-03"));
    }

    #[test]
    fn a_file_without_headings_waits_to_be_told() {
        let table = read("AAPL,17,2400\nVTI,100,21000\n".as_bytes());
        assert_eq!(table.header, None);
        let mut mapping = suggest(&table);
        assert!(!mapping.missing().is_empty());
        assert!(!extract(&table, &mapping).problems.is_empty());
        mapping.columns = vec![
            ColumnUse {
                column: 0,
                field: ImportField::Symbol,
            },
            ColumnUse {
                column: 1,
                field: ImportField::Quantity,
            },
        ];
        assert_eq!(extract(&table, &mapping).positions.len(), 2);
    }

    fn view(holdings: serde_json::Value) -> PortfolioView {
        // The sample's shape, emptied, with these holdings.
        let (mut view, _) = crate::sample::sample(day("2026-12-04")).unwrap();
        let template = serde_json::to_value(&view.holdings[0]).unwrap();
        view.holdings = holdings
            .as_array()
            .unwrap()
            .iter()
            .map(|h| {
                let mut made = template.clone();
                for (key, value) in h.as_object().unwrap() {
                    made[key] = value.clone();
                }
                serde_json::from_value(made).unwrap()
            })
            .collect();
        view
    }

    fn lot(quantity: f64, bought: &str, account: &str) -> serde_json::Value {
        serde_json::json!({
            "id": "l", "quantity": quantity, "purchase_date": bought, "cost_basis": 100.0,
            "account": account, "owner": "", "tax_treatment": "", "pieces": null, "note": "",
            "planned": false, "fee": false,
        })
    }

    #[test]
    fn a_file_is_compared_with_the_account_and_nothing_is_taken_away_unasked() {
        let table = read(POSITIONS.as_bytes());
        let got = extract(&table, &suggest(&table));
        let view = view(serde_json::json!([
            // The same as the file.
            {"id": "h1", "key": "AAPL", "name": "Apple Inc", "reviewed": null,
             "lots": [lot(10.0, "2020-01-02", "Schwab"), lot(7.0, "2021-01-02", "Schwab")]},
            // More in the app than in the file, and bought after the file's day.
            {"id": "h2", "key": "NYSEARCA:VTI", "name": "", "reviewed": null,
             "lots": [lot(120.0, "2026-12-05", "Schwab")]},
            // In the account, and not in the file.
            {"id": "h3", "key": "MSFT", "name": "Microsoft", "reviewed": null,
             "lots": [lot(5.0, "2022-01-02", "Schwab")]},
            // Elsewhere: none of the file's business.
            {"id": "h4", "key": "BND", "name": "Bonds", "reviewed": null,
             "lots": [lot(50.0, "2022-01-02", "Fidelity")]},
        ]));
        let found = reconcile(&view, "schwab", &got, table.statement_date.as_deref());
        let of = |id: &str| found.iter().find(|p| p.holding_id.as_deref() == Some(id));

        let apple = of("h1").unwrap();
        assert_eq!((apple.change, apple.confirm), (ImportChange::Same, false));

        let vti = of("h2").unwrap();
        assert_eq!(vti.change, ImportChange::Less);
        assert_eq!((vti.from, vti.to), (Some(120.0), Some(100.5)));
        assert!(vti.confirm);
        assert!(vti.caution.contains("2026-12-05"), "{}", vti.caution);

        let gone = of("h3").unwrap();
        assert_eq!((gone.change, gone.confirm), (ImportChange::Gone, true));
        assert!(of("h4").is_none());

        // The cash is new to the app.
        let cash = found.iter().find(|p| p.title.starts_with("Cash")).unwrap();
        assert_eq!((cash.change, cash.to), (ImportChange::Add, Some(1234.56)));
        assert_eq!(found.len(), 4);

        // The same file again, once it has been taken, changes nothing.
        let view = self::view(serde_json::json!([
            {"id": "h1", "key": "AAPL", "name": "", "reviewed": null, "lots": [lot(17.0, "2020-01-02", "Schwab")]},
            {"id": "h2", "key": "VTI", "name": "", "reviewed": null, "lots": [lot(100.5, "2020-01-02", "Schwab")]},
            {"id": "h5", "key": "Cash & Cash Investments", "name": "", "price": 1234.56, "quantity": 1.0, "reviewed": null,
             "lots": [lot(1.0, "2020-01-02", "Schwab")]},
        ]));
        let again = reconcile(&view, "Schwab", &got, table.statement_date.as_deref());
        assert!(
            again.iter().all(|p| p.change == ImportChange::Same),
            "{again:?}"
        );
    }

    #[test]
    fn taking_a_change_is_spelt_out_step_by_step() {
        let table = read(POSITIONS.as_bytes());
        let got = extract(&table, &suggest(&table));
        let view = view(serde_json::json!([
            {"id": "h1", "key": "AAPL", "name": "", "reviewed": null,
             "lots": [lot(10.0, "2020-01-02", "Schwab")]},
            {"id": "h2", "key": "VTI", "name": "", "reviewed": null,
             "lots": [lot(100.0, "2020-01-02", "Schwab"), lot(50.0, "2021-01-02", "Schwab"), lot(9.0, "2021-01-02", "Other")]},
            {"id": "h3", "key": "MSFT", "name": "", "reviewed": null, "lots": [lot(5.0, "2022-01-02", "Schwab")]},
        ]));
        let found = reconcile(&view, "Schwab", &got, Some("2026-12-04"));
        let take = |id: Option<&str>, title: &str| {
            let proposal = found
                .iter()
                .find(|p| p.holding_id.as_deref() == id && p.title.starts_with(title))
                .unwrap();
            steps(
                &view,
                "Schwab",
                &got,
                proposal,
                None,
                None,
                Some("2026-12-04"),
            )
        };
        // Seven more of Apple: one lot, without a day, at what the file's cost leaves over.
        match &take(Some("h1"), "AAPL")[..] {
            [ImportStep::AddLot { holding_id, lot }] => {
                assert_eq!(holding_id, "h1");
                assert_eq!(lot.quantity, 7.0);
                assert_eq!(lot.purchase_date, None);
                assert_eq!(lot.cost_basis, Some(2300.0));
                assert_eq!(lot.account.as_deref(), Some("Schwab"));
            }
            other => panic!("{other:?}"),
        }
        // 150 here down to 100.5: the oldest lot is shortened, the other one here untouched,
        // and the one elsewhere is none of the file's business.
        match &take(Some("h2"), "VTI")[..] {
            [ImportStep::ShortenLot { quantity, cost, .. }] => {
                assert!((quantity - 50.5).abs() < 1e-9);
                assert!((cost.unwrap() - 50.5).abs() < 1e-9);
            }
            other => panic!("{other:?}"),
        }
        // Gone from the account: its lots there are deleted.
        assert!(matches!(
            &take(Some("h3"), "MSFT")[..],
            [ImportStep::DeleteLot { .. }]
        ));
        // The cash is a new holding of one unit worth the amount, by its name.
        match &take(None, "Cash")[..] {
            [ImportStep::AddHolding { holding, lots }] => {
                assert_eq!(holding.key, "Cash & Cash Investments");
                assert_eq!(holding.asset_type, "Cash");
                assert_eq!(holding.price, crate::edits::PriceInput::Manual(1234.56));
                assert_eq!(lots[0].quantity, 1.0);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_new_symbol_is_followed_unless_it_is_to_be_held_at_the_files_price() {
        let text = "Symbol,Description,Quantity,Price,Cost Basis\nNVDA,NVIDIA CORP,5,200,700\n";
        let table = read(text.as_bytes());
        let got = extract(&table, &suggest(&table));
        let view = view(serde_json::json!([]));
        let found = reconcile(&view, "Schwab", &got, None);
        let price = |own: bool| match &steps(
            &view,
            "Schwab",
            &got,
            &found[0],
            own.then_some(ImportPreset::Plain),
            None,
            None,
        )[..]
        {
            [ImportStep::AddHolding { holding, lots }] => {
                assert_eq!(holding.key, "NVDA");
                assert_eq!((lots[0].quantity, lots[0].cost_basis), (5.0, Some(700.0)));
                holding.price.clone()
            }
            other => panic!("{other:?}"),
        };
        assert_eq!(price(false), crate::edits::PriceInput::Ticker);
        assert_eq!(price(true), crate::edits::PriceInput::Manual(200.0));
    }

    #[test]
    fn a_setup_is_kept_and_found_again_by_the_files_headings() {
        let table = read(POSITIONS.as_bytes());
        let mut mapping = suggest(&table);
        mapping.currency = Some("USD".into());
        let kept = with_setup(
            &[],
            &ImportSetup {
                account: "Schwab".into(),
                mapping: mapping.clone(),
            },
        );
        // Through the spreadsheet's cell and back.
        let kept = setups_from(&serde_json::to_string(&kept).unwrap());
        assert_eq!(setup_for(&kept, "schwab", &table), Some(mapping.clone()));
        // Another account whose file has the same headings is read the same way.
        assert_eq!(setup_for(&kept, "Roth", &table), Some(mapping.clone()));
        // A file with one title line fewer: the headings are found where they are.
        let shorter = POSITIONS.splitn(3, '\n').nth(2).unwrap();
        let other = read(shorter.as_bytes());
        assert_eq!(setup_for(&kept, "Schwab", &other).unwrap().header, Some(0));
        // Other headings: nothing kept fits.
        let different = read("Ticker,Units\nAAPL,5\n".as_bytes());
        assert_eq!(setup_for(&kept, "Schwab", &different), None);
        // Keeping again for the same account replaces.
        assert_eq!(
            with_setup(
                &kept,
                &ImportSetup {
                    account: "SCHWAB".into(),
                    mapping
                }
            )
            .len(),
            1
        );
        assert!(setups_from("not json").is_empty());
    }

    /// One holding's lots as a broker gives them: its symbol only in the
    /// title, a row for each lot, and a total with a quantity of its own.
    const LOTS: &str = "\"AAPL Lot Details for Individual ...123 as of 03:15 PM ET, 12/04/2026\"\n\n\
\"Open Date\",\"Quantity\",\"Price\",\"Cost/Share\",\"Market Value\",\"Cost Basis\",\"Gain/Loss $\",\"Holding Period\"\n\
\"01/02/2020\",\"10\",\"$346.85\",\"$100.00\",\"$3,468.50\",\"$1,000.00\",\"$2,468.50\",\"Long Term\"\n\
\"03/15/2021\",\"7\",\"$346.85\",\"$200.00\",\"$2,427.95\",\"$1,400.00\",\"$1,027.95\",\"Long Term\"\n\
\"Total\",\"17\",\"--\",\"--\",\"$5,896.45\",\"$2,400.00\",\"$3,496.45\",\"--\"\n";

    #[test]
    fn a_file_of_one_holdings_lots_replaces_the_apps_lots_and_touches_nothing_else() {
        let table = read(LOTS.as_bytes());
        assert_eq!(table.subject.as_deref(), Some("AAPL"));
        assert_eq!(table.statement_date.as_deref(), Some("2026-12-04"));
        let mapping = suggest(&table);
        // No column for the symbol: the title's is taken, and the user may say another.
        assert_eq!(mapping.subject.as_deref(), Some("AAPL"));
        assert!(mapping.missing().is_empty());
        let got = extract(&table, &mapping);
        assert_eq!(got.positions.len(), 2, "{:?}", got.skipped);
        assert_eq!(got.skipped[0].reason, "a total");
        let first = &got.positions[0];
        assert_eq!(
            (first.symbol.as_str(), first.bought.as_deref()),
            ("AAPL", Some("2020-01-02"))
        );
        assert_eq!((first.quantity, first.cost), (Some(10.0), Some(1000.0)));

        // The app has the 17 as one lot, as a positions file left it, and something else beside.
        let view = view(serde_json::json!([
            {"id": "h1", "key": "AAPL", "name": "", "reviewed": null, "lots": [lot(17.0, "2026-11-01", "Schwab")]},
            {"id": "h2", "key": "VTI", "name": "", "reviewed": null, "lots": [lot(5.0, "2022-01-02", "Schwab")]},
        ]));
        let found = reconcile(&view, "Schwab", &got, table.statement_date.as_deref());
        // Only Apple: the other holding is not said to be gone.
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].change, found[0].confirm),
            (ImportChange::Lots, false)
        );
        let taken = steps(&view, "Schwab", &got, &found[0], None, None, None);
        let added: Vec<_> = taken
            .iter()
            .filter_map(|s| match s {
                ImportStep::AddLot { lot, .. } => {
                    Some((lot.quantity, lot.purchase_date.clone(), lot.cost_basis))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            added,
            vec![
                (10.0, Some("2020-01-02".to_string()), Some(1000.0)),
                (7.0, Some("2021-03-15".to_string()), Some(1400.0))
            ]
        );
        assert_eq!(
            taken
                .iter()
                .filter(|s| matches!(s, ImportStep::DeleteLot { .. }))
                .count(),
            1
        );

        // Two such files put together, as the app does with several dropped at once: each
        // holding's lots are replaced, and the third holding in the account is still not gone.
        let mut second = mapping.clone();
        second.subject = Some("VTI".into());
        let mut both = got.clone();
        both.positions.extend(extract(&table, &second).positions);
        assert!(both.partial);
        let three = self::view(serde_json::json!([
            {"id": "h1", "key": "AAPL", "name": "", "reviewed": null, "lots": [lot(17.0, "2026-11-01", "Schwab")]},
            {"id": "h2", "key": "VTI", "name": "", "reviewed": null, "lots": [lot(17.0, "2022-01-02", "Schwab")]},
            {"id": "h3", "key": "MSFT", "name": "", "reviewed": null, "lots": [lot(5.0, "2022-01-02", "Schwab")]},
        ]));
        let changes: Vec<_> = reconcile(&three, "Schwab", &both, None)
            .iter()
            .map(|p| (p.holding_id.clone().unwrap(), p.change))
            .collect();
        assert_eq!(
            changes,
            vec![
                ("h1".to_string(), ImportChange::Lots),
                ("h2".to_string(), ImportChange::Lots)
            ]
        );

        // A lots file that names its holdings in a column, and has only some of the account's:
        // the others are left as they are.
        let named = read("Symbol,Open Date,Quantity,Cost Basis\nAAPL,01/02/2020,10,1000\nAAPL,03/15/2021,7,1400\n".as_bytes());
        let named = extract(&named, &suggest(&named));
        assert!(!named.partial);
        let seen: Vec<_> = reconcile(&three, "Schwab", &named, None)
            .iter()
            .map(|p| p.change)
            .collect();
        assert_eq!(seen, vec![ImportChange::Lots]);

        // Once taken, the same file changes nothing.
        let view = self::view(serde_json::json!([
            {"id": "h1", "key": "AAPL", "name": "", "reviewed": null,
             "lots": [lot(10.0, "2020-01-02", "Schwab"), lot(7.0, "2021-03-15", "Schwab")]},
        ]));
        assert_eq!(
            reconcile(&view, "Schwab", &got, None)[0].change,
            ImportChange::Same
        );

        // Less in all than the app has: asked about.
        let view = self::view(serde_json::json!([
            {"id": "h1", "key": "AAPL", "name": "", "reviewed": null, "lots": [lot(30.0, "2019-01-02", "Schwab")]},
        ]));
        let less = &reconcile(&view, "Schwab", &got, None)[0];
        assert_eq!((less.change, less.confirm), (ImportChange::Lots, true));

        // The setup for the lots does not take the place of the one for the positions.
        let positions = suggest(&read(POSITIONS.as_bytes()));
        let kept = with_setup(
            &[],
            &ImportSetup {
                account: "Schwab".into(),
                mapping: positions,
            },
        );
        let kept = with_setup(
            &kept,
            &ImportSetup {
                account: "Schwab".into(),
                mapping: mapping.clone(),
            },
        );
        assert_eq!(kept.len(), 2);
        // And what a file was of is not kept: the next one says its own.
        assert_eq!(kept[1].mapping.subject, None);
        assert_eq!(
            setup_for(&kept, "Schwab", &table)
                .unwrap()
                .subject
                .as_deref(),
            Some("AAPL")
        );
    }

    #[test]
    fn a_bond_priced_for_a_hundred_is_worth_what_the_file_says() {
        // 30,000 of face at 97.12 for a hundred: worth 29,137, not 2.9 million.
        let text = "Symbol,Description,Quantity,Price,Cost/Share,Market Value\n\
912797XX1,US TREASURY BILL,\"30,000\",97.1234,98.10,\"$29,137.02\"\n\
AAPL,APPLE INC,17,346.85,141.18,\"$5,896.45\"\n";
        let table = read(text.as_bytes());
        let got = extract(&table, &suggest(&table));
        let bill = &got.positions[0];
        assert!((bill.price.unwrap() - 29_137.02 / 30_000.0).abs() < 1e-9);
        // The cost of one was for a hundred too.
        assert!((bill.cost.unwrap() - 98.10 * 300.0).abs() < 1e-6);
        assert_eq!(asset_type(&bill.asset_type), "Bonds");
        // A share is as it was.
        let apple = &got.positions[1];
        assert!((apple.price.unwrap() - 346.85).abs() < 1e-6);
        assert!((apple.cost.unwrap() - 141.18 * 17.0).abs() < 1e-6);

        // New to the app, held at the file's price: worth what the file says.
        let none = view(serde_json::json!([]));
        let found = reconcile(&none, "Schwab", &got, None);
        match &steps(&none, "Schwab", &got, &found[0], None, None, None)[..] {
            [ImportStep::AddHolding { holding, lots }] => {
                let crate::edits::PriceInput::Manual(price) = holding.price else {
                    panic!()
                };
                assert!((price * lots[0].quantity - 29_137.02).abs() < 0.01);
                assert_eq!(holding.asset_type, "Bonds");
            }
            other => panic!("{other:?}"),
        }

        // Taken before at the price for a hundred (2.9 million): the same file now puts it right.
        let wrong = view(serde_json::json!([
            {"id": "h1", "key": "912797XX1", "name": "", "reviewed": null, "price_source": "manual",
             "price": 97.1234, "quantity": 30000.0, "lots": [lot(30000.0, "2026-12-04", "Schwab")]},
        ]));
        let fix = reconcile(&wrong, "Schwab", &got, None)
            .into_iter()
            .find(|p| p.holding_id.as_deref() == Some("h1"))
            .unwrap();
        assert_eq!(fix.change, ImportChange::SetValue);
        assert!((fix.from.unwrap() - 2_913_702.0).abs() < 1.0);
        match &steps(&wrong, "Schwab", &got, &fix, None, None, None)[..] {
            [ImportStep::SetPrice { price, .. }] => {
                assert!((price * 30_000.0 - 29_137.02).abs() < 0.01)
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn one_lot_on_a_day_that_reads_two_ways_goes_by_the_titles_zone() {
        // A bond's lot details as a broker gives them (made up): one lot, bought on a
        // day that is May 9 or 5 September, under a title with a bond's code and an American time.
        let text = "\"912828ZZ9 Lot Details for  ...123 as of 09:15 AM ET, 12/04/2026\"\n\n\
\"Open Date\",\"Quantity\",\"Price\",\"Cost/Share\",\"Market Value\",\"Cost Basis\",\"Gain/Loss ($)\",\"Gain/Loss (%)\",\"Holding Period\"\n\
\"03/07/2025\",\"50,000\",\"$99.51234\",\"$98.25\",\"$49756.17\",\"$49125\",\"$631.17\",\"1.28%\",\"Long Term\"\n\
\"Total\",\"50,000\",\"--\",\"$98.25\",\"$49756.17\",\"$49125\",\"$631.17\",\"1.28%\",\"--\"\n";
        let table = read(text.as_bytes());
        assert_eq!(table.subject.as_deref(), Some("912828ZZ9"));
        assert_eq!(table.day_first, Some(false));
        assert_eq!(table.statement_date.as_deref(), Some("2026-12-04"));
        let mapping = suggest(&table);
        assert_eq!(mapping.day_first, Some(false));
        let got = extract(&table, &mapping);
        assert_eq!(got.positions.len(), 1, "{:?}", got.skipped);
        let lot = &got.positions[0];
        assert_eq!(lot.symbol, "912828ZZ9");
        assert_eq!(lot.bought.as_deref(), Some("2025-03-07"));
        assert_eq!(lot.quantity, Some(50_000.0));
        // The price and the cost of one are for a hundred; the cost in all is as the file has it.
        assert_eq!(lot.cost, Some(49_125.0));
        assert!((lot.price.unwrap() * 50_000.0 - 49_756.17).abs() < 0.01);
    }

    #[test]
    fn a_banks_balance_becomes_a_checking_account_by_the_name_given() {
        // As the Mac puts a bank's latest balance to the core: one amount, named, of a kind.
        let got = ImportExtract {
            positions: vec![FileRow {
                line: 0,
                symbol: String::new(),
                label: "Chase checking".into(),
                name: "Chase checking".into(),
                quantity: None,
                cost: None,
                bought: None,
                price: None,
                value: Some(1995.5),
                currency: None,
                asset_type: "Cash, checking".into(),
                note: String::new(),
                bond: false,
                maturity: None,
                coupon: None,
                google: None,
            }],
            ..ImportExtract::default()
        };
        let none = view(serde_json::json!([]));
        let found = reconcile(&none, "Chase", &got, None);
        assert_eq!(
            (found[0].change, found[0].title.as_str()),
            (ImportChange::Add, "Chase checking")
        );
        match &steps(&none, "Chase", &got, &found[0], None, None, None)[..] {
            [ImportStep::AddHolding { holding, lots }] => {
                assert_eq!(
                    (
                        holding.key.as_str(),
                        holding.asset_type.as_str(),
                        holding.subtype.as_str()
                    ),
                    ("Chase checking", "Cash", "Checking")
                );
                assert_eq!(holding.price, crate::edits::PriceInput::Manual(1995.5));
                assert_eq!(lots[0].quantity, 1.0);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(bank_kind("Savings account"), "Savings");
        assert_eq!(bank_kind("Cash and Money Market"), "");
    }

    #[test]
    fn a_bond_comes_in_as_a_bond_with_its_terms_from_its_description() {
        assert_eq!(
            bond_terms("US TREASUR NT 3.5%06/29UST NOTE DUE 06/30/29", None),
            (Some("2029-06-30".to_string()), Some(3.5))
        );
        assert_eq!(
            bond_terms("US TREASU NT 0.625%05/30UST NOTE DUE 05/15/30", None),
            (Some("2030-05-15".to_string()), Some(0.625))
        );
        // No day it matures in the words: no terms to record. A day that reads two ways waits to be told.
        assert_eq!(bond_terms("SOME CORP BOND 5%", None), (None, Some(5.0)));
        assert_eq!(bond_terms("UST BILL DUE 05/06/27", None).0, None);
        assert_eq!(
            bond_terms("UST BILL DUE 05/06/27", Some(false))
                .0
                .as_deref(),
            Some("2027-05-06")
        );

        let text = "Symbol,Description,Qty (Quantity),Price,Cost Basis,Mkt Val (Market Value),Asset Type\n\
912828ZZ9,US TREASUR NT 3.5%06/29UST NOTE DUE 06/30/29,\"50,000\",99.51234,\"$49,125.00\",\"$49,756.17\",Fixed Income\n\
VTI,VANGUARD TOTAL STOCK MARKET ETF,10,300,2100,3000,ETFs & Closed End Funds\n";
        let table = read(text.as_bytes());
        let got = extract(&table, &suggest(&table));
        let note = &got.positions[0];
        assert!(note.bond);
        assert_eq!(
            (note.maturity.as_deref(), note.coupon),
            (Some("2029-06-30"), Some(3.5))
        );
        assert!(!has_ticker(note));
        assert!(!got.positions[1].bond);

        // New to the app: a bond, its face as the quantity and its price for a hundred.
        let none = view(serde_json::json!([]));
        let found = reconcile(&none, "Schwab", &got, Some("2026-12-04"));
        match &steps(
            &none,
            "Schwab",
            &got,
            &found[0],
            None,
            None,
            Some("2026-12-04"),
        )[..]
        {
            [ImportStep::AddHolding { holding, lots }] => {
                assert_eq!(
                    (holding.key.as_str(), holding.asset_type.as_str()),
                    ("912828ZZ9", "Bonds")
                );
                let terms = holding.bond.as_ref().unwrap();
                assert_eq!(terms.maturity_date, "2029-06-30");
                assert_eq!(
                    (terms.coupon_pct, terms.coupon_frequency),
                    (Some(3.5), Some(2.0))
                );
                assert_eq!(terms.identifier, "912828ZZ9");
                let crate::edits::PriceInput::Manual(price) = holding.price else {
                    panic!()
                };
                assert!((price - 99.5123).abs() < 0.001, "{price}");
                assert_eq!(
                    (lots[0].quantity, lots[0].cost_basis),
                    (50_000.0, Some(49_125.0))
                );
            }
            other => panic!("{other:?}"),
        }

        // In the app already as a plain value (as Isaac's first import left it): the same file makes it a bond.
        let plain = view(serde_json::json!([
            {"id": "h1", "key": "912828ZZ9", "name": "", "reviewed": null, "price_source": "manual", "bond": null,
             "price": 0.9951234, "quantity": 50000.0, "lots": [lot(50000.0, "2026-12-04", "Schwab")]},
        ]));
        let found = reconcile(&plain, "Schwab", &got, Some("2026-12-04"));
        let change = found
            .iter()
            .find(|p| p.holding_id.as_deref() == Some("h1"))
            .unwrap();
        assert_eq!((change.change, change.confirm), (ImportChange::Bond, false));
        assert!(change.caution.contains("2029-06-30"), "{}", change.caution);
        match &steps(&plain, "Schwab", &got, change, None, None, None)[..] {
            [ImportStep::MakeBond {
                holding_id,
                terms,
                price,
            }] => {
                assert_eq!(holding_id, "h1");
                assert_eq!(terms.maturity_date, "2029-06-30");
                assert!((price.unwrap() - 99.5123).abs() < 0.001);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_rows_kind_is_guessed_from_its_words_and_can_be_said_otherwise() {
        let text = "Symbol,Description,Qty (Quantity),Price,Mkt Val (Market Value),Asset Type\n\
VTI,VANGUARD TOTAL STOCK MARKET ETF,10,300,3000,ETFs & Closed End Funds\n\
VGSH,VANGUARD SHORT-TERM TREASURY INDEX FUND ETF SHARES,10,58,580,ETFs & Closed End Funds\n\
MMFXX,SOME TREASURY MONEY FUND,\"12,000\",1,\"12,000\",Cash and Money Market\n\
912828ZZ9,US TREASUR NT 3.5%06/29UST NOTE DUE 06/30/29,\"50,000\",99.51234,\"49,756.17\",Fixed Income\n\
912797AB1,US TREASURY BILL,\"10,000\",98,\"9,800\",Fixed Income\n\
3130ABCD1,ALLY BANK CD 4.5% DUE 06/30/27,\"5,000\",100,\"5,000\",Fixed Income\n\
Cash & Cash Investments,--,--,--,\"1,234.56\",Cash and Money Market\n\
,My partnership stake,1,50000,50000,Other\n";
        let table = read(text.as_bytes());
        let got = extract(&table, &suggest(&table));
        let kinds: Vec<ImportPreset> = got.positions.iter().map(preset_of).collect();
        use ImportPreset::*;
        // A Treasury fund is a fund of bonds, not a bond; a row with an amount and no quantity is a bank's.
        assert_eq!(
            kinds,
            vec![
                Market,
                BondFund,
                MoneyMarket,
                Bond,
                Bond,
                Deposit,
                Bank,
                Plain
            ]
        );

        let none = view(serde_json::json!([]));
        let found = reconcile(&none, "Schwab", &got, None);
        let made = |row: usize, preset: Option<ImportPreset>| match &steps(
            &none,
            "Schwab",
            &got,
            &found[row],
            preset,
            None,
            None,
        )[..]
        {
            [ImportStep::AddHolding { holding, lots }] => (holding.clone(), lots.clone()),
            other => panic!("{other:?}"),
        };
        // The money market fund: cash, in its units, at the file's price.
        let (fund, lots) = made(2, None);
        assert_eq!(
            (fund.asset_type.as_str(), fund.subtype.as_str()),
            ("Cash", "Money market")
        );
        assert_eq!(
            (fund.price.clone(), lots[0].quantity),
            (crate::edits::PriceInput::Manual(1.0), 12_000.0)
        );
        // A bill has no day of maturity in its words: a plain value among the bonds, to be completed.
        let (bill, _) = made(4, None);
        assert_eq!(
            (bill.asset_type.as_str(), bill.bond.is_none()),
            ("Bonds", true)
        );
        // A CD with its day: cash until then.
        let (cd, _) = made(5, None);
        assert_eq!(
            (cd.asset_type.as_str(), cd.subtype.as_str()),
            ("Cash", "CDs")
        );
        assert_eq!(cd.bond.as_ref().unwrap().maturity_date, "2027-06-30");
        // Said otherwise: the fund followed by its symbol, the ETF held at the file's price.
        assert_eq!(
            made(2, Some(Market)).0.price,
            crate::edits::PriceInput::Ticker
        );
        assert_eq!(
            made(0, Some(Plain)).0.price,
            crate::edits::PriceInput::Manual(300.0)
        );
        // The kinds a file's words do not give are there to be chosen, and the asset type may be the user's own word.
        let (stake, _) = made(7, Some(PrivateFund));
        assert_eq!(
            (stake.asset_type.as_str(), stake.subtype.as_str()),
            ("Private equity", "Funds")
        );
        match &steps(
            &none,
            "Schwab",
            &got,
            &found[0],
            Some(Plain),
            Some("Index funds"),
            None,
        )[..]
        {
            [ImportStep::AddHolding { holding, .. }] => {
                assert_eq!(holding.asset_type, "Index funds")
            }
            other => panic!("{other:?}"),
        }
        // What cannot be followed is not: a row with no symbol asked to be is a plain value.
        assert_eq!(
            made(7, Some(Market)).0.price,
            crate::edits::PriceInput::Manual(50_000.0)
        );
    }

    #[test]
    fn what_is_owed_comes_in_as_a_debt() {
        // A card's statement, as a bank's balance below nothing.
        let row = |name: &str, value: f64| FileRow {
            line: 0,
            symbol: String::new(),
            label: name.into(),
            name: name.into(),
            quantity: None,
            cost: None,
            bought: None,
            price: None,
            value: Some(value),
            currency: None,
            asset_type: String::new(),
            note: String::new(),
            bond: false,
            maturity: None,
            coupon: None,
            google: None,
        };
        assert_eq!(
            preset_of(&row("Sapphire card", -2_450.0)),
            ImportPreset::Debt
        );
        assert_eq!(
            preset_of(&row("Home mortgage", 310_000.0)),
            ImportPreset::Mortgage
        );
        assert_eq!(
            preset_of(&row("Everyday checking", 1_200.0)),
            ImportPreset::Bank
        );
        let got = ImportExtract {
            positions: vec![row("Sapphire card", -2_450.0)],
            ..ImportExtract::default()
        };
        let none = view(serde_json::json!([]));
        let found = reconcile(&none, "Chase", &got, None);
        match &steps(&none, "Chase", &got, &found[0], None, None, None)[..] {
            [ImportStep::AddHolding { holding, lots }] => {
                assert!(holding.debt);
                assert_eq!(holding.asset_type, "Debt");
                assert_eq!(holding.price, crate::edits::PriceInput::Manual(2_450.0));
                assert_eq!(lots[0].quantity, 1.0);
            }
            other => panic!("{other:?}"),
        }
    }

    /// A broker's statement in sections, as some brokers lay one out (made up):
    /// one holding left open, bought in three goes; another bought and sold again; trades of currency;
    /// and a table that says where each is listed.
    const STATEMENT: &str = "Statement,Header,Field Name,Field Value\n\
Statement,Data,Title,Activity Statement\n\
Statement,Data,Period,\"January 1, 2026 - December 3, 2026\"\n\
Statement,Data,WhenGenerated,\"2026-12-04, 16:13:24 EST\"\n\
Open Positions,Header,DataDiscriminator,Asset Category,Currency,Symbol,Quantity,Mult,Cost Price,Cost Basis,Close Price,Value,Unrealized P/L,Code\n\
Open Positions,Data,Summary,Stocks,GBP,ABCl,1300,1,1.2,1561.5,2,2600,1038.5,\n\
Open Positions,Total,,Stocks,GBP,,,,,1561.5,,2600,1038.5,\n\
Trades,Header,DataDiscriminator,Asset Category,Currency,Symbol,Date/Time,Quantity,T. Price,C. Price,Proceeds,Comm/Fee,Basis,Realized P/L,MTM P/L,Code\n\
Trades,Data,Order,Stocks,AED,XYZ,\"2026-04-06, 02:34:50\",\"1,000\",1.21,1.24,-1210,-5,1215,0,30,O\n\
Trades,Data,Order,Stocks,AED,XYZ,\"2026-05-18, 02:20:49\",\"-1,000\",1.64,1.69,1640,-5,-1215,420,-50,C\n\
Trades,SubTotal,,Stocks,AED,XYZ,,0,,,430,-10,0,420,-20,\n\
Trades,Data,Order,Stocks,GBP,ABCl,\"2026-06-26, 07:33:48\",250,1.2,1.24,-300,-1.5,301.5,0,10,O\n\
Trades,Data,Order,Stocks,GBP,ABCl,\"2026-06-26, 07:37:34\",\"1,000\",1.2,1.24,-1200,-6,1206,0,40,O;P\n\
Trades,Data,Order,Stocks,GBP,ABCl,\"2026-06-29, 07:39:34\",50,1.06,1.24,-53,-1,54,0,9,O\n\
Trades,SubTotal,,Stocks,GBP,ABCl,,1300,,,-1553,-8.5,1561.5,0,59,\n\
Trades,Total,,Stocks,GBP,,,,,,-1553,-8.5,1561.5,0,59,\n\
Trades,Header,DataDiscriminator,Asset Category,Currency,Symbol,Date/Time,Quantity,T. Price,,Proceeds,Comm in USD,,,MTM in USD,Code\n\
Trades,Data,Order,Forex,USD,GBP.USD,\"2026-06-25, 10:00:00\",\"1,600\",1.32,,-2112,-2,,,1,\n\
Deposits & Withdrawals,Header,Currency,Settle Date,Description,Amount\n\
Deposits & Withdrawals,Data,USD,2026-01-05,Electronic Fund Transfer,5000\n\
Financial Instrument Information,Header,Asset Category,Symbol,Description,Conid,Security ID,Underlying,Listing Exch,Multiplier,Type,Code\n\
Financial Instrument Information,Data,Stocks,XYZ,SOME GULF BUILDER,1,AE000,XYZ,ADX,1,COMMON,\n\
Financial Instrument Information,Data,Stocks,ABCl,SOME LONDON COMPANY,2,GB000,ABC,LSE,1,COMMON,\n";

    #[test]
    fn a_statement_in_sections_gives_positions_their_lots_from_its_trades() {
        let file = read_file(STATEMENT.as_bytes());
        let positions = file
            .positions
            .as_ref()
            .expect("the open positions are found");
        assert_eq!(positions.statement_date.as_deref(), Some("2026-12-03"));
        // Shares and currencies are two tables of trades; deposits are not trades at all.
        assert_eq!(file.activity.len(), 2);
        assert_eq!(file.instruments.len(), 2);
        assert_eq!(google_symbol("LSE", "ABC").as_deref(), Some("LON:ABC"));
        assert_eq!(google_symbol("NASDAQ", "AAPL"), None);
        // Coins listed as pairs go by the coin and its currency run together.
        assert_eq!(coin_symbol("BTC-USDT").as_deref(), Some("BTCUSD"));
        assert_eq!(coin_symbol("eth/eur").as_deref(), Some("ETHEUR"));
        assert_eq!(coin_symbol("XXBTZEUR").as_deref(), Some("BTCEUR"));
        assert_eq!(coin_symbol("ETHUSDT").as_deref(), Some("ETHUSD"));
        // A share with a class, a plain symbol and one currency for another are not coins.
        assert_eq!(coin_symbol("BRK-B"), None);
        assert_eq!(coin_symbol("AAPL"), None);
        assert_eq!(coin_symbol("EUR-USD"), None);

        let held = extract(positions, &suggest(positions));
        assert_eq!(held.positions.len(), 1);
        assert_eq!(
            (
                held.positions[0].symbol.as_str(),
                held.positions[0].quantity
            ),
            ("ABCL", Some(1300.0))
        );
        let activity: Vec<_> = file
            .activity
            .iter()
            .map(|t| ImportActivity {
                table: t.clone(),
                mapping: suggest(t),
            })
            .collect();
        assert!(activity
            .iter()
            .all(|a| a.mapping.kind == ImportKind::Activity));
        let got = assemble(Some(&held), &activity, &file.instruments);
        assert!(got.problems.is_empty(), "{:?}", got.problems);

        // Three purchases, each at its own cost with what was charged for it; they add up to the position.
        let lots: Vec<_> = got
            .positions
            .iter()
            .map(|p| {
                (
                    p.bought.clone().unwrap(),
                    p.quantity.unwrap(),
                    p.cost.unwrap(),
                )
            })
            .collect();
        assert_eq!(
            lots,
            vec![
                ("2026-06-26".to_string(), 250.0, 301.5),
                ("2026-06-26".to_string(), 1000.0, 1206.0),
                ("2026-06-29".to_string(), 50.0, 54.0),
            ]
        );
        // The holding keeps what the positions said of it, and gains the symbol Google has for it.
        let first = &got.positions[0];
        assert_eq!(first.name, "SOME LONDON COMPANY");
        assert_eq!(first.google.as_deref(), Some("LON:ABC"));
        assert!((first.price.unwrap() - 2.0).abs() < 1e-9);
        // What was bought and sold again is not held; the currency trade was never a holding.
        assert!(got.positions.iter().all(|p| p.symbol == "ABCL"));
        assert!(
            got.notes.iter().any(|n| n.starts_with("ABCL: 3 lots")),
            "{:?}",
            got.notes
        );

        // Into an account that has it as one lot, as a positions file alone leaves it: the lots take its place.
        let view = view(serde_json::json!([
            {"id": "h1", "key": "LON:ABC", "name": "", "reviewed": null, "lots": [lot(1300.0, "2026-12-03", "Broker")]},
        ]));
        let found = reconcile(&view, "Broker", &got, Some("2026-12-03"));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].change, ImportChange::Lots);
    }

    fn row(
        symbol: &str,
        name: &str,
        quantity: Option<f64>,
        bought: Option<&str>,
        cost: Option<f64>,
    ) -> FileRow {
        FileRow {
            line: 1,
            label: String::new(),
            symbol: symbol.into(),
            name: name.into(),
            quantity,
            cost,
            bought: bought.map(str::to_string),
            price: None,
            value: None,
            currency: None,
            asset_type: String::new(),
            note: String::new(),
            bond: false,
            maturity: None,
            coupon: None,
            google: None,
        }
    }

    fn reading(rows: Vec<FileRow>) -> ImportExtract {
        ImportExtract {
            positions: rows,
            ..Default::default()
        }
    }

    #[test]
    fn what_the_import_leaves_as_it_is_is_not_asked_for_its_lots() {
        // Two holdings without a day; the import changes only the second.
        let found = reading(vec![
            row("AAA", "Example One", Some(5.0), None, None),
            row("BBB", "Example Two", Some(7.0), None, None),
        ]);
        let proposal = |change, position| ImportProposal {
            change,
            position: Some(position),
            holding_id: None,
            title: String::new(),
            from: None,
            to: None,
            confirm: false,
            caution: String::new(),
        };
        let proposals = [
            proposal(ImportChange::Same, 0),
            proposal(ImportChange::More, 1),
        ];
        let asked = undated_changing(&found, &[], &proposals);
        assert_eq!(asked.len(), 1);
        assert_eq!(asked[0].symbol, "BBB");
        assert!(undated_changing(&found, &[], &proposals[..1]).is_empty());
    }

    #[test]
    fn what_has_no_day_is_listed_once_for_each_holding_and_cash_is_not() {
        let mut sweep = row("ZZMM", "Example Money Market Fund", Some(900.0), None, None);
        sweep.asset_type = "Cash & Money Market".into();
        let found = reading(vec![
            row(
                "AAA",
                "Example One",
                Some(10.0),
                Some("2024-01-02"),
                Some(100.0),
            ),
            row("AAA", "Example One", Some(5.0), None, None),
            row("BBB", "Example Two", Some(7.0), None, Some(70.0)),
            row("BBB", "Example Two", Some(3.0), None, None),
            row("", "Example Portfolio", Some(4.0), None, None),
            row("CCC", "Example Three", None, None, None),
            sweep,
        ]);
        let listed = undated(&found, &[]);
        assert_eq!(
            listed,
            vec![
                ImportUndated {
                    symbol: "AAA".into(),
                    name: "Example One".into(),
                    quantity: 5.0
                },
                ImportUndated {
                    symbol: "BBB".into(),
                    name: "Example Two".into(),
                    quantity: 10.0
                },
                // What has no symbol goes by its name.
                ImportUndated {
                    symbol: "Example Portfolio".into(),
                    name: String::new(),
                    quantity: 4.0
                },
            ]
        );
        assert!(lots_missing(&found, &[]));
        // What the user said is a bank account is cash, whatever it reads as.
        let said = [KindSaid {
            key: "BBB".into(),
            preset: ImportPreset::Bank,
        }];
        assert!(undated(&found, &said).iter().all(|u| u.symbol != "BBB"));
        // Every line with its day and cost: nothing is missing.
        let whole = reading(vec![row(
            "AAA",
            "",
            Some(10.0),
            Some("2024-01-02"),
            Some(100.0),
        )]);
        assert!(!lots_missing(&whole, &[]));
        assert!(undated(&whole, &[]).is_empty());
    }

    #[test]
    fn lots_typed_need_a_date_and_a_quantity_and_may_not_be_more_than_is_open() {
        let typed = |date: &str, bought: Option<&str>, quantity: &str, cost: &str| LotTyped {
            date: date.into(),
            bought: bought.map(str::to_string),
            quantity: quantity.into(),
            cost: cost.into(),
        };
        let good = typed_lots(
            &[
                typed("3/15/2021", Some("2021-03-15"), "1,000", "$2,500.50"),
                typed("", None, "", ""),
                typed("4/1/2022", Some("2022-04-01"), "5", ""),
            ],
            2000.0,
            "3/15/2021",
        );
        assert_eq!(
            good,
            LotsTyped::Lots {
                lots: vec![
                    LotGiven {
                        bought: "2021-03-15".into(),
                        quantity: 1000.0,
                        cost: Some(2500.5)
                    },
                    LotGiven {
                        bought: "2022-04-01".into(),
                        quantity: 5.0,
                        cost: None
                    },
                ]
            }
        );
        let reason = |result: LotsTyped| match result {
            LotsTyped::Refused { reason } => reason,
            other => panic!("{other:?}"),
        };
        assert_eq!(
            reason(typed_lots(
                &[typed("soon", None, "5", "")],
                10.0,
                "3/15/2021"
            )),
            "soon is not a date. Write it like 3/15/2021."
        );
        assert_eq!(
            reason(typed_lots(&[typed("", None, "5", "")], 10.0, "3/15/2021")),
            "A lot has no date. Write it like 3/15/2021."
        );
        assert_eq!(
            reason(typed_lots(
                &[typed("x", Some("2021-03-15"), "", "")],
                10.0,
                "x"
            )),
            "Each lot needs its quantity."
        );
        assert_eq!(
            reason(typed_lots(
                &[typed("x", Some("2021-03-15"), "12.5", "")],
                10.0,
                "x"
            )),
            "These add up to 12.5; only 10 is without a date."
        );
        // Nothing typed is nothing to place, and no complaint.
        assert_eq!(
            typed_lots(&[typed(" ", None, "", "")], 10.0, "x"),
            LotsTyped::Lots { lots: vec![] }
        );
    }

    #[test]
    fn a_date_is_in_doubt_only_where_no_date_of_the_file_settles_it() {
        let table = |text: &str| read(text.as_bytes());
        let ask = |text: &str| {
            let table = table(text);
            doubtful_date(&table, &suggest(&table))
        };
        let head = "Open Date,Quantity,Cost Basis\n";
        assert_eq!(
            ask(&format!("{head}05/09/2025,10,100\n03/03/2025,5,50\n")).as_deref(),
            Some("05/09/2025")
        );
        // One date with a day over twelve says which way round they all are.
        assert_eq!(
            ask(&format!("{head}05/09/2025,10,100\n05/21/2025,5,50\n")),
            None
        );
        // The year first, or the same figure twice: no doubt.
        assert_eq!(ask(&format!("{head}2025-05-09,10,100\n")), None);
        assert_eq!(ask(&format!("{head}03/03/2025,10,100\n")), None);
    }

    #[test]
    fn transactions_that_do_not_reach_back_far_enough_leave_the_rest_as_one_lot() {
        let (table, mapping) = vti_transactions();
        assert_eq!(mapping.kind, ImportKind::Activity);
        let (found, skipped) = trades(&table, &mapping);
        assert_eq!(found.len(), 3);
        assert_eq!(skipped.len(), 1);
        assert!(skipped[0].reason.contains("Qualified Dividend"));
        // The sale took the oldest: the half share and nine and a half of the thirty.
        let left = open_lots(&found);
        let vti = &left["VTI"];
        assert_eq!(vti.len(), 1);
        assert!((vti[0].quantity - 20.5).abs() < 1e-9);
        assert!((vti[0].cost.unwrap() - 8700.0 * 20.5 / 30.0).abs() < 1e-6);

        // The account holds 100: the transactions explain 20.5, and the rest is one lot without a day.
        let positions = ImportExtract {
            positions: vec![FileRow {
                line: 2,
                symbol: "VTI".into(),
                label: "VTI".into(),
                name: "VANGUARD TOTAL STOCK MARKET ETF".into(),
                quantity: Some(100.0),
                cost: Some(25_000.0),
                bought: None,
                price: Some(300.0),
                value: Some(30_000.0),
                currency: None,
                asset_type: String::new(),
                note: String::new(),
                bond: false,
                maturity: None,
                coupon: None,
                google: None,
            }],
            ..ImportExtract::default()
        };
        let got = assemble(
            Some(&positions),
            &[ImportActivity {
                table: table.clone(),
                mapping: mapping.clone(),
            }],
            &[],
        );
        // What was held before the transactions begin is the oldest, so the
        // sale of 10 took from that: both purchases in the file stand whole.
        assert_eq!(got.positions.len(), 3);
        assert_eq!(got.positions[0].bought.as_deref(), Some("2026-03-02"));
        assert_eq!(got.positions[0].quantity, Some(0.5));
        assert_eq!(got.positions[1].bought.as_deref(), Some("2026-06-01"));
        assert_eq!(got.positions[1].quantity, Some(30.0));
        let rest = &got.positions[2];
        assert_eq!((rest.bought.clone(), rest.quantity), (None, Some(69.5)));
        assert!((rest.cost.unwrap() - (25_000.0 - 8700.0 - 140.0)).abs() < 1e-6);
        assert!(
            got.notes.iter().any(|n| n.contains("explain 30.5 of 100")),
            "{:?}",
            got.notes
        );

        // A holding the transactions never mention is said, and keeps its one row.
        let mut two = positions.clone();
        two.positions.push(FileRow {
            symbol: "BND".into(),
            label: "BND".into(),
            ..positions.positions[0].clone()
        });
        let got = assemble(
            Some(&two),
            &[ImportActivity {
                table: table.clone(),
                mapping: mapping.clone(),
            }],
            &[],
        );
        assert!(
            got.notes[0].starts_with("BND: nothing in the transactions"),
            "{:?}",
            got.notes
        );
        assert!(got
            .positions
            .iter()
            .any(|p| p.symbol == "BND" && p.bought.is_none()));

        // More in the transactions than is held (a sale is missing from them): the oldest go.
        let mut fewer = positions.clone();
        fewer.positions[0].quantity = Some(5.0);
        let got = assemble(
            Some(&fewer),
            &[ImportActivity {
                table: table.clone(),
                mapping: mapping.clone(),
            }],
            &[],
        );
        assert_eq!(got.positions.len(), 1);
        assert_eq!(got.positions[0].quantity, Some(5.0));

        // A purchase whose money is in another currency than its price (the account's own): it cost
        // the quantity at its price, in the share's currency.
        let abroad = read("Date,Transaction Type,Symbol,Quantity,Price,Price Currency,Commission,Net Amount\n2026-06-26,Buy,ABCl,250,1.2,GBP,-2,-399.68\n".as_bytes());
        let (bought, _) = trades(&abroad, &suggest(&abroad));
        assert_eq!(
            (bought[0].amount, bought[0].currency.as_deref()),
            (Some(300.0), Some("GBP"))
        );

        // With no positions at all, what the transactions leave is offered, to be checked.
        let got = extract(&table, &mapping);
        assert!(got.partial);
        assert_eq!(got.positions.len(), 1);
        assert!((got.positions[0].quantity.unwrap() - 20.5).abs() < 1e-9);
        assert!(
            got.notes[0].contains("Check that against what you hold"),
            "{:?}",
            got.notes
        );
    }

    #[test]
    fn transactions_alone_are_fitted_to_what_the_app_holds() {
        let (table, mapping) = vti_transactions();
        // Transactions alone, into an account that has the holding as one lot without a day: the
        // app's holding is what is held, and it gains the lot the transactions know of.
        let app = view(serde_json::json!([
            {"id": "h1", "key": "VTI", "name": "", "reviewed": null, "lots": [
                {"id": "l1", "quantity": 100.0, "purchase_date": null, "cost_basis": 25000.0, "account": "Schwab"}]},
        ]));
        let one = [ImportActivity {
            table: table.clone(),
            mapping: mapping.clone(),
        }];
        let fitted = merge(&app, "Schwab", None, &one, &[]);
        assert_eq!(fitted.positions.len(), 3);
        assert_eq!(fitted.positions[1].bought.as_deref(), Some("2026-06-01"));
        assert_eq!(fitted.positions[2].quantity, Some(69.5));
        let changes = reconcile(&app, "Schwab", &fitted, None);
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].change, ImportChange::Lots);
        // Where the app already has every lot with its day and cost, nothing is proposed.
        let whole = view(serde_json::json!([
            {"id": "h1", "key": "VTI", "name": "", "reviewed": null, "lots": [
                {"id": "l1", "quantity": 60.0, "purchase_date": "2019-01-02", "cost_basis": 9000.0, "account": "Schwab"},
                {"id": "l2", "quantity": 40.0, "purchase_date": "2026-06-01", "cost_basis": 11600.0, "account": "Schwab"}]},
        ]));
        let kept = merge(&whole, "Schwab", None, &one, &[]);
        assert!(reconcile(&whole, "Schwab", &kept, None)
            .iter()
            .all(|c| c.change == ImportChange::Same));
        // Lots the app has for something the transactions never mention stand as they are: no
        // change, and nothing of it counted as without a day.
        let other = view(serde_json::json!([
            {"id": "h9", "key": "BND", "name": "", "reviewed": null, "lots": [
                {"id": "l9", "quantity": 50.0, "purchase_date": "2018-03-04", "cost_basis": 4000.0, "account": "Schwab"}]},
        ]));
        let quiet = merge(&other, "Schwab", None, &one, &[]);
        // And what the transactions hold that the account in the app does not is passed over.
        assert!(quiet.positions.iter().all(|p| p.symbol == "BND"));
        let bnd: Vec<_> = quiet
            .positions
            .iter()
            .filter(|p| p.symbol == "BND")
            .collect();
        assert_eq!(bnd.len(), 1);
        assert_eq!(bnd[0].bought.as_deref(), Some("2018-03-04"));
        assert!(reconcile(&other, "Schwab", &quiet, None)
            .iter()
            .filter(|c| c.holding_id.as_deref() == Some("h9"))
            .all(|c| c.change == ImportChange::Same));

        // Into an account that has nothing, what the transactions leave is offered as new.
        let fresh = merge(&app, "Another", None, &one, &[]);
        assert!((fresh.positions[0].quantity.unwrap() - 20.5).abs() < 1e-9);
    }

    #[test]
    fn shares_moved_without_money_come_and_go_by_the_sign_of_their_quantity() {
        // Shares transferred out are no longer held; shares journaled in are, with no day or cost.
        let moves = read(
            "Date,Action,Symbol,Description,Quantity,Price,Fees & Comm,Amount\n\
09/15/2026,Security Transfer,91282CAA1,US TREASURY BILL,\"-5,000\",,,\n\
08/20/2026,Journaled Shares,KO,COCA COLA CO,12,,,\n\
07/25/2026,Buy,91282CAA1,US TREASURY BILL,\"5,000\",$98.00,,\"-$4,900.00\"\n"
                .as_bytes(),
        );
        let (moved, _) = trades(&moves, &suggest(&moves));
        assert_eq!(moved.len(), 3);
        let left = open_lots(&moved);
        // Priced for a hundred of face: what it cost is the money of the row.
        assert_eq!(
            moved.iter().find(|t| t.quantity == 5000.0).unwrap().amount,
            Some(4900.0)
        );
        assert!(!left.contains_key("91282CAA1"));
        assert_eq!(
            (
                left["KO"][0].date.clone(),
                left["KO"][0].quantity,
                left["KO"][0].cost
            ),
            (None, 12.0, None)
        );
    }

    #[test]
    fn a_fund_that_pays_at_a_pace_gets_its_dividend_from_its_latest_payments() {
        let fund = |rows: &str| {
            let table = read(
                format!("Date,Action,Symbol,Description,Quantity,Price,Fees & Comm,Amount\n{rows}")
                    .as_bytes(),
            );
            [ImportActivity {
                mapping: suggest(&table),
                table,
            }]
        };
        // 100 held since before, 100 more bought in October.
        let holds = view(serde_json::json!([
            {"id": "b1", "key": "BNDX", "name": "", "reviewed": null, "price_source": "ticker", "quantity": 200.0,
             "dividend": null, "yield_pct": null, "income_monthly": null, "bond": null, "asset_type": "Bonds", "debt": false,
             "distributions": [],
             "lots": [lot(100.0, "2025-01-10", "Trust"), lot(100.0, "2026-10-15", "Trust")]},
        ]));
        // Three months in a row, though only three months of them: a month's
        // payment for one unit is 0.20, 0.21, 0.20.
        let monthly = fund(
            "11/20/2026,Cash Dividend,BNDX,SOME BOND ETF,,,,$40.00\n\
10/14/2026,Cash Dividend,BNDX,SOME BOND ETF,,,,$21.00\n\
09/20/2026,Cash Dividend,BNDX,SOME BOND ETF,,,,$20.00\n",
        );
        let got = income(
            &holds,
            "Trust",
            &merge(&holds, "Trust", None, &monthly, &[]),
        );
        assert_eq!(got.holdings[0].dividend, Some(2.4));
        assert!(got.holdings[0].pay_months.is_empty());
        // Every quarter, two of them so far: 0.50 a unit each time.
        let quarterly = fund(
            "11/20/2026,Cash Dividend,BNDX,SOME BOND ETF,,,,$100.00\n\
08/20/2026,Cash Dividend,BNDX,SOME BOND ETF,,,,$50.00\n",
        );
        let got = income(
            &holds,
            "Trust",
            &merge(&holds, "Trust", None, &quarterly, &[]),
        );
        assert_eq!(got.holdings[0].dividend, Some(2.0));
        assert_eq!(got.holdings[0].pay_months, vec![2, 5, 8, 11]);
        // One payment is no pace.
        let once = fund("11/20/2026,Cash Dividend,BNDX,SOME BOND ETF,,,,$100.00\n");
        let got = income(&holds, "Trust", &merge(&holds, "Trust", None, &once, &[]));
        assert_eq!(got.holdings[0].dividend, None);
        // Each payment is listed with what becomes of it.
        assert_eq!(got.lines.len(), 1);
        assert_eq!(got.lines[0].fate, ImportPaidFate::Added);
        assert_eq!(
            (got.lines[0].date.as_str(), got.lines[0].amount),
            ("2026-11-20", 100.0)
        );
        // Something the account does not hold is said to be left out.
        let other = fund("11/20/2026,Cash Dividend,QQQZ,SOME OTHER FUND,,,,$5.00\n");
        let got = income(&holds, "Trust", &merge(&holds, "Trust", None, &other, &[]));
        assert_eq!(got.lines[0].fate, ImportPaidFate::LeftOut);
        assert_eq!(got.lines[0].title, "QQQZ");
    }

    #[test]
    fn a_fund_of_bonds_is_told_from_a_bond_and_from_a_money_market_fund() {
        for name in [
            "SOME SHORT-TERM TREASURY INDEX FUND ETF SHARES",
            "Some Core U.S. Aggregate Bond ETF",
            "SOME TOTAL BOND MARKET INDEX FUND",
            "Some TIPS Bond ETF",
            "Some Municipal Fund",
            "SOME HIGH YIELD CORPORATE ETF",
        ] {
            assert!(is_bond_fund(name), "{name}");
        }
        for name in [
            "US TREASUR NT 3.5%06/29UST NOTE DUE 06/30/29",
            "US TREASURY BILL",
            "SOME TREASURY MONEY FUND",
            "Some Treasury Money Market Fund",
            "SOME TOTAL STOCK MARKET ETF",
            "Some Bank Corp",
        ] {
            assert!(!is_bond_fund(name), "{name}");
        }
        let row = |symbol: &str, name: &str, kind: &str| FileRow {
            symbol: symbol.into(),
            label: symbol.into(),
            name: name.into(),
            quantity: Some(10.0),
            price: Some(58.0),
            value: Some(580.0),
            asset_type: kind.into(),
            ..FileRow::default()
        };
        let etf = row(
            "VGSH",
            "SOME SHORT-TERM TREASURY ETF",
            "ETFs & Closed End Funds",
        );
        assert_eq!(preset_of(&etf), ImportPreset::BondFund);
        // Its symbol is what it is followed by, and it is a bond fund in the app.
        let sample = view(serde_json::json!([]));
        let extract = ImportExtract {
            positions: vec![etf.clone()],
            ..ImportExtract::default()
        };
        let proposals = reconcile(&sample, "Trust", &extract, Some("2026-12-04"));
        let made = steps(
            &sample,
            "Trust",
            &extract,
            &proposals[0],
            None,
            None,
            Some("2026-12-04"),
        );
        let ImportStep::AddHolding { holding, .. } = &made[0] else {
            panic!("no holding added");
        };
        assert_eq!(
            (
                holding.key.as_str(),
                holding.asset_type.as_str(),
                holding.subtype.as_str()
            ),
            ("VGSH", "Bonds", "Funds")
        );
        assert!(matches!(holding.price, crate::edits::PriceInput::Ticker));
        // No symbol: nothing to follow, so not this kind.
        assert_ne!(
            preset_of(&row("", "SOME BOND INDEX PORTFOLIO", "")),
            ImportPreset::BondFund
        );
    }

    #[test]
    fn cash_that_pays_every_month_gets_a_rate_from_its_latest_month() {
        // A money market fund held at a price of one: its balance and its
        // rate both moved over the year, so the latest month says most.
        let fund = read(
            "Date,Action,Symbol,Description,Quantity,Price,Fees & Comm,Amount\n\
11/30/2026,Qual Div Reinvest,MMFXX,SOME MONEY FUND,,,,$150.00\n\
10/30/2026,Qual Div Reinvest,MMFXX,SOME MONEY FUND,,,,$260.00\n\
09/30/2026,Qual Div Reinvest,MMFXX,SOME MONEY FUND,,,,$255.00\n\
01/30/2026,Qual Div Reinvest,MMFXX,SOME MONEY FUND,,,,$40.00\n"
                .as_bytes(),
        );
        let activity = [ImportActivity {
            mapping: suggest(&fund),
            table: fund,
        }];
        let held = |extra: serde_json::Value| {
            let mut holding = serde_json::json!(
                {"id": "m1", "key": "MMFXX", "name": "", "reviewed": null, "asset_type": "Cash", "price_source": "manual",
                 "quantity": 50000.0, "price": 1.0, "distributions": [], "debt": false,
                 "dividend": null, "yield_pct": null, "income_monthly": null, "bond": null,
                 "lots": [{"id": "l1", "quantity": 50000.0, "purchase_date": null, "cost_basis": 50000.0, "account": "Trust"}]});
            for (key, value) in extra.as_object().unwrap() {
                holding[key] = value.clone();
            }
            view(serde_json::json!([holding]))
        };
        let funds = held(serde_json::json!({}));
        let read_in = merge(&funds, "Trust", None, &activity, &[]);
        let got = income(&funds, "Trust", &read_in);
        // 150 a month is 1,800 a year on 50,000.
        assert_eq!(got.holdings[0].yield_pct, Some(3.6));
        assert_eq!(got.holdings[0].dividend, None);
        // One that has a rate already keeps it.
        let rated = held(serde_json::json!({"yield_pct": 4.0}));
        assert_eq!(
            income(&rated, "Trust", &read_in).holdings[0].yield_pct,
            None
        );
        // Two months are no rhythm.
        let few = read(
            "Date,Action,Symbol,Description,Quantity,Price,Fees & Comm,Amount\n\
11/30/2026,Qual Div Reinvest,MMFXX,SOME MONEY FUND,,,,$150.00\n\
10/30/2026,Qual Div Reinvest,MMFXX,SOME MONEY FUND,,,,$260.00\n"
                .as_bytes(),
        );
        let short = merge(
            &funds,
            "Trust",
            None,
            &[ImportActivity {
                mapping: suggest(&few),
                table: few,
            }],
            &[],
        );
        assert_eq!(income(&funds, "Trust", &short).holdings[0].yield_pct, None);
    }

    #[test]
    fn dividends_and_interest_become_payments_and_are_not_added_twice() {
        // Dividends and interest in the transactions become payments of the holdings the app has.
        let paying = read(
            "Date,Action,Symbol,Description,Quantity,Price,Fees & Comm,Amount\n\
11/20/2026,Qualified Dividend,VTI,VANGUARD,,,,$90.00\n\
11/20/2026,Foreign Tax Paid,VTI,VANGUARD,,,,-$5.00\n\
08/20/2026,Qualified Dividend,VTI,VANGUARD,,,,$80.00\n\
05/20/2026,Qualified Dividend,VTI,VANGUARD,,,,$80.00\n\
02/20/2026,Qualified Dividend,VTI,VANGUARD,,,,$75.00\n\
02/25/2026,Special Dividend,VTI,VANGUARD,,,,$900.00\n\
10/30/2026,Credit Interest,,BANK INT,,,,$1.25\n\
10/30/2026,Margin Interest,,DEBIT,,,,-$3.00\n\
09/15/2026,Cash Dividend,GONE,SOLD SINCE,,,,$7.00\n\
06/01/2026,Buy,VTI,VANGUARD,30,$290.00,,\"-$8,700.00\"\n"
                .as_bytes(),
        );
        let with_income = [ImportActivity {
            mapping: suggest(&paying),
            table: paying,
        }];
        let holds = view(serde_json::json!([
            {"id": "h1", "key": "VTI", "name": "", "reviewed": null, "price_source": "ticker", "quantity": 100.0,
             "dividend": null, "yield_pct": null, "income_monthly": null, "bond": null, "asset_type": "Stocks", "debt": false,
             "distributions": [{"date": "2026-05-20", "amount": 80.0, "kind": "Dividend", "note": ""}],
             "lots": [{"id": "l1", "quantity": 100.0, "purchase_date": null, "cost_basis": 25000.0, "account": "Schwab"}]},
        ]));
        let read_in = merge(&holds, "Schwab", None, &with_income, &[]);
        assert_eq!(read_in.payments.len(), 7);
        let got = income(&holds, "Schwab", &read_in);
        // The one sold since and the interest with no cash holding to go to are left out.
        assert_eq!(got.left_out, 2);
        let vti = &got.holdings[0];
        // May's is there already; November's is what arrived after the tax.
        assert_eq!((vti.added, vti.total), (4, 85.0 + 80.0 + 75.0 + 900.0));
        assert_eq!(vti.payments.len(), 5);
        // Four quarters, 0.85, 0.80, 0.80 and (with the special one) 9.75 a
        // unit: the middle of them, four times.
        assert_eq!(vti.dividend, Some(3.3));
        assert_eq!(vti.pay_months, vec![2, 5, 8, 11]);
        // A fund kept under its symbol and the account's name, paid by a shortened word for a dividend.
        let fund = read(
            "Date,Action,Symbol,Description,Quantity,Price,Fees & Comm,Amount\n\
11/16/2026,Qual Div Reinvest,MMFXX,SOME TREASURY MONEY FUND,,,,$41.10\n\
11/16/2026,Reinvest Shares,MMFXX,SOME TREASURY MONEY FUND,41.1,$1.00,,-$41.10\n"
                .as_bytes(),
        );
        let funds = view(serde_json::json!([
            {"id": "m1", "key": "MMFXX (Trust)", "name": "", "reviewed": null, "asset_type": "Cash", "distributions": [],
             "lots": [{"id": "l1", "quantity": 5000.0, "purchase_date": null, "cost_basis": 5000.0, "account": "Trust"}]},
        ]));
        let read_fund = merge(
            &funds,
            "Trust",
            None,
            &[ImportActivity {
                mapping: suggest(&fund),
                table: fund,
            }],
            &[],
        );
        let paid_fund = income(&funds, "Trust", &read_fund);
        assert_eq!(
            (
                paid_fund.holdings.len(),
                paid_fund.holdings[0].added,
                paid_fund.left_out
            ),
            (1, 1, 0)
        );

        // Importing again adds no payment; the estimate, where it was not
        // kept, is still offered, and with it kept there is nothing to do.
        let mut after = holds.clone();
        after.holdings[0].distributions = vti.payments.clone();
        let again = income(&after, "Schwab", &read_in);
        assert_eq!(
            (again.holdings[0].added, again.holdings[0].dividend),
            (0, vti.dividend)
        );
        after.holdings[0].dividend = vti.dividend;
        assert!(income(&after, "Schwab", &read_in).holdings.is_empty());
    }

    #[test]
    fn a_journal_entry_and_its_reverse_change_nothing_and_a_new_name_keeps_the_lots() {
        // A journal entry out and in again changes nothing: the lot keeps its day and cost. A change
        // of name carries the lot over to the new symbol.
        let journal = read(
            "Date,Action,Symbol,Description,Quantity,Price,Fees & Comm,Amount\n\
06/20/2026,Name Change,NEWCO,NEW NAME,40,,,\n\
06/20/2026,Name Change,OLDCO,OLD NAME,-40,,,\n\
03/14/2025,Journal,VEA,VANGUARD,100,,,\n\
03/14/2025,Journal,VEA,VANGUARD,-100,,,\n\
02/18/2025,Buy,OLDCO,OLD NAME,40,$10.00,,-$400.00\n\
01/30/2025,Buy,VEA,VANGUARD,100,$50.00,,\"-$5,000.00\"\n"
                .as_bytes(),
        );
        let (rows, _) = trades(&journal, &suggest(&journal));
        let kept = open_lots(&rows);
        assert_eq!(
            kept["VEA"],
            vec![OpenLot {
                date: Some("2025-01-30".into()),
                quantity: 100.0,
                cost: Some(5000.0)
            }]
        );
        assert!(!kept.contains_key("OLDCO"));
        assert_eq!(
            kept["NEWCO"],
            vec![OpenLot {
                date: Some("2025-02-18".into()),
                quantity: 40.0,
                cost: Some(400.0)
            }]
        );
    }

    #[test]
    fn a_savings_plan_download_has_two_tables_and_a_fund_with_no_symbol() {
        // A college savings plan's download: what is held, an empty line, then the transactions,
        // with a name and no symbol anywhere. The fund goes by its name and gains its lots.
        let plan = "Fund Account Number,Fund Name,Price,Shares,Total Value\n\
123456789-01,Growth Portfolio,$20.00,150.5000,\"$3,010.00\"\n\
\n\
Account Number,Trade Date,Process Date,Transaction Type,Transaction Description,Investment Name,Share Price,Shares,Gross Amount,Net Amount\n\
123456789-01,03/14/2025,03/14/2025,1234 Contribution ACH,1234 Contribution ACH,Growth Portfolio,$18.00,100.0000,\"$1,800\",\"$1,800\"\n\
123456789-01,09/15/2025,09/15/2025,1234 Contribution ACH,1234 Contribution ACH,Growth Portfolio,$19.80,50.5000,$999.90,$999.90\n";
        let both = read_file(plan.as_bytes());
        let held_table = both
            .positions
            .as_ref()
            .expect("the first table is what is held");
        assert_eq!(both.activity.len(), 1);
        let held_plan = extract(held_table, &suggest(held_table));
        assert_eq!(held_plan.positions.len(), 1, "{:?}", held_plan.problems);
        let moves: Vec<_> = both
            .activity
            .iter()
            .map(|t| ImportActivity {
                table: t.clone(),
                mapping: suggest(t),
            })
            .collect();
        let fitted_plan = assemble(Some(&held_plan), &moves, &[]);
        assert!(
            fitted_plan.problems.is_empty(),
            "{:?}",
            fitted_plan.problems
        );
        let plan_lots: Vec<_> = fitted_plan
            .positions
            .iter()
            .map(|p| {
                (
                    p.symbol.clone(),
                    p.name.clone(),
                    p.bought.clone(),
                    p.quantity,
                    p.cost,
                )
            })
            .collect();
        assert_eq!(
            plan_lots,
            vec![
                (
                    String::new(),
                    "Growth Portfolio".to_string(),
                    Some("2025-03-14".to_string()),
                    Some(100.0),
                    Some(1800.0)
                ),
                (
                    String::new(),
                    "Growth Portfolio".to_string(),
                    Some("2025-09-15".to_string()),
                    Some(50.5),
                    Some(999.9)
                ),
            ]
        );
    }

    #[test]
    fn which_figure_of_a_date_is_the_month_is_told_by_dates_alone() {
        // Which of a date's figures is the month is told by dates alone: a price of 18.00 or a
        // quantity of 25.5 says nothing (they once made 1/2/2025 the first of February).
        assert_eq!(day_first(&["1/2/2025", "18.00", "25.5", "150.5000"]), None);
        assert_eq!(
            day_first(&["1/2/2025", "3/14/2025 as of 3/13/2025"]),
            Some(false)
        );
        assert_eq!(day_first(&["1/2/2025", "14.03.2025"]), Some(true));
        assert_eq!(day_first(&["13/2/2025", "2/13/2025"]), None);
        let unsure = read(
            "Symbol,Quantity,Price,Date Acquired,Cost Basis\nVTI,25.5,18.00,1/2/2025,459.00\n"
                .as_bytes(),
        );
        assert_eq!(unsure.day_first, None);
        // And a list of lots with the day each was acquired is holdings, not transactions.
        assert_eq!(suggest(&unsure).kind, ImportKind::Holdings);
        // With nothing to tell by, the date is not guessed.
        assert_eq!(date("1/2/2025", None), None);
        assert_eq!(
            date("1/2/2025", Some(false)).map(dates::iso).as_deref(),
            Some("2025-01-02")
        );
    }

    #[test]
    fn an_exchange_of_one_fund_for_another_carries_the_lots_over() {
        // One fund exchanged for another (a savings plan's portfolio changed): what was bought of
        // the old is held as the new, with its days and costs, at the rate of the exchange. The
        // quantities carry no sign; the words Out and In say which way.
        let swap = read(
            "Trade Date,Transaction Type,Investment Name,Share Price,Shares,Net Amount\n\
03/14/2025,Contribution,Old Portfolio,$10.00,100.0000,\"$1,000.00\"\n\
09/15/2025,Contribution,Old Portfolio,$12.50,40.0000,$500.00\n\
11/20/2025,Exchange Out,Old Portfolio,$15.00,140.0000,\"$2,100.00\"\n\
11/20/2025,Exchange In,New Portfolio,$20.00,105.0000,\"$2,100.00\"\n\
12/15/2025,Contribution,New Portfolio,$21.00,10.0000,$210.00\n"
                .as_bytes(),
        );
        let (swapped, left_out) = trades(&swap, &suggest(&swap));
        assert_eq!((swapped.len(), left_out.len()), (5, 0));
        let after = open_lots(&swapped);
        assert_eq!(after.len(), 1);
        let new: Vec<_> = after
            .values()
            .next()
            .unwrap()
            .iter()
            .map(|l| (l.date.clone().unwrap(), l.quantity, l.cost.unwrap()))
            .collect();
        assert_eq!(
            new,
            vec![
                ("2025-03-14".to_string(), 75.0, 1000.0),
                ("2025-09-15".to_string(), 30.0, 500.0),
                ("2025-12-15".to_string(), 10.0, 210.0),
            ]
        );
    }

    #[test]
    fn a_file_given_as_transactions_is_read_as_transactions() {
        let (table, _) = vti_transactions();
        // A file given as transactions is read as transactions, whatever its headings.
        assert_eq!(
            suggest_as(&table, Some(ImportKind::Activity)).kind,
            ImportKind::Activity
        );
        let valued = read(
            "Trade Date,Action,Symbol,Quantity,Price,Value\n06/01/2026,Buy,VTI,30,290,8700\n"
                .as_bytes(),
        );
        assert_eq!(suggest(&valued).kind, ImportKind::Activity);
    }

    /// A broker's transactions with a word for what each row did; newest first; a dividend among them.
    fn vti_transactions() -> (ImportTable, ImportMapping) {
        let text = "Date,Action,Symbol,Description,Quantity,Price,Fees & Comm,Amount\n\
11/20/2026,Qualified Dividend,VTI,VANGUARD TOTAL STOCK MARKET ETF,,,,$12.40\n\
10/15/2026,Sell,VTI,VANGUARD TOTAL STOCK MARKET ETF,10,$310.00,$0.05,\"$3,099.95\"\n\
06/01/2026,Buy,VTI,VANGUARD TOTAL STOCK MARKET ETF,30,$290.00,,\"-$8,700.00\"\n\
03/02/2026,Reinvest Shares,VTI,VANGUARD TOTAL STOCK MARKET ETF,0.5,$280.00,,-$140.00\n";
        let table = read(text.as_bytes());
        let mapping = suggest(&table);
        (table, mapping)
    }

    /// Transactions with a word the app does not know, a fund with no symbol, and nothing said
    /// of how much is held.
    const UNKNOWN: &str =
        "Trade Date,Transaction Type,Investment Name,Share Price,Shares,Net Amount\n\
03/14/2025,1234 Payroll Deduction,Target Fund,$10.00,100.0000,\"$1,000.00\"\n\
09/15/2025,5678 Payroll Deduction,Target Fund,$12.50,40.0000,$500.00\n\
10/20/2025,Fee Recapture,Target Fund,$12.00,2.0000,$24.00\n";

    #[test]
    fn a_word_the_app_does_not_know_is_asked_about_and_then_kept() {
        let table = read(UNKNOWN.as_bytes());
        let mut mapping = suggest_as(&table, Some(ImportKind::Activity));
        // Two words, the numbers before them left off; neither is known.
        let found = actions(&table, &mapping);
        assert_eq!(
            found
                .iter()
                .map(|f| (f.word.as_str(), f.rows, f.means))
                .collect::<Vec<_>>(),
            vec![("payroll deduction", 2, None), ("fee recapture", 1, None)]
        );
        // Until it is said, their rows are left out, and say why.
        let (none, skipped) = trades(&table, &mapping);
        assert!(none.is_empty());
        assert!(skipped
            .iter()
            .all(|s| s.reason.starts_with("not known what it is")));
        // Said: the one is a purchase, the other shares taken out.
        mapping.actions = vec![
            ActionSaid {
                word: "payroll deduction".into(),
                means: ImportAction::Buy,
            },
            ActionSaid {
                word: "fee recapture".into(),
                means: ImportAction::MovedOut,
            },
        ];
        let found = actions(&table, &mapping);
        assert!(found.iter().all(|f| f.said && f.means.is_some()));
        let lots = open_lots(&trades(&table, &mapping).0);
        let held: Vec<_> = lots
            .values()
            .next()
            .unwrap()
            .iter()
            .map(|l| l.quantity)
            .collect();
        assert_eq!(held, vec![98.0, 40.0]);
        // Each comes with one of its rows to know it by.
        assert!(
            found[0].example.contains("Target Fund"),
            "{}",
            found[0].example
        );
        // A word found only on rows of the account's cash is not asked about.
        let sweep = read(
            "Trade Date,Type,Description,Ticker,Quantity,Price USD,Amount USD\n\
11/21/2026,DBS,BANK DEPOSIT SWEEP,QXSWP,500,1.00,-500.00\n\
11/25/2026,WDL,BANK DEPOSIT SWEEP,QXSWP,-200,1.00,200.00\n\
11/26/2026,XFR,SOME FUND,ABCDX,10,20.00,\n"
                .as_bytes(),
        );
        let asked: Vec<_> = actions(&sweep, &suggest(&sweep))
            .into_iter()
            .filter(|a| a.means.is_none())
            .map(|a| a.word)
            .collect();
        assert_eq!(asked, vec!["xfr".to_string()]);
        // What the user says of a word the app thought it knew wins.
        let known = read(
            "Date,Action,Symbol,Quantity,Price,Amount\n06/01/2026,Buy,VTI,30,290,8700\n".as_bytes(),
        );
        let mut other = suggest(&known);
        assert_eq!(actions(&known, &other)[0].means, Some(ImportAction::Buy));
        other.actions = vec![ActionSaid {
            word: "buy".into(),
            means: ImportAction::Ignore,
        }];
        assert!(trades(&known, &other).0.is_empty());
        // It is kept with the setup.
        let kept = setups_from(
            &serde_json::to_string(&[ImportSetup {
                account: "Plan".into(),
                mapping: mapping.clone(),
            }])
            .unwrap(),
        );
        assert_eq!(kept[0].mapping.actions, mapping.actions);
    }

    #[test]
    fn a_symbol_can_be_given_for_what_the_file_only_names() {
        let table = read(UNKNOWN.as_bytes());
        let mut mapping = suggest_as(&table, Some(ImportKind::Activity));
        mapping.actions = vec![ActionSaid {
            word: "payroll deduction".into(),
            means: ImportAction::Buy,
        }];
        // By its name, with nothing said.
        let by_name = extract(&table, &mapping);
        assert!(by_name
            .positions
            .iter()
            .all(|p| p.symbol.is_empty() && p.name == "Target Fund"));
        // Given a symbol, every row of that name goes by it.
        mapping.aliases = vec![Alias {
            from: "target fund".into(),
            to: "vtivx".into(),
        }];
        let by_symbol = extract(&table, &mapping);
        assert_eq!(by_symbol.positions.len(), 2);
        assert!(by_symbol.positions.iter().all(|p| p.symbol == "VTIVX"));
        // A positions file is read the same way.
        let held = read("Fund Name,Shares,Total Value\nTarget Fund,140,1750\n".as_bytes());
        let mut how = suggest(&held);
        how.aliases = mapping.aliases.clone();
        assert_eq!(extract(&held, &how).positions[0].symbol, "VTIVX");
    }

    #[test]
    fn how_much_is_held_can_be_said_where_the_files_do_not() {
        let table = read(UNKNOWN.as_bytes());
        let mut mapping = suggest_as(&table, Some(ImportKind::Activity));
        mapping.actions = vec![ActionSaid {
            word: "payroll deduction".into(),
            means: ImportAction::Buy,
        }];
        let read_in = extract(&table, &mapping);
        let lots = |e: &ImportExtract| -> Vec<(Option<String>, f64, Option<f64>)> {
            e.positions
                .iter()
                .map(|p| (p.bought.clone(), p.quantity.unwrap(), p.cost))
                .collect()
        };
        assert_eq!(lots(&read_in).iter().map(|l| l.1).sum::<f64>(), 140.0);
        // More is held than the transactions bought: the rest is one lot without a day or cost.
        let more = held_now(&read_in, "Target Fund", 200.0);
        assert_eq!(
            lots(&more),
            vec![
                (Some("2025-03-14".to_string()), 100.0, Some(1000.0)),
                (Some("2025-09-15".to_string()), 40.0, Some(500.0)),
                (None, 60.0, None),
            ]
        );
        // Said again, it is the same lot that grows or shrinks.
        assert_eq!(
            lots(&held_now(&more, "Target Fund", 210.0))[2],
            (None, 70.0, None)
        );
        // Fewer: what has no day goes first, then the oldest, part of a lot at its share of the cost.
        assert_eq!(lots(&held_now(&more, "target fund", 140.0)).len(), 2);
        assert_eq!(
            lots(&held_now(&more, "Target Fund", 90.0)),
            vec![
                (Some("2025-03-14".to_string()), 50.0, Some(500.0)),
                (Some("2025-09-15".to_string()), 40.0, Some(500.0)),
            ]
        );
        // The same quantity, or something not in the reading, changes nothing.
        assert_eq!(held_now(&read_in, "Target Fund", 140.0), read_in);
        assert_eq!(held_now(&read_in, "Another", 5.0), read_in);
    }

    #[test]
    fn a_positions_file_with_dates_and_an_account_type_is_not_transactions() {
        // A bank's positions download with many columns: a pricing date, an account type, a value.
        let wide = read("Asset Class,Description,Ticker,Quantity,Price,Pricing Date,Value,Cost,Acquisition Date,Buy/Call Amount,Acct Type\n\
Equity,SOME FUND,ABCDX,10,20,12/04/2026 07:00:00,200,150,,,Brokerage\n\
Cash,US DOLLAR,,-5,1,,-5,,,,Brokerage\n\
\n\
Footnotes\n\
1,This row is a note about the figures above\n".as_bytes());
        let mapping = suggest(&wide);
        assert_eq!(mapping.kind, ImportKind::Holdings);
        // Its account type is not what a row did, and its footnotes are no rows.
        assert_eq!(mapping.column(ImportField::Action), None);
        assert_eq!(wide.rows.len(), 3);
        let got = extract(&wide, &mapping);
        assert!(got.skipped.is_empty(), "{:?}", got.skipped);
        assert!(got.problems.is_empty(), "{:?}", got.problems);
        // Transactions with an account's type and a type of their own: the second is what each row did.
        let typed = read(
            "Trade Date,Account Type,Type,Description,Ticker,Quantity,Price USD,Amount USD\n\
11/03/2026,Brokerage,Buy,SOME FUND,ABCDX,10,20.00,-200.00\n\
11/20/2026,Brokerage,Dividend,SOME FUND,ABCDX,,,3.10\n"
                .as_bytes(),
        );
        let how = suggest(&typed);
        assert_eq!(how.kind, ImportKind::Activity);
        assert_eq!(how.column(ImportField::Action), Some(2));
        assert!(
            actions(&typed, &how).iter().all(|a| a.means.is_some()),
            "{:?}",
            actions(&typed, &how)
        );
        assert_eq!(trades(&typed, &how).0.len(), 1);
        assert_eq!(payments(&typed, &how).len(), 1);
        assert_eq!(got.positions[0].symbol, "ABCDX");
        assert_eq!(got.positions[0].quantity, Some(10.0));
        // Transactions that say what each row did stay transactions, with a value column or without.
        let moves = read(
            "Trade Date,Type,Symbol,Quantity,Price,Amount\n06/01/2026,Buy,VTI,30,290,8700\n"
                .as_bytes(),
        );
        assert_eq!(suggest(&moves).kind, ImportKind::Activity);
    }

    #[test]
    fn headings_with_no_rows_under_them_are_still_headings() {
        // A download of a period in which nothing happened: the headings, then notes.
        let empty = read(
            "Run Date,Action,Symbol,Description,Price,Quantity,Amount\n\n\
\"The data and information in this file is provided for your own use.\"\n\
\"Date downloaded 12/05/2026\"\n"
                .as_bytes(),
        );
        assert_eq!(empty.header, Some(0));
        let mapping = suggest(&empty);
        assert_eq!(mapping.kind, ImportKind::Activity);
        assert!(mapping.missing().is_empty(), "{:?}", mapping.missing());
        // It reads, and says that there is nothing in it.
        let got = extract(&empty, &mapping);
        assert!(got.positions.is_empty());
        assert_eq!(
            got.problems,
            vec!["There are no purchases or sales in the transactions given.".to_string()]
        );
        // Beside positions it changes nothing and is no problem.
        let held =
            read("Symbol,Description,Quantity,Current value\nABCDX,SOME FUND,10,200\n".as_bytes());
        let positions = extract(&held, &suggest(&held));
        let both = assemble(
            Some(&positions),
            &[ImportActivity {
                table: empty,
                mapping,
            }],
            &[],
        );
        assert_eq!(both.positions.len(), 1);
        assert!(both.problems.is_empty(), "{:?}", both.problems);
    }

    #[test]
    fn tables_of_the_same_headings_are_put_together_in_the_order_of_their_days() {
        let head = "Plan statement\nTrade Date,Transaction Type,Investment Name,Share Price,Shares,Net Amount\n";
        let table = |rows: &str| {
            let table = read(format!("{head}{rows}").as_bytes());
            ImportActivity {
                mapping: suggest(&table),
                table,
            }
        };
        let later = table("12/15/2025,Contribution,Fund,$21.00,10,$210.00\n09/15/2025,Contribution,Fund,$20.00,5,$100.00\n");
        let earlier = table("09/15/2025,Contribution,Fund,$20.00,5,$100.00\n03/14/2024,Contribution,Fund,$10.00,100,\"$1,000.00\"\n");
        let other = {
            let table = read(
                "Date,Action,Symbol,Quantity,Price,Amount\n06/01/2026,Buy,VTI,30,290,8700\n"
                    .as_bytes(),
            );
            ImportActivity {
                mapping: suggest(&table),
                table,
            }
        };
        let got = stitch(&[later.clone(), other.clone(), earlier]);
        // The two of the same headings are one; the third stays by itself.
        assert_eq!(got.len(), 2);
        let days: Vec<&str> = got[0]
            .table
            .rows
            .iter()
            .skip(1)
            .map(|r| r[0].as_str())
            .collect();
        // The most recent first, and the row both downloads had is there once.
        assert_eq!(days, vec!["12/15/2025", "09/15/2025", "03/14/2024"]);
        assert_eq!(got[0].mapping.header, Some(0));
        assert_eq!(got[0].table.rows[0][0], "Trade Date");
        assert_eq!(got[1].table.rows.len(), other.table.rows.len());
        // Read as one, they give the lots of all three purchases.
        let lots = open_lots(&trades(&got[0].table, &got[0].mapping).0);
        assert_eq!(lots.values().next().unwrap().len(), 3);
        // One table alone only loses what stood above its headings.
        assert_eq!(stitch(&[later])[0].table.rows.len(), 3);
    }

    #[test]
    fn several_rows_of_one_symbol_are_its_lots() {
        let text = "Symbol,Quantity,Date Acquired,Cost Per Share\nAAPL,10,01/02/2020,100\nAAPL,7,03/15/2021,200\n";
        let table = read(text.as_bytes());
        let got = extract(&table, &suggest(&table));
        assert_eq!(got.positions[1].bought.as_deref(), Some("2021-03-15"));
        assert_eq!(got.positions[1].cost, Some(1400.0));
        let view = view(serde_json::json!([
            {"id": "h1", "key": "AAPL", "name": "", "reviewed": null, "lots": [lot(10.0, "2020-01-02", "Schwab")]},
        ]));
        let found = reconcile(&view, "Schwab", &got, None);
        assert_eq!(found.len(), 1);
        // Rows with their days are the lots in full: the app's one lot gives way to the file's two.
        assert_eq!(found[0].change, ImportChange::Lots);
        assert_eq!((found[0].from, found[0].to), (Some(10.0), Some(17.0)));
    }
}
