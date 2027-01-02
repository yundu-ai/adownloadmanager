pub mod batch_io;
pub mod creator;
mod en;
pub mod grabber;
pub mod plugins;
pub mod scheduler;
pub mod settings;
pub mod task_ui;
pub mod windows;
mod zh_cn;

pub use batch_io::BatchIoStrings;
pub use creator::CreatorStrings;
pub use grabber::GrabberStrings;
pub use plugins::PluginsStrings;
pub use scheduler::SchedulerStrings;
use serde::{Deserialize, Serialize};
pub use settings::SettingsStrings;
pub use task_ui::{ContextMenuStrings, DialogStrings, InspectorStrings};
pub use windows::WindowStrings;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Language {
    #[default]
    ZhCn,
    En,
}

impl Language {
    pub fn from_code(code: &str) -> Self {
        let lower = code.trim().to_ascii_lowercase();
        if lower == "en" || lower.starts_with("en-") || lower.starts_with("en_") {
            Self::En
        } else {
            Self::ZhCn
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::ZhCn => "zh-CN",
            Self::En => "en",
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::ZhCn => Self::En,
            Self::En => Self::ZhCn,
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::ZhCn => "中文",
            Self::En => "EN",
        }
    }
}

pub struct Strings {
    pub app_name: &'static str,
    pub app_subtitle: &'static str,
    pub common: CommonStrings,
    pub sidebar: SidebarStrings,
    pub top_bar: TopBarStrings,
    pub table: TableStrings,
    pub status: StatusStrings,
    pub tray: TrayStrings,
    pub views: ViewStrings,
    pub context_menu: &'static ContextMenuStrings,
    pub inspector: &'static InspectorStrings,
    pub dialogs: &'static DialogStrings,
    pub windows: &'static WindowStrings,
    pub scheduler: &'static SchedulerStrings,
    pub grabber: &'static GrabberStrings,
    pub batch_io: &'static BatchIoStrings,
    pub settings: &'static SettingsStrings,
    pub plugins: &'static PluginsStrings,
    pub creator: &'static CreatorStrings,
}

pub struct CommonStrings {
    pub connected: &'static str,
    pub connecting: &'static str,
    pub reconnecting: &'static str,
    pub disconnected: &'static str,
    pub portable_badge: &'static str,
    pub unlimited: &'static str,
    pub tasks_unit: &'static str,
    pub active_unit: &'static str,
    pub scheduled_tag: &'static str,
}

pub struct SidebarStrings {
    pub section_status: &'static str,
    pub section_categories: &'static str,
    pub section_queues: &'static str,
    pub section_tools: &'static str,
    pub filter_all: &'static str,
    pub filter_active: &'static str,
    pub filter_queued: &'static str,
    pub filter_completed: &'static str,
    pub filter_paused: &'static str,
    pub queue_download_badge: &'static str,
    pub queue_sync_badge: &'static str,
    pub queue_start: &'static str,
    pub queue_stop: &'static str,
    pub nav_scheduler: &'static str,
    pub nav_grabber: &'static str,
    pub nav_publish: &'static str,
    pub nav_accounts: &'static str,
    pub nav_settings: &'static str,
    pub quota_title: &'static str,
    pub quota_disabled: &'static str,
    pub quota_paused_pill: &'static str,
    pub quota_reset_prefix: &'static str,
    pub empty_categories: &'static str,
}

pub struct TopBarStrings {
    pub toggle_sidebar: &'static str,
    pub new_download: &'static str,
    pub new_stream: &'static str,
    pub batch_io: &'static str,
    pub batch_pattern: &'static str,
    pub site_grabber: &'static str,
    pub resume_selected: &'static str,
    pub pause_selected: &'static str,
    pub stop_all: &'static str,
    pub clear_completed: &'static str,
    pub delete_selected: &'static str,
    pub customize_toolbar: &'static str,
    pub reset_defaults: &'static str,
    pub search_placeholder: &'static str,
    pub clear_search: &'static str,
    pub limiter_on: &'static str,
    pub limiter_off: &'static str,
    pub quota_pill_active: &'static str,
    pub theme_system: &'static str,
    pub theme_light: &'static str,
    pub theme_dark: &'static str,
    pub switch_language: &'static str,
    pub pending_offers_prefix: &'static str,
}

pub struct TableStrings {
    pub col_filename: &'static str,
    pub col_status: &'static str,
    pub col_progress: &'static str,
    pub col_size: &'static str,
    pub col_speed: &'static str,
    pub col_eta: &'static str,
    pub col_queue: &'static str,
    pub col_category: &'static str,
    pub col_created_at: &'static str,
    pub col_last_attempt_at: &'static str,
    pub col_save_path: &'static str,
    pub col_referer: &'static str,
    pub col_description: &'static str,
    pub customize_columns: &'static str,
    pub reset_columns: &'static str,
    pub width_narrow: &'static str,
    pub width_wide: &'static str,
    pub move_up: &'static str,
    pub move_down: &'static str,
    pub awaiting_refresh_badge: &'static str,
    pub empty_title: &'static str,
    pub empty_subtitle: &'static str,
    pub empty_filtered_title: &'static str,
    pub empty_filtered_subtitle: &'static str,
    pub empty_action_new: &'static str,
    pub empty_action_reset: &'static str,
    pub selected_prefix: &'static str,
    pub live_badge: &'static str,
}

pub struct StatusStrings {
    pub downloading: &'static str,
    pub probing: &'static str,
    pub recording: &'static str,
    pub remuxing: &'static str,
    pub queued: &'static str,
    pub paused: &'static str,
    pub quota_paused: &'static str,
    pub completed: &'static str,
    pub failed: &'static str,
    pub conflict: &'static str,
    pub skipped: &'static str,
}

pub struct TrayStrings {
    pub toggle_window: &'static str,
    pub new_download: &'static str,
    pub toggle_limiter: &'static str,
    pub limiter_enabled_suffix: &'static str,
    pub toggle_clipboard: &'static str,
    pub toggle_drop_target: &'static str,
    pub stop_all: &'static str,
    pub quit: &'static str,
    pub total_speed_prefix: &'static str,
}

pub struct ViewStrings {
    pub scheduler_title: &'static str,
    pub scheduler_desc: &'static str,
    pub grabber_title: &'static str,
    pub grabber_desc: &'static str,
    pub settings_title: &'static str,
    pub settings_desc: &'static str,
    pub back_to_tasks: &'static str,
    pub preset_label: &'static str,
    pub preset_modern: &'static str,
    pub preset_classic: &'static str,
    pub preset_high_contrast: &'static str,
    pub density_label: &'static str,
    pub density_compact: &'static str,
    pub density_comfortable: &'static str,
    pub density_spacious: &'static str,
    pub reduced_motion_label: &'static str,
    pub daemon_info_label: &'static str,
    pub proxy_info_label: &'static str,
    pub download_dir_label: &'static str,
    pub templates_count_label: &'static str,
    pub projects_count_label: &'static str,
}

pub fn tr(lang: Language) -> &'static Strings {
    match lang {
        Language::ZhCn => &zh_cn::ZH_CN,
        Language::En => &en::EN,
    }
}

pub fn localize_status<'a>(lang: Language, raw_status: &'a str) -> &'a str {
    let s = &tr(lang).status;
    let lower = raw_status.to_ascii_lowercase();
    if lower == "quota_paused" || lower == "quota paused" {
        s.quota_paused
    } else if lower.starts_with("downloading") || lower == "active" {
        s.downloading
    } else if lower.starts_with("probing") || lower == "fetching manifest" {
        s.probing
    } else if lower.starts_with("recording") {
        s.recording
    } else if lower == "remuxing" {
        s.remuxing
    } else if lower.starts_with("queued") {
        s.queued
    } else if lower.starts_with("paused") {
        s.paused
    } else if lower.starts_with("completed") {
        s.completed
    } else if lower.starts_with("failed") || lower.starts_with("error") {
        s.failed
    } else if lower == "conflict" {
        s.conflict
    } else if lower == "skipped" {
        s.skipped
    } else {
        raw_status
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_language_codes_and_toggles() {
        assert_eq!(Language::from_code("zh-CN"), Language::ZhCn);
        assert_eq!(Language::from_code("zh_CN"), Language::ZhCn);
        assert_eq!(Language::from_code("en"), Language::En);
        assert_eq!(Language::from_code("en-US"), Language::En);
        assert_eq!(Language::from_code("unknown"), Language::ZhCn);
        assert_eq!(Language::ZhCn.toggle(), Language::En);
        assert_eq!(Language::En.toggle(), Language::ZhCn);
    }

    #[test]
    fn bilingual_dictionaries_are_populated_and_distinct() {
        let zh = tr(Language::ZhCn);
        let en = tr(Language::En);
        assert_ne!(zh.top_bar.new_download, en.top_bar.new_download);
        assert_ne!(zh.sidebar.filter_all, en.sidebar.filter_all);
        assert_ne!(zh.sidebar.quota_title, en.sidebar.quota_title);
        assert_eq!(
            localize_status(Language::ZhCn, "quota_paused"),
            zh.status.quota_paused
        );
        assert_eq!(
            localize_status(Language::En, "completed"),
            en.status.completed
        );
    }
}
