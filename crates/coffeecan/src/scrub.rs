//! A copy of a file with nothing of anybody's in it, for a user to send when
//! the import does not read their file: the layout is what is wanted, never
//! what the account holds.
//!
//! Kept as written: the headings, the order of the columns, the separator,
//! the quoting and the empty cells; the dates (the reader goes by their
//! order and by which way round they are written); the words for what a row
//! did and for what kind of thing it is; currency codes and exchanges.
//!
//! Replaced: every other word (names, symbols, codes, account names and
//! numbers) with letters of the same shape, the same word always by the
//! same letters, so that a symbol in one column or file is still the symbol
//! in another; and every figure, by one digit written over and over
//! (7,777.77), so that the way figures are written stays and nobody takes
//! one for an amount. Nothing stays nothing.
//!
//! The copy is text and is written nowhere by this module. Whoever asks for
//! it shows it to the user before anything is done with it.

use crate::import::{self, ImportField, ImportKind, ImportTable};
use std::collections::HashSet;

/// Words that say nothing of anybody: what a row did, what kind of thing it
/// is, how a statement is laid out. Matched whole, without marks on the
/// letters, in small letters.
#[rustfmt::skip]
const KEPT: &[&str] = &[
    // What a row did.
    "buy", "bought", "sell", "sold", "sale", "sales", "purchase", "purchased", "redeem", "redeemed",
    "redemption", "withdrawal", "withdraw", "deposit", "deposited", "reinvest", "reinvested",
    "reinvestment", "acquire", "acquired", "contribution", "position", "positions", "open",
    "opened", "close", "closed", "journal", "journaled", "transfer", "transferred", "transfers",
    "name", "change", "deliver", "delivered", "receive", "received", "receipt", "exchange",
    "exchanged", "conversion", "convert", "converted", "split", "send", "sent", "dividend",
    "dividends", "distribution", "distributions", "interest", "coupon", "cap", "capital", "gain",
    "gains", "loss", "tax", "taxes", "withholding", "withheld", "div", "divs", "dist", "qual",
    "qualified", "non", "ordinary", "long", "short", "term", "staking", "reward", "rewards",
    "airdrop", "fee", "fees", "commission", "commissions", "adjustment", "adjusted", "reversal",
    "reverse", "of", "cancel", "cancelled", "canceled", "rejected", "pending", "expired", "failed",
    "filled", "executed", "completed", "settled", "order", "trade", "trades", "market", "limit",
    "savings", "plan", "payment", "paid", "credit", "debit", "check", "cheque", "wire", "ach",
    "sweep", "in", "out", "to", "from", "the", "and", "for", "as", "at", "on", "by", "per", "total",
    "totals", "subtotal", "header", "data", "cash", "balance", "margin", "merger", "spinoff",
    "expiration", "assignment", "exercise", "maturity", "matured", "matures", "due", "return",
    "refund", "rebate", "bonus", "gift", "income", "expense", "payout", "earn", "earned", "lending",
    "loan", "mortgage", "debt", "card", "line", "funding", "funded",
    // Other languages, as the reader knows them.
    "koop", "verkoop", "aankoop", "kauf", "verkauf", "achat", "vente", "compra", "venta", "venda",
    "vende", "vendita", "acquisto", "kop", "kopt", "salj", "salt", "sparplan", "utdelning",
    "provento", "zinsen", "interes", "interet", "interets", "kallskatt", "belasting", "steuer",
    "rente", "ranta", "cedola", "dividende", "dividendo", "dividenden", "storno", "storniert",
    "einzahlung", "auszahlung", "einlieferung", "auslieferung", "storting", "opname", "insattning",
    "uttag", "virement", "versement", "retrait", "deposito", "prelievo", "bonifico", "ingreso",
    "retirada", "gebuhr", "gebuhren", "kosten", "frais", "commissione", "comision", "ausschuttung",
    "thesaurierung", "wertpapierkauf", "wertpapierverkauf", "uberweisung",
    // What kind of thing a row is of.
    "stock", "stocks", "equity", "equities", "share", "shares", "etf", "etfs", "etp", "fund",
    "funds", "mutual", "index", "bond", "bonds", "note", "notes", "bill", "bills", "treasury",
    "treasuries", "municipal", "fixed", "money", "mmf", "cd", "cds", "certificate", "crypto",
    "cryptocurrency", "digital", "asset", "assets", "option", "options", "future", "futures",
    "forex", "warrant", "warrants", "adr", "reit", "common", "preferred", "security", "securities",
    "instrument", "instruments", "currency", "currencies", "commodity", "aktie", "aktien", "fonds",
    "anleihe", "action", "actions", "obligation", "azione", "azioni", "aandeel", "aandelen",
    "accion", "acciones", "aktier", "fond", "fonder",
    // An account's kind, never its name.
    "account", "accounts", "brokerage", "individual", "joint", "retirement", "taxable", "checking",
    "current", "portfolio", "konto", "depot", "portefeuille",
    // How a statement is laid out.
    "statement", "period", "activity", "transactions", "transaction", "holdings", "holding",
    "summary", "details", "detail", "lot", "lots", "report", "date", "time", "downloaded",
    "generated", "exported", "export", "through", "ending", "beginning", "page", "information",
    "field", "value", "values", "price", "prices", "quantity", "amount", "cost", "basis",
    "description", "symbol", "ticker", "type", "status", "number", "net", "gross", "unit", "units",
    "yes", "no", "true", "false", "none", "null", "unknown", "other", "n", "a", "na",
    // Times of day and their zones (which say which way round dates go).
    "am", "pm", "et", "est", "edt", "ct", "cst", "cdt", "mt", "mst", "mdt", "pt", "pst", "pdt",
    "utc", "gmt", "cet", "cest", "bst", "z",
    // Months and days.
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "sept", "oct", "nov", "dec",
    "january", "february", "march", "april", "june", "july", "august", "september", "october",
    "november", "december", "januari", "februari", "maart", "mei", "juni", "juli", "augustus",
    "oktober", "janvier", "fevrier", "mars", "avril", "mai", "juin", "juillet", "aout", "septembre",
    "octobre", "novembre", "decembre", "januar", "februar", "marz", "dezember", "gennaio",
    "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre",
    "dicembre", "enero", "febrero", "abril", "mayo", "junio", "julio", "septiembre", "octubre",
    "noviembre", "diciembre", "okt", "dez", "mrt", "mon", "tue", "wed", "thu", "fri", "sat", "sun",
    // Exchanges, as the reader turns them into Google's.
    "lse", "lseetf", "lon", "xlon", "tse", "tsx", "xtse", "venture", "tsxv", "ibis", "xetra",
    "xetr", "etr", "fwb", "fra", "xfra", "sbf", "epa", "xpar", "aeb", "ams", "xams", "ebs", "swx",
    "virtx", "xswx", "bm", "bme", "xmad", "bvme", "bit", "xmil", "ebr", "xbru", "sfb", "sto",
    "xsto", "cph", "xcse", "ose", "osl", "xosl", "hex", "hel", "xhel", "sehk", "hkg", "xhkg", "asx",
    "xasx", "tsej", "tyo", "xtks", "sgx", "ses", "xses", "nse", "xnse", "bse", "xbom", "nasdaq",
    "nyse", "arca", "amex", "bats", "otc", "pink", "xnas", "xnys",
];

/// Months, for telling a day or a year beside one from an amount.
#[rustfmt::skip]
const MONTHS: &[&str] = &[
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "sept", "oct", "nov", "dec",
    "january", "february", "march", "april", "june", "july", "august", "september", "october",
    "november", "december", "januari", "februari", "maart", "mei", "juni", "juli", "augustus",
    "oktober", "janvier", "fevrier", "mars", "avril", "mai", "juin", "juillet", "aout", "septembre",
    "octobre", "novembre", "decembre", "januar", "februar", "marz", "dezember", "gennaio",
    "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre",
    "dicembre", "enero", "febrero", "abril", "mayo", "junio", "julio", "septiembre", "octubre",
    "noviembre", "diciembre", "okt", "dez", "mrt",
];

/// Money, by the three letters it goes by.
#[rustfmt::skip]
const CURRENCIES: &[&str] = &[
    "USD", "EUR", "GBP", "GBX", "CHF", "CAD", "AUD", "NZD", "JPY", "SEK", "NOK", "DKK", "PLN",
    "CZK", "HUF", "RON", "BGN", "ISK", "TRY", "ILS", "AED", "SAR", "QAR", "KWD", "BHD", "OMR",
    "JOD", "EGP", "ZAR", "INR", "CNY", "CNH", "HKD", "SGD", "KRW", "TWD", "THB", "MYR", "IDR",
    "PHP", "VND", "MXN", "BRL", "ARS", "CLP", "COP", "PEN",
];

/// One cell as the file wrote it: what stood before its opening quote, what
/// it holds, and what stood after its closing one.
struct Raw {
    before: String,
    quoted: bool,
    body: String,
    after: String,
}

/// The file's lines as cells, with how each line ended, losing nothing:
/// written out again unchanged they are the file.
fn raw_rows(text: &str, separator: char) -> Vec<(Vec<Raw>, String)> {
    let blank = || Raw {
        before: String::new(),
        quoted: false,
        body: String::new(),
        after: String::new(),
    };
    let mut rows = Vec::new();
    let mut row: Vec<Raw> = Vec::new();
    let mut cell = blank();
    // 0: before any quote; 1: inside quotes; 2: after the closing quote.
    let mut state = 0;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if state == 1 {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    cell.body.push('"');
                }
                '"' => state = 2,
                _ => cell.body.push(c),
            }
        } else if c == '"' && state == 0 && cell.body.trim().is_empty() {
            cell.before = std::mem::take(&mut cell.body);
            cell.quoted = true;
            state = 1;
        } else if c == separator {
            row.push(std::mem::replace(&mut cell, blank()));
            state = 0;
        } else if c == '\n' || c == '\r' {
            let mut end = c.to_string();
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
                end.push('\n');
            }
            row.push(std::mem::replace(&mut cell, blank()));
            rows.push((std::mem::take(&mut row), end));
            state = 0;
        } else if state == 2 {
            cell.after.push(c);
        } else {
            cell.body.push(c);
        }
    }
    if !row.is_empty() || !cell.body.is_empty() || cell.quoted {
        row.push(cell);
        rows.push((row, String::new()));
    }
    rows
}

fn mix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// Numbers that follow from the seed and a text, so that the same word is
/// always replaced by the same letters, and that say nothing of the text to
/// somebody without the seed.
struct Dice(u64);

impl Dice {
    fn of(seed: u64, salt: u64, text: &str) -> Dice {
        let mut state = mix(seed ^ mix(salt));
        for byte in text.bytes() {
            state = mix(state ^ u64::from(byte));
        }
        Dice(state)
    }
    fn below(&mut self, limit: u64) -> u64 {
        self.0 = mix(self.0);
        (self.0 >> 16) % limit
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Role {
    /// Above any headings, or in a file that has none.
    Loose,
    Heading,
    /// A row under the headings at this place in the file.
    Under(usize),
}

struct Scrubber {
    seed: u64,
    /// Words the file's own headings use.
    headings: HashSet<String>,
}

#[derive(PartialEq)]
enum Part {
    Word(String),
    Mark(char),
}

fn all_digits(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_ascii_digit())
}

impl Scrubber {
    fn known(&self, word: &str) -> bool {
        let folded = import::folded(word);
        KEPT.contains(&folded.as_str())
            || self.headings.contains(&folded)
            || CURRENCIES.contains(&word)
    }

    /// Letters and figures in place of a word's, each of the same kind.
    fn other(&self, word: &str) -> String {
        for salt in 0..8 {
            let mut dice = Dice::of(self.seed, salt, word);
            let made: String = word
                .chars()
                .map(|c| {
                    if c.is_ascii_digit() {
                        (b'0' + dice.below(10) as u8) as char
                    } else if c.is_uppercase() {
                        (b'A' + dice.below(26) as u8) as char
                    } else {
                        (b'a' + dice.below(26) as u8) as char
                    }
                })
                .collect();
            if made != word && !self.known(&made) {
                return made;
            }
        }
        "x".repeat(word.chars().count())
    }

    /// A cell's text with what is somebody's replaced. `words_stand` is for
    /// a column of what each row did: its words are what the reader goes by.
    fn text(&self, text: &str, words_stand: bool) -> String {
        let mut parts: Vec<Part> = Vec::new();
        for c in text.chars() {
            if c.is_alphanumeric() {
                if let Some(Part::Word(word)) = parts.last_mut() {
                    word.push(c);
                } else {
                    parts.push(Part::Word(c.to_string()));
                }
            } else {
                parts.push(Part::Mark(c));
            }
        }
        let word = |at: usize| match parts.get(at) {
            Some(Part::Word(word)) => Some(word.as_str()),
            _ => None,
        };
        let mark = |at: usize| match parts.get(at) {
            Some(Part::Mark(c)) => Some(*c),
            _ => None,
        };
        // The parts of a day written in figures (2026-12-05, 05/12/2026,
        // 5.12.26) stand; so does the time that follows.
        let mut stands = vec![false; parts.len()];
        for at in 0..parts.len() {
            let (Some(first), Some(sep), Some(second), Some(again), Some(third)) = (
                word(at),
                mark(at + 1),
                word(at + 2),
                mark(at + 3),
                word(at + 4),
            ) else {
                continue;
            };
            // "05T10" where a time follows the day with a T between.
            let third_day = third.split('T').next().unwrap_or("");
            if sep != again
                || !"/-.".contains(sep)
                || !all_digits(first)
                || !all_digits(second)
                || !all_digits(third_day)
                || (at > 0 && (stands[at - 1] || mark(at - 1).is_some_and(|c| "/-.".contains(c))))
            {
                continue;
            }
            let figure = |t: &str| t.parse::<u32>().unwrap_or(0);
            let (a, b, c) = (figure(first), figure(second), figure(third_day));
            let year = |y: u32| (1900..=2100).contains(&y);
            let day_and_month = |x: u32, y: u32| {
                (1..=31).contains(&x) && (1..=31).contains(&y) && (x <= 12 || y <= 12)
            };
            let is_date = if first.len() == 4 {
                year(a)
                    && second.len() <= 2
                    && third_day.len() <= 2
                    && day_and_month(c, b)
                    && b <= 12
            } else {
                first.len() <= 2
                    && second.len() <= 2
                    && day_and_month(a, b)
                    && (third_day.len() == 2 || (third_day.len() == 4 && year(c)))
            };
            if is_date {
                for part in &mut stands[at..at + 5] {
                    *part = true;
                }
            }
        }
        let months: Vec<bool> = parts
            .iter()
            .map(|part| match part {
                Part::Word(word) => MONTHS.contains(&import::folded(word).as_str()),
                Part::Mark(_) => false,
            })
            .collect();
        #[allow(clippy::needless_range_loop)]
        for at in 0..parts.len() {
            let Some(here) = word(at) else { continue };
            if !here.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                continue;
            }
            // A time: figures with a colon between.
            let timed = (mark(at + 1) == Some(':')
                && word(at + 2).is_some_and(|w| w.starts_with(|c: char| c.is_ascii_digit())))
                || (at >= 2
                    && mark(at - 1) == Some(':')
                    && word(at - 2).is_some_and(|w| w.ends_with(|c: char| c.is_ascii_digit())));
            if timed && here.chars().count() <= 3 {
                stands[at] = true;
            }
            // A day or a year beside a month's name ("Dec 4, 2026").
            let near = (at.saturating_sub(6)..(at + 5).min(parts.len())).any(|i| months[i]);
            let day_or_year = all_digits(here)
                && (here.len() <= 2
                    || (here.len() == 4 && (1900..=2100).contains(&here.parse().unwrap_or(0))));
            if near && day_or_year {
                stands[at] = true;
            }
            // A day written as eight figures (20261205).
            if all_digits(here) && here.len() == 8 {
                let (y, m, d): (u32, u32, u32) = (
                    here[..4].parse().unwrap_or(0),
                    here[4..6].parse().unwrap_or(0),
                    here[6..].parse().unwrap_or(0),
                );
                if (1900..=2100).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d) {
                    stands[at] = true;
                }
            }
        }
        // A figure becomes one digit written over and over (7,777.77), so
        // that nobody takes it for an amount. Which digit follows from the
        // cell's digits alone: the same figure is replaced the same way
        // wherever it stands and whatever its sign (a payment and its
        // reversal still cancel). Nothing stays nothing.
        let digits: String = text.chars().filter(char::is_ascii_digit).collect();
        let nothing = digits.chars().all(|c| c == '0');
        let one = (b'1' + Dice::of(self.seed, 99, &digits).below(9) as u8) as char;
        let mut out = String::new();
        for (at, part) in parts.iter().enumerate() {
            match part {
                Part::Mark(c) => out.push(*c),
                Part::Word(word) if stands[at] => out.push_str(word),
                Part::Word(word) if all_digits(word) => {
                    for c in word.chars() {
                        out.push(if nothing { c } else { one });
                    }
                }
                Part::Word(word) if word.chars().any(|c| c.is_ascii_digit()) => {
                    out.push_str(&self.other(word));
                }
                Part::Word(word) if words_stand || self.known(word) => out.push_str(word),
                Part::Word(word) => out.push_str(&self.other(word)),
            }
        }
        out
    }

    /// A heading as it was, but for a long run of figures (an account's
    /// number in a title taken for a heading).
    fn heading(&self, text: &str) -> String {
        let mut out = String::new();
        let mut run = String::new();
        let mut dice = Dice::of(self.seed, 98, text);
        let mut flush = |run: &mut String, out: &mut String| {
            if run.len() >= 5 {
                for _ in run.chars() {
                    out.push((b'0' + dice.below(10) as u8) as char);
                }
            } else {
                out.push_str(run);
            }
            run.clear();
        };
        for c in text.chars() {
            if c.is_ascii_digit() {
                run.push(c);
            } else {
                flush(&mut run, &mut out);
                out.push(c);
            }
        }
        flush(&mut run, &mut out);
        out
    }
}

/// The file's text with everything of the account's replaced: see the
/// module's notes for what stands and what does not. `seed` should be
/// different every time, and the same for files that go together, so that
/// a symbol in the positions is the same symbol in the transactions.
/// `words_in` names columns, by their headings, whose words are to stand as
/// well as the ones the reader finds for itself (what each row did, what
/// kind of thing it is).
pub fn scrub(bytes: &[u8], seed: u64, words_in: &[String]) -> String {
    let text = import::decode(bytes);
    let separator = import::separator(&text);
    let raw = raw_rows(&text, separator);
    // The rows as the reader sees them.
    let rows: Vec<Vec<String>> = raw
        .iter()
        .map(|(cells, _)| {
            let mut row: Vec<String> = cells
                .iter()
                .map(|c| format!("{}{}", c.body, c.after).trim().to_string())
                .collect();
            while row.last().is_some_and(String::is_empty) {
                row.pop();
            }
            row
        })
        .collect();
    let filled = |row: &Vec<String>| row.iter().filter(|c| !c.is_empty()).count();

    // Which rows are headings. A statement in sections says so on each row.
    let kinds = ["header", "data", "total", "subtotal"];
    let marked = rows
        .iter()
        .filter(|r| r.len() >= 2 && kinds.contains(&r[1].to_lowercase().as_str()))
        .count();
    let headers = rows
        .iter()
        .filter(|r| r.len() >= 2 && r[1].eq_ignore_ascii_case("header"))
        .count();
    let in_sections =
        headers >= 2 && marked * 10 >= rows.iter().filter(|r| !r.is_empty()).count() * 6;
    let mut roles = vec![Role::Loose; rows.len()];
    if in_sections {
        let mut under: Option<usize> = None;
        for (at, row) in rows.iter().enumerate() {
            if row.len() >= 2 && row[1].eq_ignore_ascii_case("header") {
                roles[at] = Role::Heading;
                under = Some(at);
            } else if let Some(top) = under.filter(|top| rows[*top].first() == row.first()) {
                roles[at] = Role::Under(top);
            }
        }
    } else if let Some(top) = import::header_of(&rows) {
        let top = top as usize;
        roles[top] = Role::Heading;
        // Further tables under the first, each after an empty line and
        // with headings of its own.
        let mut start = top + 1;
        while start < rows.len() {
            if filled(&rows[start]) == 0 {
                let next = start + 1;
                let end = (next..rows.len())
                    .find(|at| filled(&rows[*at]) == 0)
                    .unwrap_or(rows.len());
                if end > next + 1
                    && filled(&rows[next]) >= 3
                    && import::header_of(&rows[next..end]) == Some(0)
                {
                    roles[next] = Role::Heading;
                }
            }
            start += 1;
        }
        let mut under = top;
        for (at, role) in roles.iter_mut().enumerate().skip(top + 1) {
            if *role == Role::Heading {
                under = at;
            } else {
                *role = Role::Under(under);
            }
        }
    }

    let offset = if in_sections { 2 } else { 0 };
    let scrubber = Scrubber {
        seed,
        headings: rows
            .iter()
            .zip(&roles)
            .filter(|(_, role)| **role == Role::Heading)
            .flat_map(|(row, _)| row.iter())
            .flat_map(|cell| {
                import::folded(cell)
                    .split(|c: char| !c.is_alphabetic())
                    .filter(|w| !w.is_empty())
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            })
            .collect(),
    };

    // The columns of words the reader goes by, under each row of headings.
    let mut standing: HashSet<(usize, usize)> = HashSet::new();
    for (top, _) in roles
        .iter()
        .enumerate()
        .filter(|(_, r)| **r == Role::Heading)
    {
        let part = |row: &Vec<String>| row.iter().skip(offset).cloned().collect::<Vec<_>>();
        let mut table_rows = vec![part(&rows[top])];
        table_rows.extend(
            rows.iter()
                .zip(&roles)
                .filter(|(row, role)| **role == Role::Under(top) && filled(row) > 0)
                .map(|(row, _)| part(row)),
        );
        let table = ImportTable {
            columns: table_rows.iter().map(Vec::len).max().unwrap_or(0) as u32,
            rows: table_rows,
            header: Some(0),
            statement_date: None,
            day_first: None,
            subject: None,
        };
        for said in [None, Some(ImportKind::Activity)] {
            for used in import::suggest_as(&table, said).columns {
                if matches!(used.field, ImportField::Action | ImportField::AssetType) {
                    standing.insert((top, used.column as usize + offset));
                }
            }
        }
        for (column, heading) in rows[top].iter().enumerate() {
            if words_in.iter().any(|w| {
                w.trim().eq_ignore_ascii_case(heading.trim()) && !heading.trim().is_empty()
            }) {
                standing.insert((top, column));
            }
        }
    }

    let mut out = String::new();
    for (at, (cells, end)) in raw.iter().enumerate() {
        for (column, cell) in cells.iter().enumerate() {
            if column > 0 {
                out.push(separator);
            }
            let scrubbed = |text: &str| -> String {
                if in_sections && column < 2 {
                    return text.to_string();
                }
                match roles[at] {
                    Role::Heading => scrubber.heading(text),
                    Role::Loose => scrubber.text(text, false),
                    Role::Under(top) => {
                        // Words stand only in a cell that is a few words:
                        // a sentence there may name what was traded.
                        let few = import::action_word(text).split(' ').count() <= 4;
                        scrubber.text(text, few && standing.contains(&(top, column)))
                    }
                }
            };
            if cell.quoted {
                out.push_str(&cell.before);
                out.push('"');
                out.push_str(&scrubbed(&cell.body).replace('"', "\"\""));
                out.push('"');
                out.push_str(&scrubbed(&cell.after));
            } else {
                out.push_str(&scrubbed(&cell.body));
            }
        }
        out.push_str(end);
    }
    out
}

/// What the file was like before it was read as text, which the copy
/// cannot show: how its letters were stored, what separates its cells and
/// how many lines it has.
pub fn about(bytes: &[u8]) -> String {
    let stored = match bytes {
        [0xEF, 0xBB, 0xBF, ..] => "UTF-8 with a mark",
        [0xFF, 0xFE, ..] | [0xFE, 0xFF, ..] => "UTF-16",
        _ if bytes.len() >= 4 && bytes[1] == 0 && bytes[3] == 0 => "UTF-16 without a mark",
        _ if std::str::from_utf8(bytes).is_ok() => "UTF-8",
        _ => "one byte to a letter (Latin-1)",
    };
    let text = import::decode(bytes);
    let separator = match import::separator(&text) {
        ',' => "commas".to_string(),
        ';' => "semicolons".to_string(),
        '\t' => "tabs".to_string(),
        other => format!("\"{other}\""),
    };
    format!(
        "{stored}, cells separated by {separator}, {} lines",
        text.lines().count()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scrubbed(text: &str) -> String {
        scrub(text.as_bytes(), 7, &[])
    }

    #[test]
    fn headings_dates_and_the_words_for_what_a_row_did_stand() {
        let file = "Date,Action,Symbol,Description,Quantity,Price,Amount\n\
                    03/14/2025,Buy,ZZTOP,ZZ TOP HOLDINGS INC,10,123.45,\"-1,234.50\"\n\
                    04/02/2025,Qual Div Reinvest,ZZTOP,ZZ TOP HOLDINGS INC,0.125,120.00,-15.00\n";
        let out = scrubbed(file);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(
            lines[0],
            "Date,Action,Symbol,Description,Quantity,Price,Amount"
        );
        assert!(lines[1].starts_with("03/14/2025,Buy,"));
        assert!(lines[2].starts_with("04/02/2025,Qual Div Reinvest,"));
        assert!(!out.contains("ZZTOP") && !out.contains("TOP HOLDINGS"));
        assert!(!out.contains("123.45") && !out.contains("1,234.50"));
    }

    #[test]
    fn a_figure_keeps_the_way_it_is_written() {
        let file = "Symbol,Quantity,Value\nABCD,\"1.234,56\",($9,876.50)\nEFGH,0,0.00\n";
        let out = scrubbed(file);
        let row: Vec<&str> = out.lines().nth(1).unwrap().split(",\"").collect();
        // Quoted, a point for thousands, a comma and two decimals.
        let figure = row[1].split('"').next().unwrap();
        let shape: String = figure
            .chars()
            .map(|c| if c.is_ascii_digit() { '9' } else { c })
            .collect();
        assert_eq!(shape, "9.999,99");
        let last = out.lines().nth(1).unwrap().rsplit("($").next().unwrap();
        let d = last.chars().next().unwrap();
        assert_eq!(last, format!("{d},{d}{d}{d}.{d}{d})"));
        // Nothing stays nothing.
        assert!(out.lines().nth(2).unwrap().ends_with(",0,0.00"));
    }

    #[test]
    fn the_same_word_is_the_same_everywhere_and_in_another_file() {
        let positions = "Symbol,Name,Quantity\nZZTOP,Zz Top Holdings,10\nQQRST,Qq Rst Corp,5\n";
        let trades = "Date,Action,Symbol,Quantity\n2025-03-14,Buy,ZZTOP,10\n";
        let a = scrub(positions.as_bytes(), 11, &[]);
        let b = scrub(trades.as_bytes(), 11, &[]);
        let symbol = a.lines().nth(1).unwrap().split(',').next().unwrap();
        assert_ne!(symbol, "ZZTOP");
        assert_eq!(symbol.len(), 5);
        assert!(symbol.chars().all(|c| c.is_ascii_uppercase()));
        assert_eq!(b.lines().nth(1).unwrap().split(',').nth(2).unwrap(), symbol);
        // Another seed, other letters.
        assert!(!scrub(positions.as_bytes(), 12, &[]).contains(symbol));
    }

    #[test]
    fn a_word_the_reader_does_not_know_stands_in_the_column_of_what_rows_did() {
        let file = "Date,Type,Symbol,Quantity,Price\n\
                    2025-03-14,Buy,ZZTOP,10,12.50\n\
                    2025-03-15,Frobnicated,ZZTOP,2,12.50\n\
                    2025-03-16,Sell,ZZTOP,1,13.00\n";
        let out = scrubbed(file);
        assert!(out.contains("2025-03-15,Frobnicated,"));
        // The same word in a name does not.
        let named = "Symbol,Name,Quantity\nZZTOP,Frobnicated Holdings,10\n";
        assert!(!scrubbed(named).contains("Frobnicated"));
    }

    #[test]
    fn titles_notes_and_account_numbers_are_replaced() {
        let file = "\"Positions for account Fernsby Family Trust ...8841 as of 03:15 PM ET, 12/04/2026\"\n\
                    \n\
                    Symbol,Description,Quantity,Price,Market Value\n\
                    ZZTOP,ZZ TOP HOLDINGS,10,12.50,125.00\n\
                    Account Total,,,,125.00\n";
        let out = scrubbed(file);
        assert!(!out.contains("Fernsby") && !out.contains("8841"));
        let title = out.lines().next().unwrap();
        assert!(title.starts_with("\"Positions for account "));
        assert!(title.ends_with("as of 03:15 PM ET, 12/04/2026\""));
        assert!(out.contains("Account Total,,,,"));
    }

    #[test]
    fn a_statement_in_sections_keeps_its_sections() {
        let file = "Statement,Header,Field Name,Field Value\n\
                    Statement,Data,Period,\"January 1, 2025 - December 31, 2025\"\n\
                    Account Information,Header,Field Name,Field Value\n\
                    Account Information,Data,Name,Jane Fernsby\n\
                    Account Information,Data,Account,U7654321\n\
                    Trades,Header,DataDiscriminator,Asset Category,Currency,Symbol,Date/Time,Quantity,T. Price\n\
                    Trades,Data,Order,Stocks,USD,ZZTOP,\"2025-03-14, 10:30:00\",10,12.50\n\
                    Trades,Total,,Stocks,USD,ZZTOP,,10,\n";
        let out = scrubbed(file);
        assert!(!out.contains("Fernsby") && !out.contains("U7654321") && !out.contains("ZZTOP"));
        assert!(out.contains("Account Information,Data,Name,"));
        assert!(out.contains("\"January 1, 2025 - December 31, 2025\""));
        assert!(out.contains("Trades,Data,Order,Stocks,USD,"));
        assert!(out.contains("\"2025-03-14, 10:30:00\""));
    }

    #[test]
    fn a_trade_written_as_a_sentence_keeps_its_verb() {
        let file = "Datum;Omschrijving;Mutatie;Saldo\n\
                    14-03-2025;Koop 10 @ 12,50 EUR;-125,00;875,00\n\
                    15-03-2025;Verkoop 5 ZZTOP NV@13,10 EUR (NL0000009999);65,50;940,50\n";
        let out = scrubbed(file);
        assert!(out.contains("14-03-2025;Koop "));
        assert!(out.contains("15-03-2025;Verkoop "));
        assert!(out.contains(" EUR"));
        assert!(!out.contains("ZZTOP") && !out.contains("NL0000009999") && !out.contains("12,50"));
    }

    #[test]
    fn line_ends_quotes_and_empty_cells_stay() {
        let file = "Symbol,Name,Quantity\r\n\"ZZTOP\",\"Top, \"\"The\"\" One\",\r\n,,\r\n";
        let out = scrubbed(file);
        assert_eq!(out.matches("\r\n").count(), 3);
        let row = out.lines().nth(1).unwrap();
        assert!(row.starts_with('"') && row.ends_with("\","));
        assert_eq!(row.matches("\"\"").count(), 2);
        assert_eq!(out.lines().nth(2).unwrap(), ",,");
    }
}
