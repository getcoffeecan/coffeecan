//! Calendar dates as Sheets serial numbers: whole days since 1899-12-30.
//! Everything the core needs from a calendar, without a time-zone database.

/// Days from 1970-01-01 to a civil date (proleptic Gregorian).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

/// Serial of 1970-01-01.
const UNIX_EPOCH: i64 = 25_569;

pub fn serial_from_ymd(year: i64, month: i64, day: i64) -> i64 {
    days_from_civil(year, month, day) + UNIX_EPOCH
}

pub fn ymd(serial: i64) -> (i64, i64, i64) {
    civil_from_days(serial - UNIX_EPOCH)
}

/// `YYYY-MM-DD` for a serial.
pub fn iso(serial: i64) -> String {
    let (year, month, day) = ymd(serial);
    format!("{year:04}-{month:02}-{day:02}")
}

/// The serial for a `YYYY-MM-DD` string, if it names a real date.
pub fn parse_iso(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let part = |range: std::ops::Range<usize>| text.get(range)?.parse::<i64>().ok();
    let (year, month, day) = (part(0..4)?, part(5..7)?, part(8..10)?);
    let serial = serial_from_ymd(year, month, day);
    (ymd(serial) == (year, month, day)).then_some(serial)
}

/// 0 for Monday through 6 for Sunday.
pub fn weekday(serial: i64) -> i64 {
    // Serial 2 is 1900-01-01, a Monday.
    (serial - 2).rem_euclid(7)
}

pub fn is_weekday(serial: i64) -> bool {
    weekday(serial) < 5
}

/// The same day of the month `months` earlier, clamped to that month's length.
pub fn months_before(serial: i64, months: i64) -> i64 {
    let (year, month, day) = ymd(serial);
    let index = year * 12 + (month - 1) - months;
    let (y, m) = (index.div_euclid(12), index.rem_euclid(12) + 1);
    let last = ymd(serial_from_ymd(
        if m == 12 { y + 1 } else { y },
        if m == 12 { 1 } else { m + 1 },
        1,
    ) - 1)
    .2;
    serial_from_ymd(y, m, day.min(last))
}

/// January 1 of the serial's year.
pub fn start_of_year(serial: i64) -> i64 {
    serial_from_ymd(ymd(serial).0, 1, 1)
}

/// Today's date in UTC, from the system clock. Used only when the sheet
/// cannot say what day it is.
pub fn today_utc() -> i64 {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    seconds.div_euclid(86_400) + UNIX_EPOCH
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_known_dates() {
        assert_eq!(iso(45047), "2023-05-01");
        assert_eq!(parse_iso("2023-05-01"), Some(45047));
        assert_eq!(iso(UNIX_EPOCH), "1970-01-01");
        assert_eq!(parse_iso("2024-02-29"), Some(serial_from_ymd(2024, 2, 29)));
        for serial in [1, 60, 36_526, 45_000, 46_355, 60_000] {
            assert_eq!(parse_iso(&iso(serial)), Some(serial));
        }
    }

    #[test]
    fn rejects_dates_that_do_not_exist() {
        for bad in [
            "2023-02-29",
            "2023-13-01",
            "2023-00-10",
            "2023-1-01",
            "20230101",
            "2023-01-32",
            "abcd-ef-gh",
        ] {
            assert_eq!(parse_iso(bad), None, "{bad}");
        }
    }

    #[test]
    fn weekdays() {
        let friday = parse_iso("2026-11-27").unwrap();
        assert_eq!(weekday(friday), 4);
        assert!(is_weekday(friday));
        assert!(!is_weekday(friday + 1) && !is_weekday(friday + 2));
        assert_eq!(weekday(friday + 3), 0);
    }

    #[test]
    fn month_arithmetic_clamps_to_the_shorter_month() {
        let d = |s: &str| parse_iso(s).unwrap();
        assert_eq!(months_before(d("2026-03-31"), 1), d("2026-02-28"));
        assert_eq!(months_before(d("2024-03-31"), 1), d("2024-02-29"));
        assert_eq!(months_before(d("2026-01-15"), 1), d("2025-12-15"));
        assert_eq!(months_before(d("2026-11-29"), 12), d("2025-11-29"));
        assert_eq!(start_of_year(d("2026-11-29")), d("2026-01-01"));
    }
}
