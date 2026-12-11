use std::sync::atomic::{AtomicBool, Ordering};
use tauri::window::{ProgressBarState, ProgressBarStatus};
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindowBuilder};

pub struct ShellState {
    pub close_to_tray: AtomicBool,
}

impl Default for ShellState {
    fn default() -> Self {
        Self {
            close_to_tray: AtomicBool::new(true),
        }
    }
}

pub fn show_and_focus_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

pub fn toggle_main_visibility(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let visible = window.is_visible().unwrap_or(false);
        if visible {
            let _ = window.hide();
        } else {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        }
    }
}

#[tauri::command]
pub fn focus_main_window(app: AppHandle) -> Result<(), String> {
    show_and_focus_main(&app);
    Ok(())
}

#[tauri::command]
pub fn set_close_to_tray(enabled: bool, state: State<'_, ShellState>) {
    state.close_to_tray.store(enabled, Ordering::Relaxed);
}

/// Update cross-platform taskbar / dock download progress on the main window.
/// `progress` is `0.0..=1.0` (or `0.0..=100.0` normalized cleanly) and `state` is
/// `"none" | "normal" | "indeterminate" | "paused" | "error"`.
#[tauri::command]
pub fn set_taskbar_progress(
    app: AppHandle,
    progress: Option<f64>,
    state: String,
) -> Result<(), String> {
    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };
    let status = match state.trim().to_ascii_lowercase().as_str() {
        "normal" => ProgressBarStatus::Normal,
        "indeterminate" => ProgressBarStatus::Indeterminate,
        "paused" => ProgressBarStatus::Paused,
        "error" => ProgressBarStatus::Error,
        _ => ProgressBarStatus::None,
    };
    let pct = progress.map(|raw| {
        let scaled = if raw <= 1.0 && raw >= 0.0 {
            raw * 100.0
        } else {
            raw
        };
        scaled.clamp(0.0, 100.0).round() as u64
    });
    window
        .set_progress_bar(ProgressBarState {
            status: Some(status),
            progress: if matches!(status, ProgressBarStatus::None) {
                None
            } else {
                pct
            },
        })
        .map_err(|e| format!("failed to set taskbar progress: {e}"))
}

fn sanitize_label_fragment(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(36)
        .collect();
    if cleaned.is_empty() {
        "default".to_string()
    } else {
        cleaned
    }
}

/// Open or focus an independent native child window (`offer`, `drop_target`, `progress`, `complete`).
#[tauri::command]
pub fn open_child_window(
    app: AppHandle,
    kind: String,
    payload: Option<String>,
) -> Result<String, String> {
    let key = sanitize_label_fragment(payload.as_deref().unwrap_or("default"));
    let (label, title, width, height, always_on_top, resizable) = match kind.as_str() {
        "drop_target" => ("drop-target".to_string(), "ADM Drop Target", 148.0, 148.0, true, false),
        "offer" => (format!("offer-{key}"), "Download Offer - ADM", 540.0, 440.0, true, true),
        "progress" => (format!("progress-{key}"), "Download Progress - ADM", 520.0, 360.0, false, true),
        "complete" => (format!("complete-{key}"), "Download Complete - ADM", 480.0, 260.0, true, false),
        other => return Err(format!("unsupported child window kind: {other}")),
    };

    if let Some(existing) = app.get_webview_window(&label) {
        let _ = existing.unminimize();
        let _ = existing.show();
        let _ = existing.set_focus();
        return Ok(label);
    }

    let query = match payload {
        Some(ref p) if !p.is_empty() => format!("index.html?window={kind}&id={key}"),
        _ => format!("index.html?window={kind}"),
    };

    WebviewWindowBuilder::new(&app, &label, WebviewUrl::App(query.into()))
        .title(title)
        .inner_size(width, height)
        .resizable(resizable)
        .always_on_top(always_on_top)
        .center()
        .build()
        .map_err(|e| format!("failed to open child window '{label}': {e}"))?;

    Ok(label)
}
