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

/// Names that are written their own way, which ordinary case would spoil: a
/// word of a shouted name that is one of these, whatever its case, is written
/// so. Publicly known spellings of fund families and companies, a broad list
/// on purpose: it says nothing of what anybody holds.
#[rustfmt::skip]
const SPELLED: &[&str] = &[
    "iShares", "iPath", "ProShares", "PowerShares", "WisdomTree", "VanEck", "BlackRock", "PIMCO",
    "JPMorgan", "SPDR", "NVIDIA", "eBay", "PayPal", "AbbVie", "DoorDash", "FedEx", "HubSpot",
    "LinkedIn", "YouTube", "GitHub", "GitLab", "DuPont", "ExxonMobil", "ConocoPhillips", "MetLife",
    "BioNTech", "AstraZeneca", "GlaxoSmithKline", "MercadoLibre", "CrowdStrike", "DocuSign",
    "SoFi", "lululemon", "QuantumScape", "ServiceNow", "CoStar", "MicroStrategy", "PepsiCo",
    "UnitedHealth", "TransDigm", "NextEra", "CenterPoint", "FirstEnergy", "KraneShares",
    "GraniteShares", "AllianceBernstein", "DoubleLine", "SoundHound", "TotalEnergies",
    "ArcelorMittal", "NatWest", "DraftKings", "RingCentral", "ZoomInfo", "CarMax", "AutoZone",
    "HanesBrands", "PulteGroup", "LyondellBasell", "IntercontinentalExchange", "BlackBerry",
    "MongoDB", "SolarEdge", "SunPower", "TripAdvisor", "WeWork", "GameStop", "AppLovin",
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
    let bare = plain(word);
    // A name written its own way.
    if let Some(spelled) = SPELLED.iter().find(|s| s.eq_ignore_ascii_case(bare)) {
        return word.replacen(bare, spelled, 1);
    }
    // Letters that cannot be said as a word are letters: no vowel among
    // them (IBM, CVS, HSBC), up to five.
    let letters = bare.chars().all(|c| c.is_ascii_alphabetic());
    if letters && (2..=5).contains(&bare.len()) && !bare.chars().any(|c| "AEIOUYaeiouy".contains(c))
    {
        return word.to_string();
    }
    let lower = word.to_lowercase();
    if !first && SMALL.contains(&lower.as_str()) {
        return lower;
    }
    // Each part between hyphens and strokes starts with a capital; so does
    // what follows "Mc" (McExample) and an apostrophe after one letter
    // (O'Example, but not the s of Example's).
    let mut out = String::new();
    let mut start = true;
    let chars: Vec<char> = lower.chars().collect();
    for (at, c) in chars.iter().copied().enumerate() {
        if start && c.is_alphabetic() {
            out.extend(c.to_uppercase());
            start = false;
        } else {
            out.push(c);
            if matches!(c, '-' | '/' | '(') {
                start = true;
            }
        }
        let after_mc = at == 1 && chars[0] == 'm' && c == 'c' && chars.len() > 3;
        let after_o = at == 1 && matches!(c, '\'' | '’') && chars.len() > 3;
        if after_mc || after_o {
            start = true;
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
    fn names_written_their_own_way_are_written_so() {
        assert_eq!(
            short_name("ISHARES EXAMPLE BOND ETF"),
            "iShares Example Bond"
        );
        assert_eq!(
            short_name("PIMCO EXAMPLE INCOME FUND"),
            "PIMCO Example Income Fund"
        );
        assert_eq!(
            short_name("JPMORGAN EXAMPLE PREMIUM ETF"),
            "JPMorgan Example Premium"
        );
        // Letters with no vowel among them are letters.
        assert_eq!(
            short_name("XBCD EXAMPLE HOLDINGS PLC"),
            "XBCD Example Holdings"
        );
        assert_eq!(short_name("BCD CORP"), "BCD");
        assert_eq!(short_name("MCEXAMPLE'S CORP"), "McExample's");
        assert_eq!(
            short_name("O'EXAMPLE AUTOMOTIVE INC"),
            "O'Example Automotive"
        );
        // Small words of two letters are still words.
        assert_eq!(short_name("BANK OF MY EXAMPLE"), "Bank of My Example");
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
