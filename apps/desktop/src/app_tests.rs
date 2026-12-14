use super::app::{IpcHandle, ShellRoot};
use crate::i18n::Language;
use crate::prefs::{DensityMode, DesktopUiPrefs, TaskViewMode, ThemeMode, VisualPreset};
use crate::state::{ActiveView, ConnectionStatus, DesktopState};
use dioxus::prelude::*;
use adm_ipc::{
    CategoryRule, MessageBody, QueueCompletionAction, QueueDto, QueueScheduleDto, QueueType,
    TaskStatusDto,
};
use std::collections::HashMap;

#[derive(Clone)]
struct InitialState(DesktopState);

impl PartialEq for InitialState {
    fn eq(&self, _other: &Self) -> bool {
        false
    }
}

#[component]
fn SsrHarness(initial: InitialState) -> Element {
    let state = use_signal(move || initial.0.clone());
    rsx! {
        ShellRoot { state, ipc: IpcHandle::noop() }
    }
}

fn render_state_html(state: DesktopState) -> String {
    dioxus_ssr::render_element(rsx! {
        SsrHarness { initial: InitialState(state) }
    })
}

fn populated_state(lang: Language) -> DesktopState {
    let mut prefs = DesktopUiPrefs::default();
    prefs.language = lang.code().to_string();
    let mut state = DesktopState::from_prefs(prefs, true);
    state.set_connection_status(ConnectionStatus::Connected);

    state.apply_message(MessageBody::CategoryList {
        categories: vec![CategoryRule {
            id: "video".into(),
            name: "Video".into(),
            extensions: vec!["mp4".into()],
            domain_patterns: vec![],
            save_dir: "/tmp/Video".into(),
            sort_order: 1,
        }],
    });

    state.apply_message(MessageBody::QueueList {
        queues: vec![
            QueueDto {
                queue_id: "main".into(),
                name: "Main Queue".into(),
                queue_type: QueueType::Download,
                max_concurrent: 4,
                running: true,
                sync_interval_mins: 60,
                retry_interval_secs: 30,
                max_retries: 5,
                schedule: QueueScheduleDto::default(),
                completion_action: QueueCompletionAction::None,
                completion_command: None,
                force_shutdown: false,
            },
            QueueDto {
                queue_id: "sync-docs".into(),
                name: "Docs Sync".into(),
                queue_type: QueueType::Sync,
                max_concurrent: 2,
                running: false,
                sync_interval_mins: 30,
                retry_interval_secs: 30,
                max_retries: 5,
                schedule: QueueScheduleDto {
                    start_enabled: true,
                    start_time: "02:30".into(),
                    ..Default::default()
                },
                completion_action: QueueCompletionAction::None,
                completion_command: None,
                force_shutdown: false,
            },
        ],
    });

    state.apply_message(MessageBody::QuotaStatus {
        enabled: true,
        used_bytes: 450 * 1024 * 1024,
        limit_bytes: 500 * 1024 * 1024,
        remaining_bytes: 50 * 1024 * 1024,
        window_secs: 3600,
        reset_in_secs: 900,
        quota_paused_task_ids: vec!["t-paused".into()],
    });

    state.apply_message(MessageBody::TaskList {
        tasks: vec![
            TaskStatusDto {
                task_id: "t-active".into(),
                url: "https://releases.ubuntu.com/ubuntu-24.04.iso".into(),
                filename: "ubuntu-24.04.iso".into(),
                output_path: "/tmp/ubuntu-24.04.iso".into(),
                category: "Video".into(),
                queue_id: "main".into(),
                queue_order: 0,
                task_kind: "file".into(),
                downloaded_bytes: 500 * 1024 * 1024,
                total_bytes: Some(1000 * 1024 * 1024),
                speed_bps: 10 * 1024 * 1024,
                active_workers: 8,
                total_splits: 8,
                status: "downloading".into(),
                speed_limit_bps: None,
                completion_action: Default::default(),
                created_at: 100,
                last_attempt_at: None,
                retry_count: 0,
                ignore_quota: false,
                force_sync_without_validator: false,
                is_live_recording: false,
                recorded_duration_secs: 0,
                server_last_modified: None,
                referer: None,
                description: None,
                expected_checksum: None,
                actual_checksum: None,
                checksum_status: None,
                post_process_result: None,
                awaiting_address_refresh: false,
                headers: HashMap::new(),
                segments: vec![],
                protocol_label: None,
                probe_summary: None,
                trace_logs: vec![],
            },
            TaskStatusDto {
                task_id: "t-paused".into(),
                url: "https://mirror.example.org/archive.tar.xz".into(),
                filename: "archive.tar.xz".into(),
                output_path: "/tmp/archive.tar.xz".into(),
                category: "Compressed".into(),
                queue_id: "sync-docs".into(),
                queue_order: 1,
                task_kind: "file".into(),
                downloaded_bytes: 128 * 1024 * 1024,
                total_bytes: Some(512 * 1024 * 1024),
                speed_bps: 0,
                active_workers: 0,
                total_splits: 4,
                status: "quota_paused".into(),
                speed_limit_bps: None,
                completion_action: Default::default(),
                created_at: 90,
                last_attempt_at: None,
                retry_count: 0,
                ignore_quota: false,
                force_sync_without_validator: false,
                is_live_recording: false,
                recorded_duration_secs: 0,
                server_last_modified: None,
                referer: None,
                description: None,
                expected_checksum: None,
                actual_checksum: None,
                checksum_status: None,
                post_process_result: None,
                awaiting_address_refresh: false,
                headers: HashMap::new(),
                segments: vec![],
                protocol_label: None,
                probe_summary: None,
                trace_logs: vec![],
            },
        ],
    });

    state
}

#[test]
fn ssr_renders_three_pane_shell_tokens_quota_gauge_queues_and_task_rows() {
    let mut state = populated_state(Language::ZhCn);
    // Default view renders official Forest & Pale-Lime Workbench panel
    let wb_html = render_state_html(state.clone());
    assert!(wb_html.contains("oklch(0.91 0.135 128)"));
    assert!(wb_html.contains(r#"data-testid="adm-workbench-stage""#));
    assert!(wb_html.contains(r#"data-testid="wb-queue-column""#));
    assert!(wb_html.contains(r#"data-testid="wb-segment-strip""#));
    assert!(wb_html.contains(r#"data-testid="wb-trace-terminal""#));
    assert!(wb_html.contains(r#"data-testid="btn-toggle-task-view""#));

    // Switching to 13-column Table view keeps legacy task-table zero-regression
    state.ui.task_view_mode = TaskViewMode::Table;
    let html = render_state_html(state);

    // Embedded b38CxuajQ light tokens present
    assert!(html.contains("oklch(0.527 0.154 150.069)"));
    assert!(html.contains("--radius: 0.45rem"));

    // Core landmarks present
    assert!(html.contains(r#"data-testid="adm-shell""#));
    assert!(html.contains(r#"data-testid="top-bar""#));
    assert!(html.contains(r#"data-testid="sidebar""#));
    assert!(html.contains(r#"data-testid="quota-mini-gauge""#));
    assert!(html.contains(r#"data-testid="quota-paused-pill""#));
    assert!(html.contains(r#"data-testid="task-table""#));

    // Distinct Download Queue vs Sync Queue markers
    assert!(html.contains(r#"data-queue-type="download""#));
    assert!(html.contains(r#"data-queue-type="sync""#));
    assert!(html.contains("Main Queue"));
    assert!(html.contains("Docs Sync"));

    // Task rows & zh-CN localization
    assert!(html.contains("ubuntu-24.04.iso"));
    assert!(html.contains("archive.tar.xz"));
    assert!(html.contains("新建下载"));
    assert!(html.contains("流量配额"));
    assert!(html.contains("配额暂停"));
    assert!(html.contains("便携模式"));
}

#[test]
fn ssr_renders_english_localization_and_theme_preset_density_attributes() {
    let mut state = populated_state(Language::En);
    state.ui.theme = ThemeMode::Dark;
    state.ui.preset = VisualPreset::HighContrast;
    state.ui.density = DensityMode::Compact;
    state.ui.reduced_motion = true;

    let html = render_state_html(state);

    assert!(html.contains(r#"class="adm-shell dark""#));
    assert!(html.contains(r#"data-theme="dark""#));
    assert!(html.contains(r#"data-preset="high_contrast""#));
    assert!(html.contains(r#"data-density="compact""#));
    assert!(html.contains(r#"data-reduced-motion="true""#));
    assert!(html.contains(r#"data-lang="en""#));

    assert!(html.contains("New Download"));
    assert!(html.contains("Download Quota"));
    assert!(html.contains("QuotaPaused"));
    assert!(html.contains("Site Grabber"));
}

#[test]
fn ssr_renders_light_mode_and_actionable_empty_state() {
    let mut state = DesktopState::default();
    state.ui.theme = ThemeMode::Light;
    state.ui.preset = VisualPreset::Classic;
    state.ui.density = DensityMode::Spacious;
    state.ui.task_view_mode = TaskViewMode::Table;

    let html = render_state_html(state);

    assert!(html.contains(r#"data-theme="light""#));
    assert!(html.contains(r#"data-preset="classic""#));
    assert!(html.contains(r#"data-density="spacious""#));
    assert!(html.contains(r#"data-testid="task-empty-state""#));
    assert!(html.contains("下载列表为空"));
}

#[test]
fn ssr_renders_secondary_views_and_collapsed_sidebar() {
    let mut state = populated_state(Language::En);
    state.ui.sidebar_collapsed = true;
    state.ui.active_view = ActiveView::Scheduler;
    let sched_html = render_state_html(state.clone());
    assert!(sched_html.contains("adm-sidebar is-collapsed"));
    assert!(sched_html.contains(r#"data-testid="view-scheduler""#));

    state.ui.active_view = ActiveView::Grabber;
    let grab_html = render_state_html(state.clone());
    assert!(grab_html.contains(r#"data-testid="view-grabber""#));

    state.ui.active_view = ActiveView::Settings;
    let settings_html = render_state_html(state);
    assert!(settings_html.contains(r#"data-testid="view-settings""#));
}
