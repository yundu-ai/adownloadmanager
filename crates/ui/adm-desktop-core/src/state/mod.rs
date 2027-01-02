pub mod creator;
pub mod plugins;
mod reducer;
pub mod tasks;
pub mod ui;

#[cfg(test)]
mod tasks_tests;
#[cfg(test)]
mod tests;

use adm_ipc::{
    AppSettings, CategoryRule, DownloadOfferDto, GrabberProjectStatusDto, GrabberTemplateDto,
    HealthDiagnosticsDto, QueueDto, SiteRule, TaskStatusDto,
};
use std::collections::HashMap;

use crate::i18n::Language;
use crate::prefs::DesktopUiPrefs;
use crate::updater::{UpdateCheckOutcome, UpdateCheckStatus};

pub use creator::{CreatorState, PublishDraftSeed, is_video_download_task};
pub use plugins::PluginsUiState;
pub use tasks::{
    SidebarCounts, SortColumn, SortDirection, can_move_task_to_queue, can_move_tasks_to_queue,
    default_main_queue, is_completed_status, is_failed_status, is_live_recording_task,
    is_paused_status, is_queued_status, is_quota_paused_status,
};

pub use ui::*;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ApplyOutcome {
    pub needs_task_list_refresh: bool,
    pub focus_window: bool,
    pub exit_app: bool,
    pub opened_offer_ids: Vec<String>,
    pub resolved_offer_ids: Vec<String>,
    pub started_progress_task_ids: Vec<String>,
    pub completed_task_ids: Vec<String>,
    pub failed_task_ids: Vec<String>,
    pub completed_queue_ids: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct DesktopState {
    pub connection: ConnectionState,
    pub tasks_hydrated: bool,
    pub tasks: HashMap<String, TaskStatusDto>,
    pub task_order: Vec<String>,
    pub selected_ids: Vec<String>,
    pub active_inspector_id: Option<String>,
    pub filter: SidebarFilter,
    pub search_query: String,
    pub sort_column: SortColumn,
    pub sort_direction: SortDirection,
    pub queues: Vec<QueueDto>,
    pub quota: Option<QuotaStatusState>,
    pub power_countdown: Option<PowerCountdownState>,
    pub categories: Vec<CategoryRule>,
    pub settings: AppSettings,
    pub site_rules: Vec<SiteRule>,
    pub site_rules_version: u64,
    pub resolved_proxy: String,
    pub diagnostics: Option<HealthDiagnosticsDto>,
    pub grabber_projects: Vec<GrabberProjectStatusDto>,
    pub grabber_templates: Vec<GrabberTemplateDto>,
    pub pending_offers: Vec<DownloadOfferDto>,
    pub pending_duplicates: Vec<DuplicateUrlPending>,
    pub plugins: PluginsUiState,
    pub creator: CreatorState,
    pub update_status: UpdateCheckStatus,
    pub update_banner_dismissed: bool,
    pub ui: UiState,
    pub prefs: DesktopUiPrefs,
}

impl Default for DesktopState {
    fn default() -> Self {
        Self::from_prefs(DesktopUiPrefs::default(), adm_platform::is_portable_mode())
    }
}

impl DesktopState {
    pub fn from_prefs(prefs: DesktopUiPrefs, portable_mode: bool) -> Self {
        let ui = UiState {
            sidebar_collapsed: prefs.sidebar_collapsed,
            active_view: ActiveView::Tasks,
            task_view_mode: prefs.task_view_mode,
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
            theme: prefs.theme,
            preset: prefs.preset,
            density: prefs.density,
            accent_color: prefs.accent_color.clone(),
            font_family: prefs.font_family.clone(),
            font_size: prefs.font_size.clamp(11, 18),
            reduced_motion: prefs.reduced_motion,
            language: Language::from_code(&prefs.language),
            focus_requested_seq: 0,
            exit_requested: false,
            transient_notice: None,
        };
        let mut settings = AppSettings::default();
        settings.language = ui.language.code().to_string();
        settings.ui_preferences.theme = ui.theme.as_str().to_string();
        settings.ui_preferences.preset = ui.preset.as_str().to_string();
        settings.ui_preferences.accent_color = ui.accent_color.clone();
        settings.ui_preferences.density = ui.density.as_str().to_string();
        settings.ui_preferences.font_family = ui.font_family.clone();
        settings.ui_preferences.font_size = ui.font_size;
        settings.ui_preferences.reduced_motion = ui.reduced_motion;

        Self {
            connection: ConnectionState {
                portable_mode,
                ..ConnectionState::default()
            },
            tasks_hydrated: false,
            tasks: HashMap::new(),
            task_order: Vec::new(),
            selected_ids: Vec::new(),
            active_inspector_id: None,
            filter: SidebarFilter::All,
            search_query: String::new(),
            sort_column: SortColumn::CreatedAt,
            sort_direction: SortDirection::Desc,
            queues: vec![default_main_queue()],
            quota: None,
            power_countdown: None,
            categories: Vec::new(),
            settings,
            site_rules: Vec::new(),
            site_rules_version: 0,
            resolved_proxy: String::new(),
            diagnostics: None,
            grabber_projects: Vec::new(),
            grabber_templates: Vec::new(),
            pending_offers: Vec::new(),
            pending_duplicates: Vec::new(),
            plugins: PluginsUiState::default(),
            creator: CreatorState::default(),
            update_status: UpdateCheckStatus::Idle,
            update_banner_dismissed: false,
            ui,
            prefs,
        }
    }

    /// Record a completed Quick Update check into state + prefs, optionally opening the modal.
    pub fn record_update_outcome(
        &mut self,
        outcome: UpdateCheckOutcome,
        open_modal_if_available: bool,
    ) -> DesktopUiPrefs {
        match outcome {
            UpdateCheckOutcome::UpToDate {
                latest_version,
                checked_at_unix,
                ..
            } => {
                self.prefs.last_update_check_unix = Some(checked_at_unix);
                self.update_status = UpdateCheckStatus::UpToDate {
                    latest_version,
                    checked_at_unix,
                };
            }
            UpdateCheckOutcome::UpdateAvailable {
                info,
                checked_at_unix,
            } => {
                self.prefs.last_update_check_unix = Some(checked_at_unix);
                self.update_status = UpdateCheckStatus::Available(info);
                self.update_banner_dismissed = false;
                if open_modal_if_available {
                    self.ui.active_dialog = Some(ActiveDialog::UpdateAvailable);
                }
            }
        }
        self.sync_prefs_from_ui()
    }

    pub fn sync_prefs_from_ui(&mut self) -> DesktopUiPrefs {
        self.prefs.theme = self.ui.theme;
        self.prefs.preset = self.ui.preset;
        self.prefs.density = self.ui.density;
        self.prefs.accent_color = self.ui.accent_color.clone();
        self.prefs.font_family = self.ui.font_family.clone();
        self.prefs.font_size = self.ui.font_size.clamp(11, 18);
        self.prefs.reduced_motion = self.ui.reduced_motion;
        self.prefs.language = self.ui.language.code().to_string();
        self.prefs.sidebar_collapsed = self.ui.sidebar_collapsed;
        self.prefs.task_view_mode = self.ui.task_view_mode;
        self.prefs.clone()
    }

    pub fn set_connection_status(&mut self, status: ConnectionStatus) {
        self.connection.status = status;
    }

    pub fn open_dialog(&mut self, dialog: ActiveDialog) {
        self.ui.active_dialog = Some(dialog);
    }

    pub fn open_scheduler_tab(&mut self, tab: SchedulerTab) {
        self.ui.active_view = ActiveView::Scheduler;
        self.ui.scheduler_tab = tab;
    }

    pub fn open_grabber_new(&mut self) {
        self.ui.active_view = ActiveView::Grabber;
        self.ui.grabber_project_id = None;
        self.ui.grabber_mode = GrabberMode::Wizard;
        self.ui.grabber_step = 1;
    }

    pub fn open_grabber_project(
        &mut self,
        project_id: impl Into<String>,
        mode: GrabberMode,
        step: u8,
    ) {
        self.ui.active_view = ActiveView::Grabber;
        self.ui.grabber_project_id = Some(project_id.into());
        self.ui.grabber_mode = mode;
        self.ui.grabber_step = step.clamp(1, 4);
    }

    pub fn close_dialog(&mut self) {
        self.ui.active_dialog = None;
    }

    /// Emit a clean request to open an independent progress window for `task_id` (wired in Ticket 15).
    pub fn request_progress_window(&mut self, task_id: impl Into<String>) {
        let tid = task_id.into();
        if self.tasks.contains_key(&tid) {
            self.active_inspector_id = Some(tid.clone());
            self.ui.pending_progress_window_task_id = Some(tid);
        }
    }
}

#[cfg(test)]
mod reducer_tests;
