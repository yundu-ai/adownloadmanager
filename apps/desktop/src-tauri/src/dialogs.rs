use std::path::PathBuf;
use tauri::AppHandle;
use tauri_plugin_dialog::{DialogExt, FilePath};

fn file_path_to_string(path: FilePath) -> Option<String> {
    match path {
        FilePath::Path(p) => Some(p.to_string_lossy().into_owned()),
        FilePath::Url(u) => u
            .to_file_path()
            .ok()
            .map(|p| p.to_string_lossy().into_owned())
            .or_else(|| Some(u.to_string())),
    }
}

/// Open a native OS directory picker dialog and return the chosen folder path, or `None` if cancelled.
#[tauri::command]
pub async fn pick_folder(
    app: AppHandle,
    title: Option<String>,
    default_path: Option<String>,
) -> Result<Option<String>, String> {
    let mut builder = app.dialog().file();
    if let Some(t) = title.filter(|s| !s.trim().is_empty()) {
        builder = builder.set_title(t);
    }
    if let Some(dir) = default_path
        .map(|s| PathBuf::from(s.trim()))
        .filter(|p| p.exists())
    {
        builder = builder.set_directory(dir);
    }

    let (tx, rx) = std::sync::mpsc::sync_channel::<Option<FilePath>>(1);
    builder.pick_folder(move |picked| {
        let _ = tx.send(picked);
    });

    let picked = tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten())
        .await
        .map_err(|e| format!("folder dialog join failed: {e}"))?;

    Ok(picked.and_then(file_path_to_string))
}

/// Open a native OS file picker dialog and return the chosen file path, or `None` if cancelled.
#[tauri::command]
pub async fn pick_open_file(
    app: AppHandle,
    title: Option<String>,
    default_path: Option<String>,
    filter_name: Option<String>,
    extensions: Option<Vec<String>>,
) -> Result<Option<String>, String> {
    let mut builder = app.dialog().file();
    if let Some(t) = title.filter(|s| !s.trim().is_empty()) {
        builder = builder.set_title(t);
    }
    if let Some(dir) = default_path
        .map(|s| PathBuf::from(s.trim()))
        .filter(|p| p.exists())
    {
        builder = builder.set_directory(dir);
    }
    if let (Some(name), Some(exts)) = (filter_name, extensions) {
        let refs: Vec<&str> = exts.iter().map(String::as_str).collect();
        if !refs.is_empty() {
            builder = builder.add_filter(name, &refs);
        }
    }

    let (tx, rx) = std::sync::mpsc::sync_channel::<Option<FilePath>>(1);
    builder.pick_file(move |picked| {
        let _ = tx.send(picked);
    });

    let picked = tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten())
        .await
        .map_err(|e| format!("open-file dialog join failed: {e}"))?;

    Ok(picked.and_then(file_path_to_string))
}

/// Open a native OS save-file dialog and return the chosen destination path, or `None` if cancelled.
#[tauri::command]
pub async fn pick_save_file(
    app: AppHandle,
    title: Option<String>,
    default_path: Option<String>,
    default_name: Option<String>,
) -> Result<Option<String>, String> {
    let mut builder = app.dialog().file();
    if let Some(t) = title.filter(|s| !s.trim().is_empty()) {
        builder = builder.set_title(t);
    }
    if let Some(dir) = default_path
        .map(|s| PathBuf::from(s.trim()))
        .filter(|p| p.exists())
    {
        builder = builder.set_directory(dir);
    }
    if let Some(name) = default_name.filter(|s| !s.trim().is_empty()) {
        builder = builder.set_file_name(name);
    }

    let (tx, rx) = std::sync::mpsc::sync_channel::<Option<FilePath>>(1);
    builder.save_file(move |picked| {
        let _ = tx.send(picked);
    });

    let picked = tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten())
        .await
        .map_err(|e| format!("save-file dialog join failed: {e}"))?;

    Ok(picked.and_then(file_path_to_string))
}
