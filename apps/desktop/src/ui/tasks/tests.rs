use std::collections::HashMap;

use adm_desktop_core::prefs::{ALL_TABLE_COLUMNS, TaskViewMode};
use adm_desktop_core::state::{DesktopState, QuotaStatusState, SidebarFilter};
use adm_ipc::{MessageBody, SegmentDto, TaskCompletionAction, TaskStatusDto, TaskTraceEventDto};
use ironside_core::geometry::Size;
use ironside_widget::UiTestHarness;

use crate::context::AppCtx;
use crate::ipc::IpcHandle;
use crate::ui::kit::click_text;
use crate::ui::tasks::context_menu::{ACT_PAUSE, ACT_RESUME, dispatch_task_action};
use crate::ui::tasks::{TasksArea, quota_gauge_node};

fn make_task(
    id: &str,
    name: &str,
    cat: &str,
    status: &str,
    done: u64,
    speed: u64,
) -> TaskStatusDto {
    TaskStatusDto {
        task_id: id.into(),
        url: format!("https://cdn.example.com/{name}"),
        filename: name.into(),
        output_path: format!("/tmp/{name}"),
        category: cat.into(),
        queue_id: "main".into(),
        queue_order: 0,
        task_kind: "direct".into(),
        downloaded_bytes: done,
        total_bytes: Some(1000),
        speed_bps: speed,
        active_workers: 4,
        total_splits: 4,
        status: status.into(),
        speed_limit_bps: None,
        completion_action: TaskCompletionAction::None,
        created_at: 1_700_000_000,
        last_attempt_at: Some(1_700_000_100),
        retry_count: 0,
        ignore_quota: false,
        force_sync_without_validator: false,
        is_live_recording: false,
        recorded_duration_secs: 0,
        server_last_modified: None,
        referer: Some("https://ref.example.com".into()),
        description: Some("ISO image".into()),
        expected_checksum: None,
        actual_checksum: None,
        checksum_status: None,
        post_process_result: None,
        awaiting_address_refresh: false,
        headers: HashMap::new(),
        segments: vec![SegmentDto {
            id: 1,
            start: 0,
            current: done,
            end: 1000,
            state: "downloading".into(),
            detail_state: "active".into(),
            downloaded_bytes: done,
            speed_bps: speed,
            stolen_from: Some(0),
            worker_id: Some(0),
        }],
        protocol_label: Some("HTTP/2".into()),
        probe_summary: Some("206 Partial Content".into()),
        trace_logs: vec![TaskTraceEventDto {
            ts_unix_ms: 1,
            line: "[W1] 206 Range 0..1000".into(),
        }],
    }
}

#[test]
fn virtualized_13_column_table_renders_1000_rows_filters_and_updates_live() {
    let mut st = DesktopState::default();
    st.ui.task_view_mode = TaskViewMode::Table;
    st.prefs.visible_columns = ALL_TABLE_COLUMNS.iter().map(|s| (*s).to_string()).collect();
    for i in 0..1000 {
        let id = format!("t{i:04}");
        let name = format!("file-{i:04}.iso");
        st.tasks.insert(
            id.clone(),
            make_task(
                &id,
                &name,
                if i % 2 == 0 { "Videos" } else { "Archives" },
                "downloading",
                i as u64,
                2048,
            ),
        );
        st.task_order.push(id);
    }

    let (ipc, _log) = IpcHandle::recorded();
    let ctx = AppCtx::for_test(st, ipc);
    let mut h = UiTestHarness::mount(TasksArea::new(ctx.clone()), Size::new(1240.0, 720.0));
    let visible_rows = h
        .rendered_texts()
        .into_iter()
        .filter(|t| t.ends_with(".iso"))
        .count();
    assert!(
        visible_rows > 0 && visible_rows < 100,
        "virtualized table should only render viewport rows, got {visible_rows}"
    );

    // Filter by category and search query.
    ctx.update_state(|s| {
        s.filter = SidebarFilter::Category("Videos".into());
        s.search_query = "file-0002".into();
    });
    h.update();
    let texts = h.rendered_texts();
    assert!(texts.iter().any(|t| t == "file-0002.iso"), "{texts:?}");
    assert!(!texts.iter().any(|t| t == "file-0001.iso"), "{texts:?}");
}

#[test]
fn workbench_switch_column_toggle_context_actions_and_quota_gauge_work() {
    let mut st = DesktopState::default();
    st.ui.task_view_mode = TaskViewMode::Workbench;
    st.tasks.insert(
        "t1".into(),
        make_task("t1", "ubuntu.iso", "Archives", "downloading", 400, 4096),
    );
    st.task_order.push("t1".into());
    st.selected_ids.push("t1".into());
    st.quota = Some(QuotaStatusState {
        enabled: true,
        used_bytes: 512 * 1024 * 1024,
        limit_bytes: 1024 * 1024 * 1024,
        remaining_bytes: 512 * 1024 * 1024,
        window_secs: 3600,
        reset_in_secs: 1800,
        quota_paused_task_ids: vec!["t2".into()],
    });

    let (ipc, log) = IpcHandle::recorded();
    let ctx = AppCtx::for_test(st, ipc);
    let mut h = UiTestHarness::mount(TasksArea::new(ctx.clone()), Size::new(1240.0, 720.0));
    let wb_texts = h.rendered_texts();
    assert!(
        wb_texts.iter().any(|t| t.contains("DAEMON TRACE")),
        "{wb_texts:?}"
    );
    assert!(
        wb_texts.iter().any(|t| t.contains("[W1] 206 Range")),
        "{wb_texts:?}"
    );

    // Toggle Workbench -> Table view.
    click_text(&mut h, "表格视图");
    assert_eq!(ctx.state.get().ui.task_view_mode, TaskViewMode::Table);

    // Context action dispatch emits expected MessageBody commands.
    dispatch_task_action(&ctx, "t1", ACT_PAUSE);
    dispatch_task_action(&ctx, "t1", ACT_RESUME);
    let sent = log.lock().unwrap();
    assert!(
        sent.iter()
            .any(|m| matches!(m, MessageBody::CancelTask { task_id } if task_id == "t1"))
    );
    assert!(
        sent.iter()
            .any(|m| matches!(m, MessageBody::ResumeTask { task_id } if task_id == "t1"))
    );

    // Quota gauge renders quota pill.
    struct QuotaHost(AppCtx);
    impl ironside_core::component::Component for QuotaHost {
        fn build(
            &self,
            _: &mut ironside_core::component::BuildContext,
        ) -> ironside_core::component::WidgetNode {
            quota_gauge_node(&self.0)
        }
    }
    let qh = UiTestHarness::mount(QuotaHost(ctx.clone()), Size::new(220.0, 140.0));
    assert!(qh.rendered_texts().iter().any(|t| t.contains("(1)")));
}
