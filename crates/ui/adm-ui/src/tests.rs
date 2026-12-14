use std::collections::HashMap;

use adm_ipc::{MessageBody, SegmentDto, TaskStatusDto, TaskTraceEventDto, TaskTracePayload};
use dioxus::prelude::*;

use crate::{MobileShellRoot, TransportHandle, WorkbenchAppState};

#[derive(Clone)]
struct Seed(WorkbenchAppState);

impl PartialEq for Seed {
    fn eq(&self, _other: &Self) -> bool {
        false
    }
}

#[component]
fn MobileHarness(seed: Seed) -> Element {
    let state = use_signal(move || seed.0.clone());
    rsx! {
        MobileShellRoot { state, ipc: TransportHandle::noop() }
    }
}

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
                    id: 1, start: 0, current: 250, end: 250, state: "completed".into(),
                    detail_state: "completed".into(), downloaded_bytes: 250, speed_bps: 0,
                    stolen_from: None, worker_id: Some(1),
                },
                SegmentDto {
                    id: 2, start: 250, current: 500, end: 500, state: "completed".into(),
                    detail_state: "completed".into(), downloaded_bytes: 250, speed_bps: 0,
                    stolen_from: None, worker_id: Some(2),
                },
                SegmentDto {
                    id: 3, start: 500, current: 620, end: 655, state: "active".into(),
                    detail_state: "receiving".into(), downloaded_bytes: 120, speed_bps: 1_468_006,
                    stolen_from: None, worker_id: Some(3),
                },
                SegmentDto {
                    id: 5, start: 655, current: 745, end: 750, state: "active".into(),
                    detail_state: "receiving".into(), downloaded_bytes: 90, speed_bps: 20_552_089,
                    stolen_from: Some(3), worker_id: Some(1),
                },
                SegmentDto {
                    id: 4, start: 750, current: 1000, end: 1000, state: "completed".into(),
                    detail_state: "completed".into(), downloaded_bytes: 250, speed_bps: 0,
                    stolen_from: None, worker_id: Some(4),
                },
            ],
            protocol_label: Some("HTTP/2".into()),
            probe_summary: Some("206 Partial Content (ETag verified)".into()),
            trace_logs: vec![
                TaskTraceEventDto { ts_unix_ms: 1, line: "sched  W1 bisected W3 at 65.5% (4 KiB)".into() },
                TaskTraceEventDto { ts_unix_ms: 2, line: "worker W1->Steal at 19.6 MB/s (96.4%)".into() },
                TaskTraceEventDto { ts_unix_ms: 3, line: "ckpt   atomic .adm.json updated".into() },
                TaskTraceEventDto { ts_unix_ms: 4, line: "hash   streaming SHA-256 armed".into() },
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
fn ssr_renders_official_workbench_segments_and_live_trace() {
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

    let html = dioxus_ssr::render_element(rsx! {
        MobileHarness { seed: Seed(state) }
    });

    assert!(html.contains("linux-6.12-arm64.tar.xz"));
    assert!(html.contains("206 Partial Content (ETag verified)"));
    assert!(html.contains("W1*"));
    assert!(html.contains("W1→Steal"));
    assert!(html.contains("sched  W1 bisected W3 at 65.5% (4 KiB)"));
    assert!(html.contains("data-platform=\"harmonyos_next\""));
}
