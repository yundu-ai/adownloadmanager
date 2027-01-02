use adm_platform::{civil_from_days, days_from_civil, local_wall_clock};
use std::path::Path;

/// Pure formatting helpers for desktop UI tabular numbers and labels.

pub fn format_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * 1024.0;
    const GIB: f64 = MIB * 1024.0;
    const TIB: f64 = GIB * 1024.0;

    let b = bytes as f64;
    if b >= TIB {
        format!("{:.2} TiB", b / TIB)
    } else if b >= GIB {
        format!("{:.2} GiB", b / GIB)
    } else if b >= MIB {
        format!("{:.2} MiB", b / MIB)
    } else if b >= KIB {
        format!("{:.1} KiB", b / KIB)
    } else {
        format!("{bytes} B")
    }
}

pub fn format_speed(bps: u64) -> String {
    if bps == 0 {
        "0 B/s".to_string()
    } else {
        format!("{}/s", format_bytes(bps))
    }
}

pub fn format_eta(remaining_bytes: u64, speed_bps: u64) -> String {
    if speed_bps == 0 {
        return "—".to_string();
    }
    let secs = remaining_bytes / speed_bps;
    format_duration(secs)
}

pub fn format_duration(total_secs: u64) -> String {
    let hours = total_secs / 3600;
    let mins = (total_secs % 3600) / 60;
    let secs = total_secs % 60;
    if hours > 0 {
        format!("{hours}h {mins:02}m")
    } else if mins > 0 {
        format!("{mins}m {secs:02}s")
    } else {
        format!("{secs}s")
    }
}

pub fn format_percent(downloaded: u64, total: Option<u64>, status: &str) -> String {
    if status.starts_with("completed") {
        return "100%".to_string();
    }
    match total {
        Some(t) if t > 0 => {
            let pct = ((downloaded as f64 / t as f64) * 100.0).clamp(0.0, 100.0);
            if pct >= 99.95 && !status.starts_with("completed") {
                "99.9%".to_string()
            } else {
                format!("{pct:.1}%")
            }
        }
        _ => "—".to_string(),
    }
}

pub fn format_progress_ratio(downloaded: u64, total: Option<u64>, status: &str) -> f64 {
    if status.starts_with("completed") {
        return 1.0;
    }
    match total {
        Some(t) if t > 0 => (downloaded as f64 / t as f64).clamp(0.0, 1.0),
        _ => 0.0,
    }
}

pub fn display_host(raw_url: &str) -> String {
    url::Url::parse(raw_url)
        .ok()
        .and_then(|u| u.host_str().map(String::from))
        .unwrap_or_default()
}

/// Extract parent directory of a file output path for display and relocation forms.
pub fn parent_dir_of(path: &str) -> String {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    Path::new(trimmed)
        .parent()
        .map(|p| p.display().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| trimmed.to_string())
}

/// Resolve current local OS UTC offset in seconds using `adm_platform::local_wall_clock()`.
/// Rounded to nearest 15 minutes (900s) to stay immune to minute-rollover races on Windows.
pub fn local_utc_offset_secs() -> i64 {
    let clk = local_wall_clock();
    let local_civil_secs = days_from_civil(clk.year, clk.month, clk.day) * 86_400
        + i64::from(clk.hour) * 3_600
        + i64::from(clk.minute) * 60;
    let utc_minute_secs = clk.minute_epoch * 60;
    let diff = local_civil_secs - utc_minute_secs;
    ((diff + 450).div_euclid(900)) * 900
}

/// Format Unix epoch seconds into `YYYY-MM-DD HH:MM:SS` using an explicit timezone offset (seconds).
pub fn format_timestamp_with_offset(epoch_secs: i64, offset_secs: i64) -> String {
    if epoch_secs <= 0 {
        return "—".to_string();
    }
    let shifted = epoch_secs.saturating_add(offset_secs);
    let days = shifted.div_euclid(86_400);
    let secs_of_day = shifted.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    let second = secs_of_day % 60;
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}")
}

/// Format Unix epoch seconds into local-timezone `YYYY-MM-DD HH:MM:SS`.
pub fn format_local_timestamp(epoch_secs: i64) -> String {
    format_timestamp_with_offset(epoch_secs, local_utc_offset_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_byte_units_cleanly() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1536), "1.5 KiB");
        assert_eq!(format_bytes(1024 * 1024 * 5 / 2), "2.50 MiB");
        assert_eq!(format_bytes(2 * 1024 * 1024 * 1024), "2.00 GiB");
    }

    #[test]
    fn formats_speed_eta_and_percent() {
        assert_eq!(format_speed(0), "0 B/s");
        assert_eq!(format_speed(2048), "2.0 KiB/s");
        assert_eq!(format_eta(1000, 0), "—");
        assert_eq!(format_eta(3665 * 100, 100), "1h 01m");
        assert_eq!(format_eta(125 * 10, 10), "2m 05s");
        assert_eq!(format_percent(50, Some(200), "downloading"), "25.0%");
        assert_eq!(format_percent(200, Some(200), "completed"), "100%");
        assert_eq!(format_percent(50, None, "downloading"), "—");
    }

    #[test]
    fn formats_timestamps_with_local_and_explicit_timezone_offsets() {
        // 2026-01-15 22:30:45 UTC = 1768516245
        let ts = 1_768_516_245;
        assert_eq!(format_timestamp_with_offset(0, 0), "—");
        assert_eq!(format_timestamp_with_offset(-5, 28_800), "—");
        assert_eq!(format_timestamp_with_offset(ts, 0), "2026-01-15 22:30:45");
        // UTC+8 crosses midnight into 2026-01-16 06:30:45
        assert_eq!(
            format_timestamp_with_offset(ts, 8 * 3_600),
            "2026-01-16 06:30:45"
        );
        // UTC-5 stays on 2026-01-15 17:30:45
        assert_eq!(
            format_timestamp_with_offset(ts, -5 * 3_600),
            "2026-01-15 17:30:45"
        );
        // UTC+5:30 fractional timezone
        assert_eq!(
            format_timestamp_with_offset(ts, 5 * 3_600 + 1_800),
            "2026-01-16 04:00:45"
        );
        // Local offset stays within valid IANA bounds (-12h .. +14h)
        let offset = local_utc_offset_secs();
        assert!((-12 * 3_600..=14 * 3_600).contains(&offset));
        assert_eq!(offset % 900, 0);
        assert_eq!(format_local_timestamp(ts).len(), 19);
    }

    #[test]
    fn extracts_parent_directory_cleanly() {
        assert_eq!(parent_dir_of("/tmp/Downloads/file.zip"), "/tmp/Downloads");
        assert_eq!(parent_dir_of(""), "");
    }
}
