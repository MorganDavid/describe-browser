//! Times in `permissions.json`, such as `2026-12-23T14:32:00Z`: in UTC, to the second, so that
//! people can read them.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

const SECONDS_IN_A_DAY: u64 = 24 * 60 * 60;

/// Times before 1970 are written as 1970.
pub fn write_time(time: SystemTime) -> String {
    let seconds = time.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let (days, in_day) = (seconds / SECONDS_IN_A_DAY, seconds % SECONDS_IN_A_DAY);
    let (year, month, day) = find_date_of_day(days as i64);
    let (hour, minute, second) = (in_day / 3600, in_day / 60 % 60, in_day % 60);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Only what [`write_time`] writes.
pub fn read_time(text: &str) -> Option<SystemTime> {
    let bytes = text.as_bytes();
    let is_shaped_right = bytes.len() == 20
        && bytes.iter().enumerate().all(|(at, byte)| match at {
            4 | 7 => *byte == b'-',
            10 => *byte == b'T',
            13 | 16 => *byte == b':',
            19 => *byte == b'Z',
            _ => byte.is_ascii_digit(),
        });
    if !is_shaped_right {
        return None;
    }
    let number = |from: usize, to: usize| text[from..to].parse::<u64>().ok();
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    let (hour, minute, second) = (number(11, 13)?, number(14, 16)?, number(17, 19)?);
    let is_possible = (1970..=9999).contains(&year)
        && (1..=12).contains(&month)
        && (1..=31).contains(&day)
        && hour < 24
        && minute < 60
        && second < 60;
    if !is_possible {
        return None;
    }
    let days = count_days_since_1970(year as i64, month as i64, day as i64);
    // A day that the month doesn't have, such as 31 February.
    if find_date_of_day(days) != (year as i64, month as i64, day as i64) {
        return None;
    }
    let seconds = days as u64 * SECONDS_IN_A_DAY + hour * 3600 + minute * 60 + second;
    Some(UNIX_EPOCH + Duration::from_secs(seconds))
}

/// Howard Hinnant's `days_from_civil`.
fn count_days_since_1970(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// Howard Hinnant's `civil_from_days`.
fn find_date_of_day(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_shifted = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_shifted + 2) / 5 + 1;
    let month = if month_shifted < 10 {
        month_shifted + 3
    } else {
        month_shifted - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_written_in_utc_and_read_back() {
        let time = UNIX_EPOCH + Duration::from_secs(1_798_036_320);
        assert_eq!(write_time(time), "2026-12-23T14:32:00Z");
        assert_eq!(read_time("2026-12-23T14:32:00Z"), Some(time));
        assert_eq!(write_time(UNIX_EPOCH), "1970-01-01T00:00:00Z");
        for seconds in [0, 951_782_400, 4_107_542_399, 1_709_208_000] {
            let time = UNIX_EPOCH + Duration::from_secs(seconds);
            assert_eq!(read_time(&write_time(time)), Some(time), "{seconds}");
        }
        assert_eq!(write_time(UNIX_EPOCH + Duration::from_secs(951_782_400)), "2000-02-29T00:00:00Z");
        for wrong in [
            "2026-02-30T00:00:00Z",
            "2026-12-23 14:32:00Z",
            "2026-12-23T14:32:00",
            "2026-13-01T00:00:00Z",
            "2026-12-23T24:00:00Z",
            "tomorrow",
        ] {
            assert_eq!(read_time(wrong), None, "{wrong}");
        }
    }
}
