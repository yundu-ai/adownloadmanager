use std::collections::HashMap;
use std::rc::Rc;

use adm_ipc::{MessageBody, SegmentDto, TaskStatusDto, TaskTraceEventDto, TaskTracePayload};
use ironside_core::geometry::Size;
use ironside_reactivity::Signal;
use ironside_widget::{UiTestHarness, text};

use crate::format::derive_rate_badge;
use crate::{
    MobileShellRoot, ProbeCommandBar, TaskQueueColumn, TraceTerminalCard, TransportHandle,
    WorkbenchAppState, WorkbenchPanel,
};

fn demo_workbench_tasks() -> Vec<TaskStatusDto> {
    vec![
        TaskStatusDto {
            task_id: "iso".into(),
            url: "https://cdn.kernel.org/linux-6.12-arm64.tar.xz".into(),
            filename: "linux-6.12-arm64.tar.xz".into(),
            output_path: "/downloads/linux-6.12-arm64.tar.xz".into(),
            category: "Archive".into(),
            queue_id: "main".into(),
            queue_order: 0,
            task_kind: "file".into(),
            downloaded_bytes: 149_946_368,
            total_bytes: Some(155_608_678),
            speed_bps: 57_147_392,
            active_workers: 8,
            total_splits: 1,
            status: "downloading".into(),
            speed_limit_bps: None,
            completion_action: Default::default(),
            created_at: 1000,
            last_attempt_at: None,
            retry_count: 0,
            ignore_quota: false,
            force_sync_without_validator: false,
            is_live_recording: false,
            recorded_duration_secs: 0,
            server_last_modified: None,
            referer: None,
            description: None,
            expected_checksum: Some("sha256:abc".into()),
            actual_checksum: None,
            checksum_status: None,
            post_process_result: None,
            awaiting_address_refresh: false,
            headers: HashMap::new(),
            segments: vec![
                SegmentDto {
                    id: 1,
                    start: 0,
                    current: 250,
                    end: 250,
                    state: "completed".into(),
                    detail_state: "completed".into(),
                    downloaded_bytes: 250,
                    speed_bps: 0,
                    stolen_from: None,
                    worker_id: Some(1),
                },
                SegmentDto {
                    id: 2,
                    start: 250,
                    current: 500,
                    end: 500,
                    state: "completed".into(),
                    detail_state: "completed".into(),
                    downloaded_bytes: 250,
                    speed_bps: 0,
                    stolen_from: None,
                    worker_id: Some(2),
                },
                SegmentDto {
                    id: 3,
                    start: 500,
                    current: 620,
                    end: 655,
                    state: "active".into(),
                    detail_state: "receiving".into(),
                    downloaded_bytes: 120,
                    speed_bps: 1_468_006,
                    stolen_from: None,
                    worker_id: Some(3),
                },
                SegmentDto {
                    id: 5,
                    start: 655,
                    current: 745,
                    end: 750,
                    state: "active".into(),
                    detail_state: "receiving".into(),
                    downloaded_bytes: 90,
                    speed_bps: 20_552_089,
                    stolen_from: Some(3),
                    worker_id: Some(1),
                },
                SegmentDto {
                    id: 4,
                    start: 750,
                    current: 1000,
                    end: 1000,
                    state: "completed".into(),
                    detail_state: "completed".into(),
                    downloaded_bytes: 250,
                    speed_bps: 0,
                    stolen_from: None,
                    worker_id: Some(4),
                },
            ],
            protocol_label: Some("HTTP/2".into()),
            probe_summary: Some("206 Partial Content (ETag verified)".into()),
            trace_logs: vec![
                TaskTraceEventDto {
                    ts_unix_ms: 1,
                    line: "sched  W1 bisected W3 at 65.5% (4 KiB)".into(),
                },
                TaskTraceEventDto {
                    ts_unix_ms: 2,
                    line: "worker W1->Steal at 19.6 MB/s (96.4%)".into(),
                },
                TaskTraceEventDto {
                    ts_unix_ms: 3,
                    line: "ckpt   atomic .adm.json updated".into(),
                },
                TaskTraceEventDto {
                    ts_unix_ms: 4,
                    line: "hash   streaming SHA-256 armed".into(),
                },
            ],
        },
        TaskStatusDto {
            task_id: "hls".into(),
            url: "https://douyin.com/live/stream.m3u8".into(),
            filename: "Studio Talk - 2026 Keynote.mp4".into(),
            output_path: "/downloads/Studio Talk - 2026 Keynote.mp4".into(),
            category: "Video".into(),
            queue_id: "main".into(),
            queue_order: 1,
            task_kind: "media".into(),
            downloaded_bytes: 340_000_000,
            total_bytes: Some(412_000_000),
            speed_bps: 29_779_558,
            active_workers: 4,
            total_splits: 120,
            status: "remuxing".into(),
            speed_limit_bps: None,
            completion_action: Default::default(),
            created_at: 900,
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
            protocol_label: Some("HLS AES-128 · ts_to_mp4".into()),
            probe_summary: Some("RFC 8216 M3U8 (120 segments)".into()),
            trace_logs: vec![],
        },
    ]
}

#[test]
fn ironside_renders_official_workbench_segments_and_live_trace() {
    let mut state = WorkbenchAppState::new("adm-mobile", "in-process", "harmonyos_next", false);
    state.zh_cn = false;
    state.apply_message(MessageBody::TaskList {
        tasks: demo_workbench_tasks(),
    });
    state.apply_message(MessageBody::TaskTrace(TaskTracePayload {
        task_id: "iso".into(),
        protocol_label: Some("HTTP/2".into()),
        probe_summary: Some("206 Partial Content (ETag verified)".into()),
        entries: vec![],
    }));

    let sig = Signal::new(state);
    let h = UiTestHarness::mount(
        MobileShellRoot::new(sig, TransportHandle::noop()),
        Size::new(1120.0, 760.0),
    );
    let out = h.rendered_texts().join("\n");

    assert!(out.contains("linux-6.12-arm64.tar.xz"));
    assert!(out.contains("206 Partial Content (ETag verified)"));
    assert!(out.contains("W1*"));
    assert!(out.contains("W1→Steal"));
    assert!(out.contains("sched  W1 bisected W3 at 65.5% (4 KiB)"));
    assert!(out.contains("harmonyos_next"));
    assert!(!out.contains("Delete"));
}

#[test]
fn workbench_renders_delete_button_only_when_host_provides_callback() {
    let with_delete = UiTestHarness::mount(
        WorkbenchPanel {
            app_label: "adm-desktop".into(),
            endpoint_label: "ws://127.0.0.1:17890".into(),
            tasks: demo_workbench_tasks(),
            selected_id: Some("iso".into()),
            total_speed_bps: 0,
            total_connections: 0,
            zh_cn: false,
            show_chrome: false,
            ipc: TransportHandle::noop(),
            on_select: Rc::new(|_| {}),
            on_new_download: Rc::new(|| {}),
            on_delete_task: Some(Rc::new(|_| {})),
            inspector_open: false,
            on_toggle_inspector: None,
            detail_aside: None,
        },
        Size::new(1120.0, 760.0),
    );
    assert!(with_delete.rendered_texts().iter().any(|t| t == "Delete"));

    let without_delete = UiTestHarness::mount(
        WorkbenchPanel {
            app_label: "adm-desktop".into(),
            endpoint_label: "ws://127.0.0.1:17890".into(),
            tasks: demo_workbench_tasks(),
            selected_id: Some("iso".into()),
            total_speed_bps: 0,
            total_connections: 0,
            zh_cn: false,
            show_chrome: false,
            ipc: TransportHandle::noop(),
            on_select: Rc::new(|_| {}),
            on_new_download: Rc::new(|| {}),
            on_delete_task: None,
            inspector_open: false,
            on_toggle_inspector: None,
            detail_aside: None,
        },
        Size::new(1120.0, 760.0),
    );
    assert!(
        !without_delete
            .rendered_texts()
            .iter()
            .any(|t| t == "Delete")
    );
}

#[test]
fn workbench_inspector_is_opt_in_and_toggles_its_label() {
    let closed = UiTestHarness::mount(
        WorkbenchPanel {
            app_label: "adm-desktop".into(),
            endpoint_label: "ws://127.0.0.1:17890".into(),
            tasks: demo_workbench_tasks(),
            selected_id: Some("iso".into()),
            total_speed_bps: 0,
            total_connections: 0,
            zh_cn: true,
            show_chrome: false,
            ipc: TransportHandle::noop(),
            on_select: Rc::new(|_| {}),
            on_new_download: Rc::new(|| {}),
            on_delete_task: None,
            inspector_open: false,
            on_toggle_inspector: Some(Rc::new(|| {})),
            detail_aside: Some(Rc::new(|| text("stub-inspector"))),
        },
        Size::new(1120.0, 760.0),
    );
    let closed_txt = closed.rendered_texts().join("\n");
    assert!(closed_txt.contains("检查详情"));
    assert!(!closed_txt.contains("stub-inspector"));

    let open = UiTestHarness::mount(
        WorkbenchPanel {
            app_label: "adm-desktop".into(),
            endpoint_label: "ws://127.0.0.1:17890".into(),
            tasks: demo_workbench_tasks(),
            selected_id: Some("iso".into()),
            total_speed_bps: 0,
            total_connections: 0,
            zh_cn: true,
            show_chrome: false,
            ipc: TransportHandle::noop(),
            on_select: Rc::new(|_| {}),
            on_new_download: Rc::new(|| {}),
            on_delete_task: None,
            inspector_open: true,
            on_toggle_inspector: Some(Rc::new(|| {})),
            detail_aside: Some(Rc::new(|| text("stub-inspector"))),
        },
        Size::new(1120.0, 760.0),
    );
    let open_txt = open.rendered_texts().join("\n");
    assert!(open_txt.contains("收起详情"));
    assert!(open_txt.contains("stub-inspector"));
}

#[test]
fn failed_task_rate_badge_is_short_and_does_not_expand_the_queue_row() {
    let mut task = demo_workbench_tasks().remove(0);
    task.status = "failed: HTTP error: HTTP status client error (403 Forbidden) for url (https://cdn.example.test/video.ts)".into();

    assert_eq!(derive_rate_badge(&task, true), ("失败".to_string(), true));
    assert_eq!(
        derive_rate_badge(&task, false),
        ("Failed".to_string(), true)
    );

    let h = UiTestHarness::mount(
        TaskQueueColumn::new(vec![task], None, true, |_| {}),
        Size::new(360.0, 480.0),
    );
    let out = h.rendered_texts().join("\n");
    assert!(out.contains("失败"));
    assert!(!out.contains("HTTP status client error"));
}

#[test]
fn remuxing_task_shows_muxing_instead_of_a_frozen_percentage() {
    let mut task = demo_workbench_tasks().remove(0);
    task.status = "remuxing".into();
    task.downloaded_bytes = 2_488_550_924;
    task.total_bytes = Some(2_488_550_924);
    task.speed_bps = 0;

    assert_eq!(
        derive_rate_badge(&task, true),
        ("混流中".to_string(), false)
    );
    assert_eq!(
        derive_rate_badge(&task, false),
        ("Remuxing".to_string(), false)
    );
}

#[test]
fn probe_bar_and_trace_card_render_localized_media_logs_in_full() {
    let legacy = "media  stage=downloading (329/468 segs) (329/468 segments)";
    assert_eq!(
        crate::segments::format_trace_line(legacy, true),
        "正在下载媒体分片：329 / 468（70.3%）"
    );
    assert_eq!(
        crate::segments::format_trace_line(legacy, false),
        "Downloading media segments: 329 / 468 (70.3%)"
    );
    assert_eq!(
        crate::segments::format_trace_line("media  stage=remuxing (468/468 segments)", true),
        "正在无损混流为 MP4"
    );

    let mut task = demo_workbench_tasks().remove(0);
    task.probe_summary = Some("media stage=downloading (187/468 segs)".into());
    task.trace_logs = (0..30)
        .map(|idx| adm_ipc::TaskTraceEventDto {
            ts_unix_ms: idx,
            line: format!("media  stage=downloading ({idx}/30 segs) ({idx}/30 segments)"),
        })
        .collect();

    let probe = UiTestHarness::mount(ProbeCommandBar::new(task.clone()), Size::new(800.0, 120.0));
    assert!(
        probe
            .rendered_texts()
            .join("\n")
            .contains("media stage=downloading (187/468 segs)")
    );

    let zh = UiTestHarness::mount(
        TraceTerminalCard::new(task.clone(), true),
        Size::new(800.0, 800.0),
    );
    let zh_out = zh.rendered_texts().join("\n");
    assert!(zh_out.contains("运行日志"));
    assert!(zh_out.contains("共 30 条 · 全部显示"));
    assert!(zh_out.contains("正在下载媒体分片：0 / 30（0.0%）"));
    assert!(zh_out.contains("正在下载媒体分片：29 / 30（96.7%）"));
    assert!(!zh_out.contains("media  stage="));

    let en = UiTestHarness::mount(
        TraceTerminalCard::new(task, false),
        Size::new(800.0, 800.0),
    );
    let en_out = en.rendered_texts().join("\n");
    assert!(en_out.contains("Activity log"));
    assert!(en_out.contains("30 entries · all shown"));
    assert!(en_out.contains("Downloading media segments: 29 / 30 (96.7%)"));
}
