use std::sync::atomic::{AtomicBool, Ordering};
use tauri::window::{ProgressBarState, ProgressBarStatus};
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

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
        let scaled = if (0.0..=1.0).contains(&raw) {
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
        .take(40)
        .collect();
    if cleaned.is_empty() {
        "default".to_string()
    } else {
        cleaned
    }
}

fn encode_query_component(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

struct ChildWindowSpec {
    label: String,
    title: &'static str,
    width: f64,
    height: f64,
    min_size: Option<(f64, f64)>,
    always_on_top: bool,
    decorations: bool,
    resizable: bool,
    query: String,
}

fn build_child_spec(kind: &str, payload: Option<&str>) -> Result<ChildWindowSpec, String> {
    let raw_id = payload.unwrap_or("").trim();
    let key = sanitize_label_fragment(if raw_id.is_empty() { "default" } else { raw_id });
    let encoded = encode_query_component(if raw_id.is_empty() { "default" } else { raw_id });

    match kind.trim().to_ascii_lowercase().as_str() {
        "drop" | "drop_target" => Ok(ChildWindowSpec {
            label: "drop-target".to_string(),
            title: "ADM Drop Target",
            width: 176.0,
            height: 176.0,
            min_size: None,
            always_on_top: true,
            decorations: false,
            resizable: false,
            query: "index.html?window=drop".to_string(),
        }),
        "offer" => Ok(ChildWindowSpec {
            label: format!("offer-{key}"),
            title: "Download Offer - ADM",
            width: 560.0,
            height: 540.0,
            min_size: Some((460.0, 400.0)),
            always_on_top: true,
            decorations: true,
            resizable: true,
            query: format!("index.html?window=offer&offerId={encoded}"),
        }),
        "progress" => Ok(ChildWindowSpec {
            label: format!("progress-{key}"),
            title: "Download Progress - ADM",
            width: 580.0,
            height: 480.0,
            min_size: Some((460.0, 320.0)),
            always_on_top: false,
            decorations: true,
            resizable: true,
            query: format!("index.html?window=progress&taskId={encoded}"),
        }),
        "complete" => Ok(ChildWindowSpec {
            label: format!("complete-{key}"),
            title: "Download Complete - ADM",
            width: 500.0,
            height: 310.0,
            min_size: Some((420.0, 250.0)),
            always_on_top: true,
            decorations: true,
            resizable: false,
            query: format!("index.html?window=complete&taskId={encoded}"),
        }),
        other => Err(format!("unsupported child window kind: {other}")),
    }
}

/// Open or focus an independent native child window (`offer`, `drop`/`drop_target`, `progress`, `complete`).
#[tauri::command]
pub fn open_child_window(
    app: AppHandle,
    kind: String,
    payload: Option<String>,
    minimized: Option<bool>,
) -> Result<String, String> {
    let spec = build_child_spec(&kind, payload.as_deref())?;
    let start_minimized = minimized.unwrap_or(false) && spec.label.starts_with("progress-");

    if let Some(existing) = app.get_webview_window(&spec.label) {
        if !start_minimized {
            let _ = existing.unminimize();
            let _ = existing.show();
            let _ = existing.set_focus();
        }
        return Ok(spec.label);
    }

    let mut builder = WebviewWindowBuilder::new(&app, &spec.label, WebviewUrl::App(spec.query.into()))
        .title(spec.title)
        .inner_size(spec.width, spec.height)
        .resizable(spec.resizable)
        .decorations(spec.decorations)
        .always_on_top(spec.always_on_top)
        .focused(!start_minimized)
        .center();

    if let Some((min_w, min_h)) = spec.min_size {
        builder = builder.min_inner_size(min_w, min_h);
    }

    let created = builder
        .build()
        .map_err(|e| format!("failed to open child window '{}': {e}", spec.label))?;

    if start_minimized {
        let _ = created.minimize();
    }

    Ok(spec.label)
}

#[tauri::command]
pub fn close_child_window(app: AppHandle, label: String) -> Result<bool, String> {
    if label == "main" {
        return Err("cannot close main window via close_child_window".into());
    }
    if let Some(win) = app.get_webview_window(&label) {
        win.close()
            .map_err(|e| format!("failed to close window '{label}': {e}"))?;
        Ok(true)
    } else {
        Ok(false)
    }
}

#[tauri::command]
pub fn toggle_drop_target_window(app: AppHandle) -> Result<bool, String> {
    if let Some(existing) = app.get_webview_window("drop-target") {
        let _ = existing.close();
        return Ok(false);
    }
    open_child_window(app, "drop".to_string(), None, Some(false))?;
    Ok(true)
}

#[tauri::command]
pub fn set_always_on_top(
    app: AppHandle,
    window: WebviewWindow,
    enabled: bool,
    label: Option<String>,
) -> Result<(), String> {
    let target = match label {
        Some(ref lbl) if !lbl.is_empty() => app
            .get_webview_window(lbl)
            .ok_or_else(|| format!("window '{lbl}' not found"))?,
        _ => window,
    };
    target
        .set_always_on_top(enabled)
        .map_err(|e| format!("failed to set always_on_top: {e}"))
}

#[tauri::command]
pub fn set_window_title(
    app: AppHandle,
    window: WebviewWindow,
    title: String,
    label: Option<String>,
) -> Result<(), String> {
    let target = match label {
        Some(ref lbl) if !lbl.is_empty() => app
            .get_webview_window(lbl)
            .ok_or_else(|| format!("window '{lbl}' not found"))?,
        _ => window,
    };
    target
        .set_title(&title)
        .map_err(|e| format!("failed to set window title: {e}"))
}
