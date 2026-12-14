use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tracing::warn;

pub(crate) const PREFS_FILENAME: &str = "desktop_ui_prefs.json";
const MAX_URL_HISTORY: usize = 50;
pub const MIN_COLUMN_WIDTH: u32 = 64;
pub const MAX_COLUMN_WIDTH: u32 = 640;

/// All 13 canonical task table column identifiers.
pub const ALL_TABLE_COLUMNS: &[&str] = &[
    "filename", "category", "queue", "size", "progress", "speed", "eta",
    "status", "created_at", "last_attempt_at", "save_path", "referer", "description",
];

/// All 10 canonical customizable top action bar item identifiers.
pub const ALL_TOOLBAR_ITEMS: &[&str] = &[
    "add_url", "add_media", "batch_pattern", "batch_clipboard", "grabber",
    "resume", "pause", "stop_all", "clear_completed", "delete_selected",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeMode {
    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => Self::System,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn cycle(self) -> Self {
        match self {
            Self::System => Self::Light,
            Self::Light => Self::Dark,
            Self::Dark => Self::System,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VisualPreset {
    #[default]
    Modern,
    Classic,
    HighContrast,
}

impl VisualPreset {
    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "classic" => Self::Classic,
            "high_contrast" | "high-contrast" => Self::HighContrast,
            _ => Self::Modern,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Modern => "modern",
            Self::Classic => "classic",
            Self::HighContrast => "high_contrast",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskViewMode { #[default] Workbench, Table }

impl TaskViewMode {
    pub fn toggle(self) -> Self {
        match self { Self::Workbench => Self::Table, Self::Table => Self::Workbench }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DensityMode {
    Compact,
    #[default]
    Comfortable,
    Spacious,
}

impl DensityMode {
    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "compact" => Self::Compact,
            "spacious" => Self::Spacious,
            _ => Self::Comfortable,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Compact => "compact",
            Self::Comfortable => "comfortable",
            Self::Spacious => "spacious",
        }
    }
}

pub fn default_column_order() -> Vec<String> {
    ALL_TABLE_COLUMNS.iter().map(|s| (*s).to_string()).collect()
}

pub fn default_visible_columns() -> Vec<String> {
    vec![
        "filename".into(),
        "category".into(),
        "queue".into(),
        "size".into(),
        "progress".into(),
        "speed".into(),
        "eta".into(),
        "status".into(),
        "created_at".into(),
    ]
}

pub fn default_column_width(key: &str) -> u32 {
    match key {
        "filename" => 260,
        "category" => 110,
        "queue" => 118,
        "size" => 136,
        "progress" => 156,
        "speed" => 152,
        "eta" => 88,
        "status" => 112,
        "created_at" => 156,
        "last_attempt_at" => 156,
        "save_path" => 220,
        "referer" => 200,
        "description" => 200,
        _ => 120,
    }
}

pub fn default_toolbar_order() -> Vec<String> {
    ALL_TOOLBAR_ITEMS.iter().map(|s| (*s).to_string()).collect()
}

pub fn default_toolbar_items() -> Vec<String> {
    vec![
        "add_url".into(),
        "add_media".into(),
        "batch_pattern".into(),
        "batch_clipboard".into(),
        "grabber".into(),
        "resume".into(),
        "pause".into(),
        "stop_all".into(),
    ]
}

fn normalize_toolbar_key(raw: &str) -> Option<&'static str> {
    let mapped = match raw {
        "new_download" => "add_url",
        "new_stream" => "add_media",
        "batch_io" => "batch_clipboard",
        "site_grabber" => "grabber",
        other => other,
    };
    ALL_TOOLBAR_ITEMS.iter().copied().find(|k| *k == mapped)
}

fn default_show_complete_window() -> bool {
    true
}

fn default_language() -> String {
    "zh-CN".to_string()
}

fn default_font_size() -> u16 {
    13
}

/// Persistent client-local UI preferences stored at `<data_dir>/desktop_ui_prefs.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DesktopUiPrefs {
    pub theme: ThemeMode,
    pub preset: VisualPreset,
    pub density: DensityMode,
    pub accent_color: String,
    pub font_family: String,
    #[serde(default = "default_font_size")]
    pub font_size: u16,
    pub reduced_motion: bool,
    #[serde(default = "default_language")]
    pub language: String,
    pub sidebar_collapsed: bool,
    #[serde(default = "default_column_order")]
    pub column_order: Vec<String>,
    #[serde(default = "default_visible_columns")]
    pub visible_columns: Vec<String>,
    pub column_widths: HashMap<String, u32>,
    #[serde(default = "default_toolbar_order")]
    pub toolbar_order: Vec<String>,
    #[serde(default = "default_toolbar_items")]
    pub toolbar_items: Vec<String>,
    pub url_history: Vec<String>,
    #[serde(default = "default_show_complete_window")]
    pub show_complete_window: bool,
    #[serde(default)]
    pub progress_start_minimized: bool,
    #[serde(default)]
    pub task_view_mode: TaskViewMode,
    #[serde(default)]
    pub last_update_check_unix: Option<u64>,
}

impl Default for DesktopUiPrefs {
    fn default() -> Self {
        Self {
            theme: ThemeMode::System,
            preset: VisualPreset::Modern,
            density: DensityMode::Comfortable,
            accent_color: String::new(),
            font_family: String::new(),
            font_size: default_font_size(),
            reduced_motion: false,
            language: default_language(),
            sidebar_collapsed: false,
            column_order: default_column_order(),
            visible_columns: default_visible_columns(),
            column_widths: HashMap::new(),
            toolbar_order: default_toolbar_order(),
            toolbar_items: default_toolbar_items(),
            url_history: Vec::new(),
            show_complete_window: true,
            progress_start_minimized: false,
            task_view_mode: TaskViewMode::Workbench,
            last_update_check_unix: None,
        }
    }
}

impl DesktopUiPrefs {
    pub fn push_url_history(&mut self, url: impl Into<String>) {
        let trimmed = url.into().trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        self.url_history.retain(|item| item != &trimmed);
        self.url_history.insert(0, trimmed);
        if self.url_history.len() > MAX_URL_HISTORY {
            self.url_history.truncate(MAX_URL_HISTORY);
        }
    }

    /// Return all 13 canonical column keys in persisted display order (appending any missing).
    pub fn normalized_column_order(&self) -> Vec<String> {
        let mut out = Vec::with_capacity(ALL_TABLE_COLUMNS.len());
        for raw in &self.column_order {
            if ALL_TABLE_COLUMNS.contains(&raw.as_str()) && !out.contains(raw) {
                out.push(raw.clone());
            }
        }
        for &col in ALL_TABLE_COLUMNS {
            if !out.iter().any(|c| c == col) {
                out.push(col.to_string());
            }
        }
        out
    }

    /// Return currently visible columns ordered by `column_order` (`filename` is always kept).
    pub fn ordered_visible_columns(&self) -> Vec<String> {
        let order = self.normalized_column_order();
        let mut visible: Vec<String> = order
            .into_iter()
            .filter(|c| c == "filename" || self.visible_columns.iter().any(|v| v == c))
            .collect();
        if visible.is_empty() {
            visible.push("filename".into());
        }
        visible
    }

    pub fn is_column_visible(&self, key: &str) -> bool {
        key == "filename" || self.visible_columns.iter().any(|v| v == key)
    }

    pub fn toggle_column_visibility(&mut self, key: &str) {
        if key == "filename" || !ALL_TABLE_COLUMNS.contains(&key) {
            return;
        }
        if let Some(pos) = self.visible_columns.iter().position(|c| c == key) {
            self.visible_columns.remove(pos);
        } else {
            self.visible_columns.push(key.to_string());
        }
    }

    pub fn column_width(&self, key: &str) -> u32 {
        self.column_widths
            .get(key)
            .copied()
            .unwrap_or_else(|| default_column_width(key))
            .clamp(MIN_COLUMN_WIDTH, MAX_COLUMN_WIDTH)
    }

    pub fn set_column_width(&mut self, key: &str, width: u32) {
        if ALL_TABLE_COLUMNS.contains(&key) {
            self.column_widths
                .insert(key.to_string(), width.clamp(MIN_COLUMN_WIDTH, MAX_COLUMN_WIDTH));
        }
    }

    pub fn adjust_column_width(&mut self, key: &str, delta: i32) {
        let cur = self.column_width(key) as i32;
        let next = (cur + delta).clamp(MIN_COLUMN_WIDTH as i32, MAX_COLUMN_WIDTH as i32) as u32;
        self.set_column_width(key, next);
    }

    pub fn move_column(&mut self, key: &str, delta: isize) {
        self.column_order = self.normalized_column_order();
        move_item_by_delta(&mut self.column_order, key, delta);
    }

    pub fn reorder_column(&mut self, from_key: &str, to_key: &str) {
        self.column_order = self.normalized_column_order();
        move_item_to_target(&mut self.column_order, from_key, to_key);
    }

    pub fn reset_table_columns(&mut self) {
        self.column_order = default_column_order();
        self.visible_columns = default_visible_columns();
        self.column_widths.clear();
    }

    /// Return all 9 toolbar keys in persisted order (migrating legacy keys if present).
    pub fn normalized_toolbar_order(&self) -> Vec<String> {
        let mut out = Vec::with_capacity(ALL_TOOLBAR_ITEMS.len());
        for raw in &self.toolbar_order {
            if let Some(canon) = normalize_toolbar_key(raw) {
                if !out.iter().any(|k| k == canon) {
                    out.push(canon.to_string());
                }
            }
        }
        for &item in ALL_TOOLBAR_ITEMS {
            if !out.iter().any(|k| k == item) {
                out.push(item.to_string());
            }
        }
        out
    }

    /// Return visible toolbar keys in `toolbar_order` order.
    pub fn ordered_visible_toolbar_items(&self) -> Vec<String> {
        let enabled: Vec<&'static str> = self
            .toolbar_items
            .iter()
            .filter_map(|raw| normalize_toolbar_key(raw))
            .collect();
        self.normalized_toolbar_order()
            .into_iter()
            .filter(|k| enabled.iter().any(|e| *e == k.as_str()))
            .collect()
    }

    pub fn is_toolbar_item_visible(&self, key: &str) -> bool {
        let Some(canon) = normalize_toolbar_key(key) else {
            return false;
        };
        self.toolbar_items
            .iter()
            .filter_map(|raw| normalize_toolbar_key(raw))
            .any(|k| k == canon)
    }

    pub fn toggle_toolbar_item(&mut self, key: &str) {
        let Some(canon) = normalize_toolbar_key(key) else {
            return;
        };
        self.toolbar_items = self
            .toolbar_items
            .iter()
            .filter_map(|raw| normalize_toolbar_key(raw).map(String::from))
            .collect();
        if let Some(pos) = self.toolbar_items.iter().position(|k| k == canon) {
            self.toolbar_items.remove(pos);
        } else {
            self.toolbar_items.push(canon.to_string());
        }
    }

    pub fn move_toolbar_item(&mut self, key: &str, delta: isize) {
        self.toolbar_order = self.normalized_toolbar_order();
        if let Some(canon) = normalize_toolbar_key(key) {
            move_item_by_delta(&mut self.toolbar_order, canon, delta);
        }
    }

    pub fn reorder_toolbar_item(&mut self, from_key: &str, to_key: &str) {
        self.toolbar_order = self.normalized_toolbar_order();
        if let (Some(from), Some(to)) = (normalize_toolbar_key(from_key), normalize_toolbar_key(to_key)) {
            move_item_to_target(&mut self.toolbar_order, from, to);
        }
    }

    pub fn reset_toolbar(&mut self) {
        self.toolbar_order = default_toolbar_order();
        self.toolbar_items = default_toolbar_items();
    }
}

fn move_item_by_delta(list: &mut Vec<String>, key: &str, delta: isize) {
    let Some(idx) = list.iter().position(|k| k == key) else {
        return;
    };
    let next = (idx as isize + delta).clamp(0, list.len().saturating_sub(1) as isize) as usize;
    if next != idx {
        let item = list.remove(idx);
        list.insert(next, item);
    }
}

fn move_item_to_target(list: &mut Vec<String>, from_key: &str, to_key: &str) {
    if from_key == to_key {
        return;
    }
    let Some(from_idx) = list.iter().position(|k| k == from_key) else {
        return;
    };
    let Some(to_idx) = list.iter().position(|k| k == to_key) else {
        return;
    };
    let item = list.remove(from_idx);
    list.insert(to_idx, item);
}

pub fn prefs_file_path() -> PathBuf {
    adm_platform::data_dir().join(PREFS_FILENAME)
}

pub fn load_from_path(path: &Path) -> DesktopUiPrefs {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return DesktopUiPrefs::default();
    };
    match serde_json::from_str::<DesktopUiPrefs>(&raw) {
        Ok(prefs) => prefs,
        Err(e) => {
            warn!(path = %path.display(), error = %e, "corrupt desktop UI prefs; falling back to defaults");
            DesktopUiPrefs::default()
        }
    }
}

pub fn save_to_path(path: &Path, prefs: &DesktopUiPrefs) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(prefs)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

pub fn load_prefs() -> DesktopUiPrefs {
    load_from_path(&prefs_file_path())
}

pub fn save_prefs(prefs: &DesktopUiPrefs) {
    let path = prefs_file_path();
    if let Err(e) = save_to_path(&path, prefs) {
        warn!(path = %path.display(), error = %e, "failed to persist desktop UI prefs");
    }
}
