//! Shared multi-window keys, child-window host commands, and window title formatting.

use crate::format::format_speed;
use crate::i18n::{Language, tr};

/// Unique identity for each independent native OS child window.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum WindowKey {
    Offer(String),
    DropTarget,
    Progress(String),
    Complete(String),
}

/// Lightweight host commands sent from independent child windows back to the main window host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowHostCommand {
    FocusMainWindow,
    HideDropTarget,
    ToggleSpeedLimiter,
    SetProgressStartMinimized(bool),
    SelectTaskInMain(String),
    DismissDuplicate(String),
    WindowClosed(WindowKey),
}

/// Format main window title with live aggregate progress badge and total speed while downloading.
pub fn format_window_title(
    lang: Language,
    active_progress: Option<f64>,
    total_speed_bps: u64,
    active_count: usize,
) -> String {
    let s = tr(lang);
    if active_count == 0 {
        return format!("{} — {}", s.app_name, s.app_subtitle);
    }
    let badge = match active_progress {
        Some(ratio) => format!("[{}%]", (ratio * 100.0).round() as u64),
        None => format!("[{active_count} {}]", s.common.active_unit),
    };
    if total_speed_bps > 0 {
        format!("{badge} {} — {}", format_speed(total_speed_bps), s.app_name)
    } else {
        format!("{badge} — {}", s.app_name)
    }
}
