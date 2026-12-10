//! A sample portfolio the apps can show before anybody signs in: a made-up
//! household's holdings and ten years of history, carried in the app.
//! Nothing is read from or written to Google for it.
//!
//! It was taken from the demonstration spreadsheet on one day
//! (`coffeecan sample-export`). So that it never looks old, every date in it
//! is moved on by the days that have passed since.

use crate::dates;
use crate::history::History;
use crate::valuation::PortfolioView;

/// The id the sample goes by wherever a spreadsheet's id is asked for.
pub const SAMPLE_ID: &str = "sample";

const TAKEN: &str = include_str!("../sample/portfolio.json");

#[derive(serde::Deserialize)]
struct Sample {
    view: PortfolioView,
    history: History,
}

/// Every `YYYY-MM-DD` in `text` moved on by `days`.
fn shifted(text: &str, days: i64) -> String {
    let bytes = text.as_bytes();
    let digit = |i: usize| bytes.get(i).is_some_and(u8::is_ascii_digit);
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    let mut i = 0;
    while i + 10 <= bytes.len() {
        let shaped = bytes[i + 4] == b'-'
            && bytes[i + 7] == b'-'
            && [0, 1, 2, 3, 5, 6, 8, 9].iter().all(|k| digit(i + k))
            && !(i > 0 && digit(i - 1))
            && !digit(i + 10);
        match shaped.then(|| dates::parse_iso(&text[i..i + 10])).flatten() {
            Some(day) => {
                out.push_str(&text[copied..i]);
                out.push_str(&dates::iso(day + days));
                i += 10;
                copied = i;
            }
            None => i += 1,
        }
    }
    out.push_str(&text[copied..]);
    out
}

/// The day the sample is shown as of: today. Development only: COFFEECAN_SAMPLE_DAY=2026-12-11 holds it at a
/// day, so that pictures of the app taken for comparison do not change from one day to the next.
pub fn day() -> i64 {
    std::env::var("COFFEECAN_SAMPLE_DAY")
        .ok()
        .and_then(|text| dates::parse_iso(&text))
        .unwrap_or_else(dates::today_utc)
}

/// The sample as of `today`. `None` only if the file carried is broken,
/// which the tests would have caught.
pub fn sample(today: i64) -> Option<(PortfolioView, History)> {
    let taken: serde_json::Value = serde_json::from_str(TAKEN).ok()?;
    let since = today - dates::parse_iso(taken["taken"].as_str()?)?;
    let text = if since == 0 {
        TAKEN.to_string()
    } else {
        shifted(TAKEN, since)
    };
    let sample: Sample = serde_json::from_str(&text).ok()?;
    Some((sample.view, sample.history))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_move_on_and_nothing_else_does() {
        let text = r#"{"a":"2026-12-04","b":"2026-12-31 09:30","c":12026-12-045,"d":"2026-13-40"}"#;
        assert_eq!(
            shifted(text, 3),
            r#"{"a":"2026-12-07","b":"2027-01-03 09:30","c":12026-12-045,"d":"2026-13-40"}"#
        );
    }

    #[test]
    fn the_sample_reads_and_ends_today() {
        let today = dates::parse_iso("2027-03-15").unwrap();
        let (view, history) = sample(today).expect("the sample carried can be read");
        assert!(view.holdings.len() > 5);
        assert!(view.total.value > 0.0);
        assert_eq!(history.dates.last().map(String::as_str), Some("2027-03-15"));
        assert_eq!(history.dates.len(), history.net_worth.len());
        // Nothing in it is dated after today, such as a purchase.
        let latest = view
            .holdings
            .iter()
            .flat_map(|h| h.lots.iter().filter_map(|l| l.purchase_date.clone()))
            .max()
            .unwrap();
        assert!(latest.as_str() <= "2027-03-15", "{latest}");
    }
}
