use adm_ipc::QueueCompletionAction;

use crate::i18n::Language;
use crate::prefs::{DensityMode, TaskViewMode, ThemeMode, VisualPreset};
use crate::state::PublishDraftSeed;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ConnectionStatus {
    #[default]
    Connecting,
    Connected,
    Reconnecting,
    Error(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionState {
    pub status: ConnectionStatus,
    pub daemon_version: String,
    pub portable_mode: bool,
    pub ws_url: String,
}

impl Default for ConnectionState {
    fn default() -> Self {
        Self {
            status: ConnectionStatus::Connecting,
            daemon_version: String::new(),
            portable_mode: adm_platform::is_portable_mode(),
            ws_url: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActiveView {
    #[default]
    Tasks,
    Scheduler,
    Grabber,
    Publish,
    Accounts,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    General,
    Categories,
    Capture,
    Plugins,
    Subtitles,
    ExternalTools,
    Download,
    Sounds,
    Connection,
    Proxy,
    SiteLogins,
    Diagnostics,
}

impl SettingsTab {
    pub const ALL: &'static [Self] = &[
        Self::General,
        Self::Categories,
        Self::Capture,
        Self::Plugins,
        Self::Subtitles,
        Self::ExternalTools,
        Self::Download,
        Self::Sounds,
        Self::Connection,
        Self::Proxy,
        Self::SiteLogins,
        Self::Diagnostics,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::Categories => "categories",
            Self::Capture => "capture",
            Self::Plugins => "plugins",
            Self::Subtitles => "subtitles",
            Self::ExternalTools => "external_tools",
            Self::Download => "download",
            Self::Sounds => "sounds",
            Self::Connection => "connection",
            Self::Proxy => "proxy",
            Self::SiteLogins => "site_logins",
            Self::Diagnostics => "diagnostics",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SchedulerTab {
    #[default]
    Schedule,
    Files,
    Quota,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GrabberMode {
    #[default]
    Wizard,
    Results,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GrabberResultView {
    #[default]
    Tree,
    Flat,
    Thumbnails,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BatchIoTab {
    #[default]
    Pattern,
    Import,
    Export,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum SidebarFilter {
    #[default]
    All,
    Active,
    Queued,
    Completed,
    Paused,
    Category(String),
    Queue(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuotaStatusState {
    pub enabled: bool,
    pub used_bytes: u64,
    pub limit_bytes: u64,
    pub remaining_bytes: u64,
    pub window_secs: u64,
    pub reset_in_secs: u64,
    pub quota_paused_task_ids: Vec<String>,
}

impl QuotaStatusState {
    pub fn usage_ratio(&self) -> f64 {
        if !self.enabled || self.limit_bytes == 0 {
            return 0.0;
        }
        (self.used_bytes as f64 / self.limit_bytes as f64).clamp(0.0, 1.0)
    }

    pub fn has_paused_tasks(&self) -> bool {
        !self.quota_paused_task_ids.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PowerCountdownState {
    pub countdown_id: String,
    pub source: String,
    pub action: QueueCompletionAction,
    pub remaining_secs: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateUrlPending {
    pub pending_id: String,
    pub url: String,
    pub existing_task_id: String,
    pub existing_filename: String,
    pub existing_status: String,
    pub existing_output_path: String,
    pub suggested_filename: String,
    pub browser_download_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveDialog {
    AddDownload { initial_url: Option<String> },
    AddMedia { initial_url: Option<String> },
    TaskProperties { task_id: String },
    ClipboardImport,
    BatchIo { initial_tab: BatchIoTab },
    BatchSaveDir { task_ids: Vec<String> },
    DeleteTasks { task_ids: Vec<String> },
    PublishDraft(PublishDraftSeed),
    UpdateAvailable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiState {
    pub sidebar_collapsed: bool,
    pub active_view: ActiveView,
    pub task_view_mode: TaskViewMode,
    pub active_settings_tab: SettingsTab,
    pub scheduler_tab: SchedulerTab,
    pub selected_scheduler_queue_id: Option<String>,
    pub grabber_project_id: Option<String>,
    pub grabber_mode: GrabberMode,
    pub grabber_step: u8,
    pub grabber_result_view: GrabberResultView,
    pub dragging_task_ids: Vec<String>,
    pub drag_over_queue_id: Option<String>,
    pub active_dialog: Option<ActiveDialog>,
    pub pending_progress_window_task_id: Option<String>,
    pub pending_offer_window_id: Option<String>,
    pub theme: ThemeMode,
    pub preset: VisualPreset,
    pub density: DensityMode,
    pub accent_color: String,
    pub font_family: String,
    pub font_size: u16,
    pub reduced_motion: bool,
    pub language: Language,
    pub focus_requested_seq: u64,
    pub exit_requested: bool,
    pub transient_notice: Option<String>,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            sidebar_collapsed: false,
            active_view: ActiveView::Tasks,
            task_view_mode: TaskViewMode::Workbench,
            active_settings_tab: SettingsTab::General,
            scheduler_tab: SchedulerTab::Schedule,
            selected_scheduler_queue_id: None,
            grabber_project_id: None,
            grabber_mode: GrabberMode::Wizard,
            grabber_step: 1,
            grabber_result_view: GrabberResultView::Tree,
            dragging_task_ids: Vec::new(),
            drag_over_queue_id: None,
            active_dialog: None,
            pending_progress_window_task_id: None,
            pending_offer_window_id: None,
            theme: ThemeMode::System,
            preset: VisualPreset::Modern,
            density: DensityMode::Comfortable,
            accent_color: String::new(),
            font_family: String::new(),
            font_size: 13,
            reduced_motion: false,
            language: Language::ZhCn,
            focus_requested_seq: 0,
            exit_requested: false,
            transient_notice: None,
        }
    }
}
