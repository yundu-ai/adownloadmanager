//! RFC 9110 §5.6.7 HTTP-date parsing (IMF-fixdate, obsolete RFC 850, and ANSI C asctime)
//! plus helper for synchronizing finalized file mtime from server `Last-Modified`.

use std::fs::{File, OpenOptions};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tracing::warn;

/// Parse an HTTP-date string in any of the three RFC 9110 §5.6.7 formats:
/// - IMF-fixdate: `Sun, 06 Nov 1994 08:49:37 GMT`
/// - RFC 850: `Sunday, 06-Nov-94 08:49:37 GMT`
/// - ANSI C `asctime()`: `Sun Nov  6 08:49:37 1994`
pub fn parse_http_date(raw: &str) -> Option<SystemTime> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let secs = parse_imf_fixdate(s)
        .or_else(|| parse_rfc850(s))
        .or_else(|| parse_asctime(s))?;

    if secs >= 0 {
        UNIX_EPOCH.checked_add(Duration::from_secs(secs as u64))
    } else {
        UNIX_EPOCH.checked_sub(Duration::from_secs(secs.unsigned_abs()))
    }
}

/// Apply server `Last-Modified` HTTP-date to the local file's modification timestamp.
/// Returns `true` if the timestamp was parsed and applied successfully.
pub fn apply_file_mtime_from_http_date(path: &Path, last_modified: Option<&str>) -> bool {
    let Some(raw) = last_modified else {
        return false;
    };
    let Some(server_time) = parse_http_date(raw) else {
        warn!(path = %path.display(), last_modified = %raw, "failed to parse server Last-Modified HTTP-date");
        return false;
    };
    let file_res = OpenOptions::new()
        .write(true)
        .open(path)
        .or_else(|_| File::open(path));
    match file_res {
        Ok(file) => match file.set_modified(server_time) {
            Ok(()) => true,
            Err(e) => {
                warn!(path = %path.display(), error = %e, "failed to set file mtime from server Last-Modified");
                false
            }
        },
        Err(e) => {
            warn!(path = %path.display(), error = %e, "failed to open finalized file to set mtime");
            false
        }
    }
}

/// IMF-fixdate: `Sun, 06 Nov 1994 08:49:37 GMT`
fn parse_imf_fixdate(s: &str) -> Option<i64> {
    let (_, rest) = s.split_once(',')?;
    let parts: Vec<&str> = rest.split_whitespace().collect();
    if parts.len() != 5 {
        return None;
    }
    let tz = parts[4];
    if !tz.eq_ignore_ascii_case("GMT") && !tz.eq_ignore_ascii_case("UTC") {
        return None;
    }
    let day: u32 = parts[0].parse().ok()?;
    let month = parse_month(parts[1])?;
    let year: i64 = parts[2].parse().ok()?;
    if parts[2].len() != 4 {
        return None;
    }
    let (hour, min, sec) = parse_hms(parts[3])?;
    civil_to_unix_secs(year, month, day, hour, min, sec)
}

/// RFC 850: `Sunday, 06-Nov-94 08:49:37 GMT`
fn parse_rfc850(s: &str) -> Option<i64> {
    let (_, rest) = s.split_once(',')?;
    let parts: Vec<&str> = rest.split_whitespace().collect();
    if parts.len() != 3 {
        return None;
    }
    let tz = parts[2];
    if !tz.eq_ignore_ascii_case("GMT") && !tz.eq_ignore_ascii_case("UTC") {
        return None;
    }
    let date_parts: Vec<&str> = parts[0].split('-').collect();
    if date_parts.len() != 3 {
        return None;
    }
    let day: u32 = date_parts[0].parse().ok()?;
    let month = parse_month(date_parts[1])?;
    let raw_year: i64 = date_parts[2].parse().ok()?;
    let year = match date_parts[2].len() {
        2 => {
            if raw_year < 70 {
                2000 + raw_year
            } else {
                1900 + raw_year
            }
        }
        4 => raw_year,
        _ => return None,
    };
    let (hour, min, sec) = parse_hms(parts[1])?;
    civil_to_unix_secs(year, month, day, hour, min, sec)
}

/// ANSI C `asctime()`: `Sun Nov  6 08:49:37 1994`
fn parse_asctime(s: &str) -> Option<i64> {
    if s.contains(',') {
        return None;
    }
    let parts: Vec<&str> = s.split_whitespace().collect();
    if parts.len() != 5 {
        return None;
    }
    let month = parse_month(parts[1])?;
    let day: u32 = parts[2].parse().ok()?;
    let (hour, min, sec) = parse_hms(parts[3])?;
    let year: i64 = parts[4].parse().ok()?;
    if parts[4].len() != 4 {
        return None;
    }
    civil_to_unix_secs(year, month, day, hour, min, sec)
}

fn parse_month(s: &str) -> Option<u32> {
    match s.to_ascii_lowercase().as_str() {
        "jan" => Some(1),
        "feb" => Some(2),
        "mar" => Some(3),
        "apr" => Some(4),
        "may" => Some(5),
        "jun" => Some(6),
        "jul" => Some(7),
        "aug" => Some(8),
        "sep" => Some(9),
        "oct" => Some(10),
        "nov" => Some(11),
        "dec" => Some(12),
        _ => None,
    }
}

fn parse_hms(s: &str) -> Option<(u32, u32, u32)> {
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() != 3 {
        return None;
    }
    let hour: u32 = parts[0].parse().ok()?;
    let min: u32 = parts[1].parse().ok()?;
    let sec: u32 = parts[2].parse().ok()?;
    if hour > 23 || min > 59 || sec > 60 {
        return None;
    }
    Some((hour, min, sec))
}

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

fn civil_to_unix_secs(
    year: i64,
    month: u32,
    day: u32,
    hour: u32,
    min: u32,
    sec: u32,
) -> Option<i64> {
    if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
        return None;
    }
    let days = days_from_civil(year, month, day);
    let day_secs = days.checked_mul(86_400)?;
    let hms_secs = (hour as i64) * 3_600 + (min as i64) * 60 + (sec as i64);
    day_secs.checked_add(hms_secs)
}

/// Howard Hinnant's proleptic Gregorian calendar to days since 1970-01-01.
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = month as u64;
    let d = day as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_three_rfc9110_http_date_formats() {
        // RFC 9110 canonical example: Sun, 06 Nov 1994 08:49:37 GMT == 784111777
        let expected = UNIX_EPOCH + Duration::from_secs(784_111_777);
        assert_eq!(parse_http_date("Sun, 06 Nov 1994 08:49:37 GMT"), Some(expected));
        assert_eq!(parse_http_date("Sunday, 06-Nov-94 08:49:37 GMT"), Some(expected));
        assert_eq!(parse_http_date("Sun Nov  6 08:49:37 1994"), Some(expected));
    }

    #[test]
    fn handles_leap_days_epoch_and_invalid_dates() {
        assert_eq!(parse_http_date("Thu, 01 Jan 1970 00:00:00 GMT"), Some(UNIX_EPOCH));
        // 2024 is leap year; 2023 is not
        assert!(parse_http_date("Thu, 29 Feb 2024 12:00:00 GMT").is_some());
        assert!(parse_http_date("Wed, 29 Feb 2023 12:00:00 GMT").is_none());
        assert!(parse_http_date("not-a-date").is_none());
        assert!(parse_http_date("Sun, 32 Nov 1994 08:49:37 GMT").is_none());
        assert!(parse_http_date("Sun, 06 Nov 1994 25:00:00 GMT").is_none());
    }

    #[test]
    fn applies_server_mtime_to_file() {
        let dir = std::env::temp_dir().join(format!("adm_mtime_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sample.bin");
        std::fs::write(&path, b"hello").unwrap();

        let applied = apply_file_mtime_from_http_date(&path, Some("Wed, 21 Oct 2015 07:28:00 GMT"));
        assert!(applied);
        let expected = parse_http_date("Wed, 21 Oct 2015 07:28:00 GMT").unwrap();
        let actual = std::fs::metadata(&path).unwrap().modified().unwrap();
        let diff = actual
            .duration_since(expected)
            .or_else(|_| expected.duration_since(actual))
            .unwrap();
        assert!(diff <= Duration::from_secs(1), "mtime diff too large: {diff:?}");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
