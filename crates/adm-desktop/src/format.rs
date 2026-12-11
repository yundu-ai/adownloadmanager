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
}
