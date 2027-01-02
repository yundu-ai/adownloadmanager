//! Shared formatting & visual badge derivation aligned with the official ADM Workbench UI.

use adm_ipc::{is_active_task_status, TaskStatusDto};

/// Format byte counts using compact human-readable units (`148.4 MB`, `24.6 MB`, `4 KiB`).
pub fn format_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GIB {
        format!("{:.2} GB", b / GIB)
    } else if b >= MIB {
        format!("{:.1} MB", b / MIB)
    } else if b >= KIB {
        format!("{:.1} KB", b / KIB)
    } else {
        format!("{bytes} B")
    }
}

/// Format transfer rate (`54.5 MB/s`, `812 KB/s`, `0 B/s`).
pub fn format_speed(bps: u64) -> String {
    if bps == 0 {
        return "0 B/s".to_string();
    }
    const KIB: f64 = 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    let v = bps as f64;
    if v >= MIB {
        format!("{:.1} MB/s", v / MIB)
    } else if v >= KIB {
        format!("{:.0} KB/s", v / KIB)
    } else {
        format!("{bps} B/s")
    }
}

/// Extract clean host name from a URL (`cdn.kernel.org`, `douyin.com`, etc.).
pub fn display_host(raw_url: &str) -> String {
    url::Url::parse(raw_url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_else(|| "local".to_string())
}

/// Compute integer/decimal completion percentage for display.
pub fn progress_percent(downloaded: u64, total: Option<u64>, status: &str) -> f64 {
    if is_done_status(status) {
        return 100.0;
    }
    match total {
        Some(t) if t > 0 => ((downloaded as f64 / t as f64) * 100.0).clamp(0.0, 100.0),
        _ => 0.0,
    }
}

pub fn is_done_status(status: &str) -> bool {
    let lower = status.to_ascii_lowercase();
    lower.starts_with("completed") || lower == "done" || lower == "skipped"
}

pub fn is_paused_status(status: &str) -> bool {
    let lower = status.to_ascii_lowercase();
    lower.starts_with("paused") || lower.starts_with("stopped") || lower.starts_with("cancelled")
}

pub fn is_failed_status(status: &str) -> bool {
    let lower = status.to_ascii_lowercase();
    lower.starts_with("failed") || lower.starts_with("error")
}

/// Derive the 2-character monospace file/protocol badge (`XZ`, `TS`, `4K`, `ZP`, `MP`, `GZ`)
/// and semantic color tone (`1..=5`) matching the official website Workbench queue rows.
pub fn derive_task_badge(task: &TaskStatusDto) -> (&'static str, u8) {
    let lower_name = task.filename.to_ascii_lowercase();
    let lower_proto = task
        .protocol_label
        .as_deref()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let lower_url = task.url.to_ascii_lowercase();

    if lower_name.contains("4k") || lower_proto.contains("dash") || lower_url.contains(".mpd") {
        return ("4K", 3);
    }
    if lower_proto.contains("hls") || lower_url.contains(".m3u8") || lower_name.ends_with(".ts") {
        return ("TS", 2);
    }
    if lower_name.ends_with(".xz") {
        return ("XZ", 1);
    }
    if lower_name.ends_with(".gz") || lower_name.ends_with(".tgz") {
        return ("GZ", 5);
    }
    if lower_name.ends_with(".zip") || lower_name.ends_with(".7z") || lower_name.ends_with(".rar") {
        return ("ZP", 4);
    }
    if lower_name.ends_with(".mp4")
        || lower_name.ends_with(".mkv")
        || lower_name.ends_with(".webm")
        || lower_name.ends_with(".mov")
    {
        return ("MP", 1);
    }
    if lower_name.ends_with(".iso") || lower_name.ends_with(".dmg") || lower_name.ends_with(".img") {
        return ("IS", 1);
    }
    if lower_name.ends_with(".apk") || lower_name.ends_with(".ipa") || lower_name.ends_with(".hap") {
        return ("PK", 2);
    }
    if lower_name.ends_with(".pdf") || lower_name.ends_with(".srt") || lower_name.ends_with(".ass") {
        return ("DC", 4);
    }
    ("DL", 5)
}

/// Derive concise protocol/connection subtitle for a task row or header (`HTTP/2 · 8 conn`, `HLS AES-128 · ts_to_mp4`, etc.).
pub fn derive_protocol_summary(task: &TaskStatusDto) -> String {
    if let Some(ref proto) = task.protocol_label.as_deref().filter(|p| !p.trim().is_empty()) {
        if task.active_workers > 1 && !proto.contains("conn") {
            return format!("{proto} · {} conn", task.active_workers);
        }
        return (*proto).to_string();
    }
    let lower_url = task.url.to_ascii_lowercase();
    if lower_url.contains(".m3u8") {
        return "HLS · ts_to_mp4".to_string();
    }
    if lower_url.contains(".mpd") {
        return "DASH fMP4".to_string();
    }
    if lower_url.starts_with("ftp://") {
        return format!("FTP · {} conn", task.active_workers.max(1));
    }
    if task.active_workers > 0 {
        return format!("HTTP/2 · {} conn", task.active_workers);
    }
    "HTTP/2".to_string()
}

/// Right-aligned rate/state cell text in the compact queue column (`54.5 MB/s`, `Verified`, `Done`, `82%`).
pub fn derive_rate_badge(task: &TaskStatusDto, zh: bool) -> (String, bool) {
    if is_active_task_status(&task.status) && task.speed_bps > 0 {
        return (format_speed(task.speed_bps), false);
    }
    if task
        .checksum_status
        .as_deref()
        .is_some_and(|s| s.eq_ignore_ascii_case("matched") || s.eq_ignore_ascii_case("verified"))
    {
        return (if zh { "已校验" } else { "Verified" }.to_string(), false);
    }
    if is_done_status(&task.status) {
        return (if zh { "完成" } else { "Done" }.to_string(), true);
    }
    if is_paused_status(&task.status) {
        let pct = progress_percent(task.downloaded_bytes, task.total_bytes, &task.status);
        return (format!("{pct:.0}%"), true);
    }
    if is_failed_status(&task.status) {
        return (if zh { "失败" } else { "Failed" }.to_string(), true);
    }
    if is_active_task_status(&task.status) {
        let lower = task.status.to_ascii_lowercase();
        if lower.contains("remux") || lower.contains("mux") {
            return (if zh { "混流中" } else { "Remuxing" }.to_string(), false);
        }
        let pct = progress_percent(task.downloaded_bytes, task.total_bytes, &task.status);
        return (format!("{pct:.0}%"), false);
    }
    (task.status.clone(), true)
}

/// Human-friendly status tag shown in the inspector subtitle.
pub fn derive_status_label(task: &TaskStatusDto, zh: bool) -> String {
    let has_steal = task.segments.iter().any(|s| s.stolen_from.is_some()) || task.total_splits > 0;
    if is_active_task_status(&task.status) {
        let lower = task.status.to_ascii_lowercase();
        if lower.contains("remux") || lower.contains("mux") {
            return if zh { "无损混流中" } else { "Remuxing" }.to_string();
        }
        if has_steal {
            return if zh { "动态窃取中" } else { "Stealing" }.to_string();
        }
        return if zh { "下载中" } else { "Downloading" }.to_string();
    }
    if is_done_status(&task.status) {
        return if zh { "已完成" } else { "Done" }.to_string();
    }
    if is_paused_status(&task.status) {
        return if zh { "已暂停" } else { "Paused" }.to_string();
    }
    task.status.clone()
}
