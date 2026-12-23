//! Dates as the release list and the installers write them.

use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) const A_DAY: u64 = 24 * 60 * 60;

pub(crate) fn now_ms() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

pub(crate) fn now_secs() -> u64 {
    now_ms() / 1000
}

/// Year, month, day, hour, minute, second of `secs` after the Unix epoch, in UTC.
fn parts(secs: u64) -> [u64; 6] {
    // Days are counted from 1 March of the year 0, so that a leap day ends its year.
    let days = secs / A_DAY + 719_468;
    let era = days / 146_097;
    let day = days % 146_097;
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let of_year = day - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let rest = secs % A_DAY;
    [
        year + era * 400 + u64::from(month >= 10),
        if month < 10 { month + 3 } else { month - 9 },
        of_year - (153 * month + 2) / 5 + 1,
        rest / 3600,
        rest / 60 % 60,
        rest % 60,
    ]
}

/// `YYYY-MM-DDTHH:MM:SSZ`: sorts as text.
pub(crate) fn iso_date(secs: u64) -> String {
    let [y, m, d, h, min, s] = parts(secs);
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{min:02}:{s:02}Z")
}

/// `YYYYMMDDHHMMSSmmm`, as the installers name what they put aside.
pub(crate) fn stamp(ms: u64) -> String {
    let [y, m, d, h, min, s] = parts(ms / 1000);
    format!("{y:04}{m:02}{d:02}{h:02}{min:02}{s:02}{:03}", ms % 1000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_written_as_in_the_list_and_by_the_installers() {
        for (secs, date) in [
            (0, "1970-01-01T00:00:00Z"),
            (951_782_400, "2000-02-29T00:00:00Z"),
            (1_798_020_000, "2026-12-23T10:00:00Z"),
            (1_798_761_599, "2026-12-31T23:59:59Z"),
            (1_835_395_200, "2028-02-29T00:00:00Z"),
        ] {
            assert_eq!(iso_date(secs), date);
        }
        assert_eq!(stamp(1_798_020_000_007), "20261223100000007");
    }
}
