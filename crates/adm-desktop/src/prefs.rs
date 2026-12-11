use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tracing::warn;

const PREFS_FILENAME: &str = "desktop_ui_prefs.json";
const MAX_URL_HISTORY: usize = 50;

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

pub fn default_visible_columns() -> Vec<String> {
    vec![
        "filename".into(),
        "status".into(),
        "progress".into(),
        "size".into(),
        "speed".into(),
        "eta".into(),
        "queue".into(),
        "category".into(),
    ]
}

pub fn default_toolbar_items() -> Vec<String> {
    vec![
        "new_download".into(),
        "new_stream".into(),
        "batch_io".into(),
        "site_grabber".into(),
    ]
}

fn default_show_complete_window() -> bool {
    true
}

fn default_language() -> String {
    "zh-CN".to_string()
}

/// Persistent client-local UI preferences stored at `<data_dir>/desktop_ui_prefs.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DesktopUiPrefs {
    pub theme: ThemeMode,
    pub preset: VisualPreset,
    pub density: DensityMode,
    pub accent_color: String,
    pub reduced_motion: bool,
    #[serde(default = "default_language")]
    pub language: String,
    pub sidebar_collapsed: bool,
    #[serde(default = "default_visible_columns")]
    pub visible_columns: Vec<String>,
    pub column_widths: HashMap<String, u32>,
    #[serde(default = "default_toolbar_items")]
    pub toolbar_items: Vec<String>,
    pub url_history: Vec<String>,
    #[serde(default = "default_show_complete_window")]
    pub show_complete_window: bool,
}

impl Default for DesktopUiPrefs {
    fn default() -> Self {
        Self {
            theme: ThemeMode::System,
            preset: VisualPreset::Modern,
            density: DensityMode::Comfortable,
            accent_color: String::new(),
            reduced_motion: false,
            language: default_language(),
            sidebar_collapsed: false,
            visible_columns: default_visible_columns(),
            column_widths: HashMap::new(),
            toolbar_items: default_toolbar_items(),
            url_history: Vec::new(),
            show_complete_window: true,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_ui_prefs_to_disk_and_handles_corrupt_json() {
        let dir = std::env::temp_dir().join(format!("adm_prefs_test_{}", uuid::Uuid::new_v4()));
        let path = dir.join(PREFS_FILENAME);

        // Missing file -> defaults
        let initial = load_from_path(&path);
        assert_eq!(initial, DesktopUiPrefs::default());

        // Modify & persist
        let mut custom = DesktopUiPrefs::default();
        custom.theme = ThemeMode::Dark;
        custom.preset = VisualPreset::HighContrast;
        custom.density = DensityMode::Compact;
        custom.sidebar_collapsed = true;
        custom.reduced_motion = true;
        custom.language = "en".into();
        custom.show_complete_window = false;
        custom.column_widths.insert("filename".into(), 320);
        custom.push_url_history("https://example.com/a.zip");
        custom.push_url_history("https://example.com/b.iso");
        custom.push_url_history("https://example.com/a.zip");

        save_to_path(&path, &custom).unwrap();
        let reloaded = load_from_path(&path);
        assert_eq!(reloaded, custom);
        assert_eq!(
            reloaded.url_history,
            vec![
                "https://example.com/a.zip".to_string(),
                "https://example.com/b.iso".to_string(),
            ]
        );

        // Corrupt JSON -> safe default fallback
        std::fs::write(&path, "{ invalid json").unwrap();
        assert_eq!(load_from_path(&path), DesktopUiPrefs::default());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn theme_cycles_system_light_dark() {
        assert_eq!(ThemeMode::System.cycle(), ThemeMode::Light);
        assert_eq!(ThemeMode::Light.cycle(), ThemeMode::Dark);
        assert_eq!(ThemeMode::Dark.cycle(), ThemeMode::System);
    }
}
