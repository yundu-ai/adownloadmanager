use std::collections::HashMap;

use adm_desktop_core::state::DesktopState;
use adm_ipc::{MessageBody, SegmentDto, TaskCompletionAction, TaskStatusDto, ZipEntryInfoDto};
use ironside_core::geometry::Size;
use ironside_widget::UiTestHarness;

use crate::context::AppCtx;
use crate::ipc::IpcHandle;
use crate::ui::inspector::InspectorDrawer;

fn sample_task(id: &str, filename: &str) -> TaskStatusDto {
    TaskStatusDto {
        task_id: id.into(),
        url: format!("https://cdn.example.com/{filename}"),
        filename: filename.into(),
        output_path: format!("/tmp/{filename}"),
        category: "Archives".into(),
        queue_id: "main".into(),
        queue_order: 0,
        task_kind: "direct".into(),
        downloaded_bytes: 500,
        total_bytes: Some(1000),
        speed_bps: 1024,
        active_workers: 2,
        total_splits: 2,
        status: "downloading".into(),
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
        expected_checksum: Some("sha256:abcd".into()),
        actual_checksum: Some("sha256:abcd".into()),
        checksum_status: Some("verified".into()),
        post_process_result: None,
        awaiting_address_refresh: false,
        headers: HashMap::new(),
        segments: vec![
            SegmentDto {
                id: 1,
                start: 0,
                current: 500,
                end: 500,
                state: "completed".into(),
                detail_state: "done".into(),
                downloaded_bytes: 500,
                speed_bps: 0,
                stolen_from: None,
                worker_id: Some(0),
            },
            SegmentDto {
                id: 2,
                start: 500,
                current: 750,
                end: 1000,
                state: "downloading".into(),
                detail_state: "stealing".into(),
                downloaded_bytes: 250,
                speed_bps: 1024,
                stolen_from: Some(1),
                worker_id: Some(1),
            },
        ],
        protocol_label: Some("HTTP/2".into()),
        probe_summary: Some("206 Partial Content".into()),
        trace_logs: vec![],
    }
}

#[test]
fn inspector_drawer_renders_segments_connections_checksum_and_zip_entries() {
    let mut st = DesktopState::default();
    let task = sample_task("t1", "bundle.zip");
    st.tasks.insert("t1".into(), task);
    st.task_order.push("t1".into());
    st.active_inspector_id = Some("t1".into());

    let (ipc, log) = IpcHandle::recorded();
    let ctx = AppCtx::for_test(st, ipc);
    let drawer = InspectorDrawer::new(ctx.clone());
    let zip = drawer.zip_state();

    let mut h = UiTestHarness::mount(drawer, Size::new(1000.0, 320.0));
    zip.tracked_task.set("t1".into());
    zip.total_bytes.set(4096);
    zip.entries.set(Some(vec![ZipEntryInfoDto {
        path: "README.md".into(),
        compressed_size: 120,
        uncompressed_size: 300,
        is_dir: false,
        crc32: 0x1234,
    }]));
    h.update();

    let texts = h.rendered_texts();
    assert!(texts.iter().any(|t| t == "bundle.zip"), "{texts:?}");
    assert!(texts.iter().any(|t| t.contains("W2*(←#1)")), "{texts:?}");
    assert!(texts.iter().any(|t| t.contains("sha256:abcd")), "{texts:?}");
    assert!(texts.iter().any(|t| t.contains("README.md")), "{texts:?}");

    // Clicking checksum verify emits `VerifyTaskChecksum`.
    let verify_label = ctx.strings().inspector.checksum_verify;
    crate::ui::kit::click_text(&mut h, verify_label);
    let sent = log.lock().unwrap();
    assert!(
        sent.iter().any(
            |m| matches!(m, MessageBody::VerifyTaskChecksum { task_id, .. } if task_id == "t1")
        ),
        "{sent:?}"
    );
    drop(sent);

    // Clicking close button clears `active_inspector_id`.
    crate::ui::kit::click_text(&mut h, "×");
    assert_eq!(ctx.state.get().active_inspector_id, None);
}
