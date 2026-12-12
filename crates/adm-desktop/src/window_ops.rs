use dioxus::desktop::tao::window::{ProgressBarState, ProgressState};
use dioxus::desktop::{DesktopContext, WindowCloseBehaviour};
use std::path::{Path, PathBuf};

use crate::format::format_speed;
use crate::i18n::{tr, Language};

pub use crate::native_ops::{
    build_local_file_uri, extract_urls_from_drop_parts, extract_urls_from_drop_text,
    extract_urls_from_link_file, file_drag_payload, guess_mime_from_filename,
    open_file_with_system, FileDragPayload, MAX_LINK_FILE_BYTES,
};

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

/// Resolve window close behaviour dynamically based on `settings.close_to_tray` and tray availability.
pub fn resolve_close_behaviour(close_to_tray: bool, tray_available: bool) -> WindowCloseBehaviour {
    if close_to_tray && tray_available {
        WindowCloseBehaviour::WindowHides
    } else {
        WindowCloseBehaviour::WindowCloses
    }
}

/// Build cross-platform `tao` taskbar/dock progress bar state.
pub fn build_taskbar_progress_state(
    active_count: usize,
    active_progress: Option<f64>,
    has_quota_paused: bool,
) -> ProgressBarState {
    if active_count > 0 {
        match active_progress {
            Some(ratio) => ProgressBarState {
                state: Some(ProgressState::Normal),
                progress: Some((ratio.clamp(0.0, 1.0) * 100.0).round() as u64),
                desktop_filename: Some("adm.desktop".to_string()),
            },
            None => ProgressBarState {
                state: Some(ProgressState::Indeterminate),
                progress: None,
                desktop_filename: Some("adm.desktop".to_string()),
            },
        }
    } else if has_quota_paused {
        ProgressBarState {
            state: Some(ProgressState::Paused),
            progress: Some(100),
            desktop_filename: Some("adm.desktop".to_string()),
        }
    } else {
        ProgressBarState {
            state: Some(ProgressState::None),
            progress: None,
            desktop_filename: Some("adm.desktop".to_string()),
        }
    }
}

/// Apply window title badge, close-to-tray behaviour, and OS taskbar/dock progress bar.
pub fn sync_native_window(
    desktop: &DesktopContext,
    title: &str,
    close_to_tray: bool,
    tray_available: bool,
    active_count: usize,
    active_progress: Option<f64>,
    has_quota_paused: bool,
) {
    desktop.set_title(title);
    desktop.set_close_behavior(resolve_close_behaviour(close_to_tray, tray_available));
    desktop.set_progress_bar(build_taskbar_progress_state(
        active_count,
        active_progress,
        has_quota_paused,
    ));
}

#[cfg(target_os = "macos")]
fn activate_macos_app() {
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    // SAFETY: `NSApplication.sharedApplication` and `activateIgnoringOtherApps:` are standard
    // AppKit main-thread calls invoked from the Dioxus Desktop UI thread so Offer/Progress
    // windows reliably surface above the active browser window.
    unsafe {
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        if !app.is_null() {
            let _: () = msg_send![app, activateIgnoringOtherApps: true];
        }
    }
}

pub fn show_and_focus_window(desktop: &DesktopContext) {
    #[cfg(target_os = "macos")]
    activate_macos_app();
    desktop.set_visible(true);
    desktop.set_minimized(false);
    desktop.set_focus();
}

pub fn toggle_window_visibility(desktop: &DesktopContext) {
    if desktop.is_visible() {
        desktop.set_visible(false);
    } else {
        show_and_focus_window(desktop);
    }
}

/// Native OS directory picker helper backed by `rfd`.
pub fn pick_directory(initial: Option<&Path>) -> Option<PathBuf> {
    let mut dlg = rfd::FileDialog::new();
    if let Some(dir) = initial {
        dlg = dlg.set_directory(dir);
    }
    dlg.pick_folder()
}

/// Native OS file open dialog helper backed by `rfd`.
pub fn pick_open_file(title: &str, filter_name: &str, extensions: &[&str]) -> Option<PathBuf> {
    let mut dlg = rfd::FileDialog::new().set_title(title);
    if !extensions.is_empty() {
        dlg = dlg.add_filter(filter_name, extensions);
    }
    dlg.pick_file()
}

/// Native OS file save dialog helper backed by `rfd`, enforcing the expected extension when omitted.
pub fn pick_save_file(
    title: &str,
    default_name: &str,
    filter_name: &str,
    extensions: &[&str],
) -> Option<PathBuf> {
    let mut dlg = rfd::FileDialog::new()
        .set_title(title)
        .set_file_name(default_name);
    if !extensions.is_empty() {
        dlg = dlg.add_filter(filter_name, extensions);
    }
    dlg.save_file()
        .map(|p| ensure_allowed_extension(p, extensions))
}

/// Ensure a user-chosen save path ends with one of `allowed_extensions` (defaulting to the first).
pub fn ensure_allowed_extension(path: PathBuf, allowed_extensions: &[&str]) -> PathBuf {
    let Some(default_ext) = allowed_extensions.first() else {
        return path;
    };
    let matches_allowed = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            allowed_extensions
                .iter()
                .any(|cand| cand.eq_ignore_ascii_case(ext))
        });
    if matches_allowed {
        path
    } else {
        path.with_extension(default_ext)
    }
}

/// Read plain text from OS clipboard via `arboard`.
pub fn read_clipboard_text() -> Option<String> {
    let mut cb = arboard::Clipboard::new().ok()?;
    cb.get_text().ok()
}

/// Copy plain text into OS clipboard via `arboard`.
pub fn write_clipboard_text(text: &str) -> bool {
    arboard::Clipboard::new()
        .and_then(|mut cb| cb.set_text(text.to_string()))
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_idle_and_active_window_titles_with_progress_badge() {
        assert_eq!(
            format_window_title(Language::ZhCn, None, 0, 0),
            "ADM — 下载管理器"
        );
        assert_eq!(
            format_window_title(Language::En, Some(0.642), 2 * 1024 * 1024, 2),
            "[64%] 2.00 MiB/s — ADM"
        );
        assert_eq!(
            format_window_title(Language::En, None, 512 * 1024, 1),
            "[1 active] 512.0 KiB/s — ADM"
        );
    }

    #[test]
    fn resolves_close_behaviour_and_taskbar_progress() {
        assert_eq!(
            resolve_close_behaviour(true, true),
            WindowCloseBehaviour::WindowHides
        );
        assert_eq!(
            resolve_close_behaviour(false, true),
            WindowCloseBehaviour::WindowCloses
        );
        assert_eq!(
            resolve_close_behaviour(true, false),
            WindowCloseBehaviour::WindowCloses
        );

        let active = build_taskbar_progress_state(2, Some(0.75), false);
        assert_eq!(active.progress, Some(75));
        assert_eq!(active.desktop_filename.as_deref(), Some("adm.desktop"));
        let idle = build_taskbar_progress_state(0, None, false);
        assert_eq!(idle.progress, None);
        assert_eq!(idle.desktop_filename.as_deref(), Some("adm.desktop"));
    }

    #[test]
    fn enforces_allowed_export_file_extensions() {
        assert_eq!(
            ensure_allowed_extension(PathBuf::from("/tmp/list"), &["ef2"]),
            PathBuf::from("/tmp/list.ef2")
        );
        assert_eq!(
            ensure_allowed_extension(PathBuf::from("/tmp/list.EF2"), &["ef2"]),
            PathBuf::from("/tmp/list.EF2")
        );
        assert_eq!(
            ensure_allowed_extension(PathBuf::from("/tmp/urls.json"), &["txt"]),
            PathBuf::from("/tmp/urls.txt")
        );
    }
}
