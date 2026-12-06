//! A security's name as it is shown under its symbol: shorter, and not shouted.
//! For the screen only. The name kept in the spreadsheet is never changed, since
//! a later import finds a holding by it.

/// Endings that say what kind of paper it is, which the symbol above already
/// settles. The longer ones first. Kept short on purpose: "Fund" and "Trust"
/// by themselves stay.
#[rustfmt::skip]
const ENDINGS: &[&str] = &[
    "index fund etf shares", "index fund admiral shares", "index fund investor shares",
    "index fund institutional shares", "ucits etf", "etf shares", "admiral shares", "investor shares",
    "institutional shares", "index fund", "common stock", "ordinary shares", "unsponsored adr",
    "sponsored adr", "class a", "class b", "class c", "cl a", "cl b", "cl c", "etf", "shares",
    "adr", "com", "inc", "corp", "corporation", "ltd", "plc", "co",
];

/// Words that stay in capitals when a shouted name is put in ordinary case.
#[rustfmt::skip]
const CAPITALS: &[&str] = &[
    "ETF", "US", "USA", "UK", "EU", "ADR", "REIT", "TIPS", "SPDR", "MSCI", "FTSE", "UCITS", "S&P",
    "II", "III", "IV", "VI", "LLC", "LP", "PLC", "AG", "SA", "NV", "SE", "AB", "ESG", "USD", "EUR",
    "GBP",
];

const SMALL: &[&str] = &[
    "of", "and", "the", "for", "in", "on", "to", "a", "de", "du", "la",
];

/// The name for a row headed by the symbol. Whatever would leave nothing gives
/// the name back as it was.
pub fn short_name(name: &str) -> String {
    let name = name.trim();
    let mut words: Vec<&str> = name.split_whitespace().collect();
    loop {
        let before = words.len();
        for ending in ENDINGS {
            let parts: Vec<&str> = ending.split(' ').collect();
            if words.len() > parts.len()
                && words[words.len() - parts.len()..]
                    .iter()
                    .zip(&parts)
                    .all(|(word, part)| plain(word).eq_ignore_ascii_case(part))
            {
                words.truncate(words.len() - parts.len());
                break;
            }
        }
        if words.len() == before {
            break;
        }
    }
    if words.is_empty() {
        return name.to_string();
    }
    let shouted = name.chars().any(char::is_alphabetic) && !name.chars().any(char::is_lowercase);
    let mut out: Vec<String> = Vec::new();
    for (at, word) in words.iter().enumerate() {
        out.push(if shouted {
            ordinary(word, at == 0)
        } else {
            word.to_string()
        });
    }
    let joined = out.join(" ");
    let cut = joined.trim_end_matches([',', '.', '-', '&', ' ']);
    if cut.is_empty() {
        name.to_string()
    } else {
        cut.to_string()
    }
}

/// A word without the marks around it, for comparing with an ending.
fn plain(word: &str) -> &str {
    word.trim_matches([',', '.', '(', ')'])
}

/// A word of a shouted name in ordinary case.
fn ordinary(word: &str, first: bool) -> String {
    if word.contains('&')
        || CAPITALS
            .iter()
            .any(|kept| plain(word).eq_ignore_ascii_case(kept))
    {
        return word.to_string();
    }
    if word.chars().any(|c| c.is_ascii_digit()) {
        return word.to_string();
    }
    let lower = word.to_lowercase();
    if !first && SMALL.contains(&lower.as_str()) {
        return lower;
    }
    // Each part between hyphens and strokes starts with a capital.
    let mut out = String::new();
    let mut start = true;
    for c in lower.chars() {
        if start && c.is_alphabetic() {
            out.extend(c.to_uppercase());
            start = false;
        } else {
            out.push(c);
            if matches!(c, '-' | '/' | '(') {
                start = true;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::short_name;

    #[test]
    fn a_shouted_fund_name_loses_its_endings_and_its_capitals() {
        assert_eq!(
            short_name("NORTHFIELD SHORT-TERM TREASURY INDEX FUND ETF SHARES"),
            "Northfield Short-Term Treasury"
        );
        assert_eq!(
            short_name("NORTHFIELD TOTAL STOCK MARKET ETF"),
            "Northfield Total Stock Market"
        );
        assert_eq!(
            short_name("EXAMPLE HOLDINGS INC CLASS A"),
            "Example Holdings"
        );
        assert_eq!(short_name("BANK OF EXAMPLE CORP COM"), "Bank of Example");
    }

    #[test]
    fn words_that_are_letters_stay_in_capitals() {
        assert_eq!(short_name("HARBOR US REIT ETF"), "Harbor US REIT");
        assert_eq!(short_name("HARBOR S&P 500 INDEX FUND"), "Harbor S&P 500");
        assert_eq!(
            short_name("EXAMPLE 0-3 MONTH TREASURY BOND ETF"),
            "Example 0-3 Month Treasury Bond"
        );
    }

    #[test]
    fn a_name_in_ordinary_case_keeps_its_case() {
        assert_eq!(short_name("Example Inc"), "Example");
        assert_eq!(short_name("iExample Core Fund"), "iExample Core Fund");
        assert_eq!(short_name("US Total Market Fund"), "US Total Market Fund");
    }

    #[test]
    fn nothing_is_cut_down_to_nothing() {
        assert_eq!(short_name("ETF"), "ETF");
        assert_eq!(short_name("Index Fund"), "Index Fund");
        assert_eq!(short_name(""), "");
    }
}
