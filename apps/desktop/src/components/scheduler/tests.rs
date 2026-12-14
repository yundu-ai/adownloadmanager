use adm_ipc::{
    HealthDiagnosticsDto, MessageBody, QueueCompletionAction, QueueDto, QueueScheduleDto,
    QueueType, TaskStatusDto,
};
use dioxus::prelude::*;
use std::collections::HashMap;

use super::helpers::{
    evaluate_cross_queue_drop, format_quota_reset_countdown, format_quota_usage_percent,
    format_rejected_drop_notice, is_weekday_enabled, power_action_label, queue_task_counts,
    quota_paused_tasks, quota_usage_pct_u64, reorder_queue_ids, resolve_dragged_task_ids,
    resolve_wake_timer_notice, step_queue_id, tasks_in_queue_ordered, toggle_weekday_bit,
};
use crate::app::{IpcHandle, ShellRoot};
use crate::i18n::Language;
use crate::prefs::DesktopUiPrefs;
use crate::state::{ActiveView, DesktopState, PowerCountdownState, SchedulerTab};

#[derive(Clone)]
struct HarnessState(DesktopState);

impl PartialEq for HarnessState {
    fn eq(&self, _other: &Self) -> bool {
        false
    }
}

#[component]
fn ShellHarness(initial: HarnessState) -> Element {
    let state = use_signal(move || initial.0.clone());
    rsx! {
        ShellRoot { state, ipc: IpcHandle::noop() }
    }
}

fn render_shell(state: DesktopState) -> String {
    dioxus_ssr::render_element(rsx! {
        ShellHarness { initial: HarnessState(state) }
    })
}

fn make_task(id: &str, filename: &str, status: &str, queue_id: &str, order: i64) -> TaskStatusDto {
    TaskStatusDto {
        task_id: id.into(),
        url: format!("https://example.org/{filename}"),
        filename: filename.into(),
        output_path: format!("/tmp/{filename}"),
        category: "General".into(),
        queue_id: queue_id.into(),
        queue_order: order,
        task_kind: "file".into(),
        downloaded_bytes: 500,
        total_bytes: Some(1000),
        speed_bps: if status == "downloading" { 1024 } else { 0 },
        active_workers: if status == "downloading" { 2 } else { 0 },
        total_splits: 2,
        status: status.into(),
        speed_limit_bps: None,
        completion_action: Default::default(),
        created_at: 1_768_516_000 + order,
        last_attempt_at: Some(1_768_516_500),
        retry_count: 0,
        ignore_quota: false,
        force_sync_without_validator: false,
        is_live_recording: false,
        recorded_duration_secs: 0,
        server_last_modified: Some("Wed, 15 Jan 2026 12:00:00 GMT".into()),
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
    }
}

fn make_queue(id: &str, name: &str, queue_type: QueueType) -> QueueDto {
    QueueDto {
        queue_id: id.into(),
        name: name.into(),
        queue_type,
        max_concurrent: 4,
        running: true,
        sync_interval_mins: 60,
        retry_interval_secs: 30,
        max_retries: 5,
        schedule: QueueScheduleDto::default(),
        completion_action: QueueCompletionAction::None,
        completion_command: None,
        force_shutdown: false,
    }
}

fn scheduler_fixture(lang: Language) -> DesktopState {
    let mut prefs = DesktopUiPrefs::default();
    prefs.language = lang.code().to_string();
    let mut st = DesktopState::from_prefs(prefs, false);
    st.settings.download_quota.enabled = true;
    st.settings.download_quota.limit_mb = 500;
    st.settings.download_quota.window_hours = 2;

    let mut main_q = make_queue("main", "Main Queue", QueueType::Download);
    main_q.schedule.start_enabled = true;
    main_q.schedule.start_time = "01:30".into();
    main_q.schedule.start_on_startup = true;
    main_q.completion_action = QueueCompletionAction::Shutdown;
    main_q.completion_command = Some("/usr/local/bin/notify.sh".into());
    main_q.force_shutdown = true;

    let mut sync_q = make_queue("sync-docs", "Docs Sync", QueueType::Sync);
    sync_q.running = false;
    sync_q.sync_interval_mins = 45;
    sync_q.schedule.recurring = false;
    sync_q.schedule.one_time_date = Some("2026-12-25".into());
    sync_q.schedule.wake_from_sleep = true;

    st.apply_message(MessageBody::QueueList {
        queues: vec![main_q, sync_q],
    });

    let mut t_sync_done = make_task("t-sync-done", "handbook.pdf", "completed", "sync-docs", 1);
    t_sync_done.force_sync_without_validator = true;
    st.apply_message(MessageBody::TaskList {
        tasks: vec![
            make_task("t-dl-1", "distro.iso", "downloading", "main", 1),
            make_task("t-dl-2", "sdk.tar.xz", "quota_paused", "main", 2),
            t_sync_done,
        ],
    });

    st.apply_message(MessageBody::QuotaStatus {
        enabled: true,
        used_bytes: 450 * 1024 * 1024,
        limit_bytes: 500 * 1024 * 1024,
        remaining_bytes: 50 * 1024 * 1024,
        window_secs: 7200,
        reset_in_secs: 900,
        quota_paused_task_ids: vec!["t-dl-2".into()],
    });

    st.apply_message(MessageBody::DiagnosticsReport {
        report: HealthDiagnosticsDto {
            daemon_ok: true,
            daemon_version: "0.2.0".into(),
            ws_ok: true,
            ws_url: "ws://127.0.0.1:17890".into(),
            autostart_enabled: false,
            native_hosts: vec![],
            ffmpeg_available: true,
            ffmpeg_path: None,
            ffmpeg_version: None,
            ffmpeg_capability_note: String::new(),
            antivirus_presets: vec![],
            wake_timer_note: Some("Platform wake timer diagnostic note".into()),
        },
    });
    st
}

#[test]
fn reorders_queue_task_ids_via_drag_and_step_buttons() {
    let ids: Vec<String> = ["t1", "t2", "t3", "t4"].into_iter().map(String::from).collect();

    assert_eq!(
        reorder_queue_ids(&ids, "t4", "t2"),
        Some(vec!["t1".into(), "t4".into(), "t2".into(), "t3".into()])
    );
    assert_eq!(
        reorder_queue_ids(&ids, "t1", "t3"),
        Some(vec!["t2".into(), "t3".into(), "t1".into(), "t4".into()])
    );
    assert_eq!(reorder_queue_ids(&ids, "t2", "t2"), None);
    assert_eq!(reorder_queue_ids(&ids, "missing", "t2"), None);

    assert_eq!(
        step_queue_id(&ids, "t2", -1),
        Some(vec!["t2".into(), "t1".into(), "t3".into(), "t4".into()])
    );
    assert_eq!(
        step_queue_id(&ids, "t2", 1),
        Some(vec!["t1".into(), "t3".into(), "t2".into(), "t4".into()])
    );
    assert_eq!(step_queue_id(&ids, "t1", -1), None);
    assert_eq!(step_queue_id(&ids, "t4", 1), None);
}

#[test]
fn toggles_weekday_bitmask_across_mon_to_sun() {
    let mut mask = 0x7Fu8;
    for idx in 0..7 {
        assert!(is_weekday_enabled(mask, idx));
    }
    mask = toggle_weekday_bit(mask, 0);
    mask = toggle_weekday_bit(mask, 6);
    assert!(!is_weekday_enabled(mask, 0));
    assert!(is_weekday_enabled(mask, 1));
    assert!(!is_weekday_enabled(mask, 6));
    assert_eq!(mask, 0b011_1110);
    assert!(!is_weekday_enabled(mask, 7));
    assert_eq!(toggle_weekday_bit(mask, 7), mask);
    mask = toggle_weekday_bit(mask, 0);
    assert!(is_weekday_enabled(mask, 0));
}

#[test]
fn validates_cross_queue_drag_and_drop_for_download_vs_sync_queues() {
    let dl_queue = make_queue("night", "Night Queue", QueueType::Download);
    let sync_queue = make_queue("sync-docs", "Docs Sync", QueueType::Sync);

    let t_active = make_task("t1", "video.mp4", "downloading", "main", 1);
    let t_done = make_task("t2", "manual.pdf", "completed", "main", 2);
    let t_already_in_dl = make_task("t3", "already.zip", "queued", "night", 3);

    let tasks = HashMap::from([
        (t_active.task_id.clone(), t_active),
        (t_done.task_id.clone(), t_done),
        (t_already_in_dl.task_id.clone(), t_already_in_dl),
    ]);

    let selected = vec!["t1".into(), "t2".into()];
    assert_eq!(resolve_dragged_task_ids(&selected, "t2"), vec!["t1", "t2"]);
    assert_eq!(resolve_dragged_task_ids(&selected, "t3"), vec!["t3"]);

    let dl_plan =
        evaluate_cross_queue_drop(&tasks, &["t1".into(), "t2".into(), "t3".into()], &dl_queue);
    assert_eq!(dl_plan.movable_ids, vec!["t1"]);
    assert_eq!(dl_plan.rejected_completed_names, vec!["manual.pdf"]);

    let dl_only_done = evaluate_cross_queue_drop(&tasks, &["t2".into()], &dl_queue);
    assert!(dl_only_done.movable_ids.is_empty());
    assert_eq!(dl_only_done.rejected_completed_names, vec!["manual.pdf"]);

    let sync_plan = evaluate_cross_queue_drop(&tasks, &["t1".into(), "t2".into()], &sync_queue);
    assert_eq!(sync_plan.movable_ids, vec!["t1", "t2"]);
    assert!(sync_plan.rejected_completed_names.is_empty());

    let notice_zh = format_rejected_drop_notice(&dl_plan.rejected_completed_names, Language::ZhCn);
    let notice_en = format_rejected_drop_notice(&dl_plan.rejected_completed_names, Language::En);
    assert!(notice_zh.contains("manual.pdf"));
    assert!(notice_en.contains("manual.pdf"));
}

#[test]
fn formats_quota_usage_percentage_and_reset_countdown() {
    assert_eq!(quota_usage_pct_u64(0, 0, true), 0);
    assert_eq!(quota_usage_pct_u64(250, 1000, false), 0);
    assert_eq!(quota_usage_pct_u64(250, 1000, true), 25);
    assert_eq!(quota_usage_pct_u64(1200, 1000, true), 100);
    assert_eq!(format_quota_usage_percent(450, 500, true), "90%");
    assert_eq!(format_quota_usage_percent(450, 500, false), "0%");
    assert_eq!(format_quota_reset_countdown(true, 185, Language::En), "3m 05s");
    assert_eq!(format_quota_reset_countdown(true, 3660, Language::ZhCn), "1h 01m");
    assert_eq!(format_quota_reset_countdown(true, 0, Language::En), "Available");
    assert_eq!(format_quota_reset_countdown(false, 900, Language::ZhCn), "未开启限额");
}

#[test]
fn orders_queue_tasks_counts_statuses_and_collects_quota_paused_tasks() {
    let mut state = DesktopState::default();
    state.apply_message(MessageBody::TaskList {
        tasks: vec![
            make_task("t-c", "c.bin", "queued", "main", 3),
            make_task("t-a", "a.bin", "downloading", "main", 1),
            make_task("t-b", "b.bin", "quota_paused", "main", 2),
            make_task("t-other", "other.bin", "completed", "sync-1", 1),
        ],
    });
    state.apply_message(MessageBody::QuotaStatus {
        enabled: true,
        used_bytes: 500,
        limit_bytes: 500,
        remaining_bytes: 0,
        window_secs: 3600,
        reset_in_secs: 120,
        quota_paused_task_ids: vec!["t-b".into()],
    });

    let ordered_ids: Vec<String> = tasks_in_queue_ordered(&state, "main")
        .into_iter()
        .map(|t| t.task_id)
        .collect();
    assert_eq!(ordered_ids, vec!["t-a", "t-b", "t-c"]);

    let counts = queue_task_counts(&state, "main");
    assert_eq!(counts.active, 1);
    assert_eq!(counts.queued, 1);
    assert_eq!(counts.total, 3);

    let paused = quota_paused_tasks(&state);
    assert_eq!(paused.len(), 1);
    assert_eq!(paused[0].task_id, "t-b");
    assert!(!resolve_wake_timer_notice(&state, Language::En).is_empty());
    assert_eq!(power_action_label(QueueCompletionAction::Shutdown, Language::En), "Shutdown");
    assert_eq!(power_action_label(QueueCompletionAction::Sleep, Language::ZhCn), "系统睡眠");
}

#[test]
fn ssr_renders_scheduler_workbench_download_and_sync_tabs_bilingually() {
    for (lang, save_btn, sync_btn, sched_tab_label) in [
        (Language::ZhCn, "保存队列配置", "立即同步", "计划与自动化"),
        (Language::En, "Save Configuration", "Sync Now", "Schedule &#38; Automation"),
    ] {
        // 1. Download Queue selected (weekly pills, retry policy, force shutdown warning, wake notice)
        let mut st = scheduler_fixture(lang);
        st.open_scheduler_tab(SchedulerTab::Schedule);
        st.ui.selected_scheduler_queue_id = Some("main".into());
        let dl_html = render_shell(st.clone());

        assert!(dl_html.contains(r#"data-testid="view-scheduler""#));
        assert!(dl_html.contains(r#"data-testid="scheduler-queue-list""#));
        assert!(dl_html.contains(r#"data-testid="sched-queue-item-main""#));
        assert!(dl_html.contains(r#"data-testid="sched-queue-item-sync-docs""#));
        assert!(dl_html.contains(r#"data-testid="sched-queue-clock-main""#));
        assert!(dl_html.contains(r#"data-testid="scheduler-schedule-tab""#));
        assert!(dl_html.contains(r#"data-testid="weekday-pills""#));
        assert!(dl_html.contains(r#"data-testid="weekday-pill-0""#));
        assert!(dl_html.contains(r#"data-testid="weekday-pill-6""#));
        assert!(dl_html.contains(r#"data-testid="retry-policy-section""#));
        assert!(dl_html.contains(r#"data-testid="force-shutdown-warning""#));
        assert!(dl_html.contains(r#"data-testid="wake-timer-notice""#));
        assert!(dl_html.contains("Platform wake timer diagnostic note"));
        assert!(dl_html.contains("/usr/local/bin/notify.sh"));
        assert!(dl_html.contains(save_btn));
        assert!(dl_html.contains(sched_tab_label));

        // 2. Sync Queue selected (one-time date input + Sync Now button + interval)
        st.ui.selected_scheduler_queue_id = Some("sync-docs".into());
        let sync_html = render_shell(st);
        assert!(sync_html.contains(r#"data-testid="sync-queue-controls""#));
        assert!(sync_html.contains(r#"data-testid="btn-sync-now""#));
        assert!(sync_html.contains(r#"data-testid="input-sync-interval""#));
        assert!(sync_html.contains(r#"data-testid="input-one-time-date""#));
        assert!(sync_html.contains("2026-12-25"));
        assert!(sync_html.contains(sync_btn));
    }
}

#[test]
fn ssr_renders_files_tab_quota_panel_and_global_power_modal_bilingually() {
    for (lang, resume_btn, cancel_power_btn, power_action_txt) in [
        (Language::ZhCn, "忽略配额并恢复", "取消电源动作", "关闭电脑"),
        (Language::En, "Ignore Quota &#38; Resume", "Cancel Power Action", "Shutdown"),
    ] {
        // 1. FilesTab on Sync Queue shows reorder controls, sync metadata, and force_sync toggle
        let mut st = scheduler_fixture(lang);
        st.open_scheduler_tab(SchedulerTab::Files);
        st.ui.selected_scheduler_queue_id = Some("sync-docs".into());
        let files_html = render_shell(st.clone());

        assert!(files_html.contains(r#"data-testid="queue-files-list""#));
        assert!(files_html.contains(r#"data-testid="queue-file-row-t-sync-done""#));
        assert!(files_html.contains(r#"draggable="true""#));
        assert!(files_html.contains(r#"data-testid="sync-meta-t-sync-done""#));
        assert!(files_html.contains("Wed, 15 Jan 2026 12:00:00 GMT"));
        assert!(files_html.contains(r#"data-testid="chk-file-force-sync-t-sync-done""#));
        assert!(files_html.contains(r#"data-testid="select-move-queue-t-sync-done""#));
        assert!(files_html.contains(r#"data-testid="btn-move-up-t-sync-done""#));
        assert!(files_html.contains(r#"data-testid="btn-move-down-t-sync-done""#));

        // 2. QuotaPanel shows live progress, reset countdown, config form, and QuotaPaused row
        st.open_scheduler_tab(SchedulerTab::Quota);
        let quota_html = render_shell(st.clone());

        assert!(quota_html.contains(r#"data-testid="scheduler-quota-panel""#));
        assert!(quota_html.contains(r#"data-testid="quota-live-card""#));
        assert!(quota_html.contains("90%"));
        assert!(quota_html.contains("15m 00s"));
        assert!(quota_html.contains(r#"data-testid="quota-config-form""#));
        assert!(quota_html.contains(r#"data-testid="quota-paused-list""#));
        assert!(quota_html.contains(r#"data-testid="quota-paused-row-t-dl-2""#));
        assert!(quota_html.contains("sdk.tar.xz"));
        assert!(quota_html.contains(r#"data-testid="btn-ignore-quota-t-dl-2""#));
        assert!(quota_html.contains(resume_btn));

        // 3. Global PowerCountdownModal mounts over any active view (e.g. Tasks)
        st.ui.active_view = ActiveView::Tasks;
        st.power_countdown = Some(PowerCountdownState {
            countdown_id: "pwr-42".into(),
            source: "Main Queue".into(),
            action: QueueCompletionAction::Shutdown,
            remaining_secs: 28,
        });
        st.ui.dragging_task_ids = vec!["t-sync-done".into()];
        st.ui.drag_over_queue_id = Some("main".into());
        st.ui.transient_notice = Some("Blocked completed task".into());
        let power_html = render_shell(st);

        assert!(power_html.contains(r#"data-testid="power-countdown-modal""#));
        assert!(power_html.contains(r#"data-testid="btn-cancel-power-action""#));
        assert!(power_html.contains("28"));
        assert!(power_html.contains("Main Queue"));
        assert!(power_html.contains(cancel_power_btn));
        assert!(power_html.contains(power_action_txt));
        // Cross-queue DnD markers & dismissible toast notice banner
        assert!(power_html.contains(r#"class="adm-queue-row is-drop-invalid""#));
        assert!(power_html.contains(r#"data-testid="transient-notice-banner""#));
        assert!(power_html.contains("Blocked completed task"));
    }
}
