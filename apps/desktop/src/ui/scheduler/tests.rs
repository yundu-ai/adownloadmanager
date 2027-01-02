use std::collections::HashMap;

use adm_desktop_core::state::{DesktopState, QuotaStatusState, SchedulerTab};
use adm_ipc::{
    MessageBody, QueueCompletionAction, QueueDto, QueueScheduleDto, QueueType,
    TaskCompletionAction, TaskStatusDto,
};
use ironside_core::geometry::Size;
use ironside_widget::UiTestHarness;

use crate::context::AppCtx;
use crate::ipc::IpcHandle;
use crate::ui::kit::click_text;
use crate::ui::scheduler::SchedulerWorkbench;

fn sample_queue(id: &str, name: &str, qtype: QueueType) -> QueueDto {
    QueueDto {
        queue_id: id.into(),
        name: name.into(),
        queue_type: qtype,
        max_concurrent: 4,
        running: false,
        sync_interval_mins: 60,
        retry_interval_secs: 30,
        max_retries: 5,
        schedule: QueueScheduleDto::default(),
        completion_action: QueueCompletionAction::None,
        completion_command: None,
        force_shutdown: false,
    }
}

fn sample_task(id: &str, name: &str, qid: &str, order: i64) -> TaskStatusDto {
    TaskStatusDto {
        task_id: id.into(),
        url: format!("https://ex.com/{name}"),
        filename: name.into(),
        output_path: format!("/tmp/{name}"),
        category: String::new(),
        queue_id: qid.into(),
        queue_order: order,
        task_kind: "direct".into(),
        downloaded_bytes: 0,
        total_bytes: Some(100),
        speed_bps: 0,
        active_workers: 0,
        total_splits: 1,
        status: "queued".into(),
        speed_limit_bps: None,
        completion_action: TaskCompletionAction::None,
        created_at: 0,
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
    }
}

#[test]
fn scheduler_workbench_switches_tabs_reorders_files_and_saves_config_and_quota() {
    let mut st = DesktopState {
        queues: vec![
            sample_queue("main", "Main Queue", QueueType::Download),
            sample_queue("docs-sync", "Docs Sync", QueueType::Sync),
        ],
        ..DesktopState::default()
    };
    st.tasks
        .insert("a".into(), sample_task("a", "first.zip", "main", 0));
    st.tasks
        .insert("b".into(), sample_task("b", "second.zip", "main", 1));
    st.task_order = vec!["a".into(), "b".into()];
    st.quota = Some(QuotaStatusState {
        enabled: true,
        used_bytes: 2048,
        limit_bytes: 4096,
        remaining_bytes: 2048,
        window_secs: 3600,
        reset_in_secs: 900,
        quota_paused_task_ids: vec![],
    });

    let (ipc, log) = IpcHandle::recorded();
    let ctx = AppCtx::for_test(st, ipc);
    let mut h = UiTestHarness::mount(
        SchedulerWorkbench::new(ctx.clone()),
        Size::new(1100.0, 760.0),
    );

    // Save queue schedule configuration emits ConfigureQueue.
    click_text(&mut h, ctx.strings().scheduler.save_config_btn);
    assert!(
        log.lock().unwrap().iter().any(
            |m| matches!(m, MessageBody::ConfigureQueue { queue_id, .. } if queue_id == "main")
        )
    );

    // Switch to Files tab and reorder tasks.
    click_text(&mut h, ctx.strings().scheduler.tab_files);
    assert_eq!(ctx.state.get().ui.scheduler_tab, SchedulerTab::Files);
    click_text(&mut h, ctx.strings().scheduler.files_move_down);
    assert!(log.lock().unwrap().iter().any(|m| matches!(
        m,
        MessageBody::ReorderQueueTasks { queue_id, task_ids }
        if queue_id == "main" && task_ids == &vec!["b".to_string(), "a".to_string()]
    )));

    // Switch to Quota tab and save Download Quota settings.
    click_text(&mut h, ctx.strings().scheduler.tab_quota);
    assert_eq!(ctx.state.get().ui.scheduler_tab, SchedulerTab::Quota);
    click_text(&mut h, ctx.strings().scheduler.quota_save_btn);
    assert!(
        log.lock()
            .unwrap()
            .iter()
            .any(|m| matches!(m, MessageBody::UpdateSettings { .. }))
    );
}
