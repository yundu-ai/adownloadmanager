use super::*;
use crate::i18n::Language;
use crate::prefs::{DesktopUiPrefs, ThemeMode};
use crate::windows::complete::CompleteWindow;
use crate::windows::drop_target::DropTargetWindow;
use crate::windows::offer::{
    find_matching_duplicate, is_zip_offer, prefetch_progress_pct, OfferWindow,
};
use crate::windows::progress::{format_progress_window_title, ProgressWindow};
use adm_ipc::{
    CategoryRule, ConflictPolicy, DownloadOfferDto, MessageBody, OfferAction,
    QueueCompletionAction, QueueDto, QueueScheduleDto, QueueType, SegmentDto, TaskCompletionAction,
    TaskStatusDto,
};
use std::collections::HashMap;

fn rich_state(lang: Language) -> DesktopState {
    let mut prefs = DesktopUiPrefs::default();
    prefs.language = lang.code().to_string();
    prefs.progress_start_minimized = true;
    let mut state = DesktopState::from_prefs(prefs, false);
    state.ui.theme = if lang == Language::En {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };

    state.apply_message(MessageBody::CategoryList {
        categories: vec![
            CategoryRule {
                id: "cat-zip".into(),
                name: "Compressed".into(),
                extensions: vec!["zip".into()],
                domain_patterns: vec![],
                save_dir: "/tmp/Archives".into(),
                sort_order: 1,
            },
            CategoryRule {
                id: "cat-vid".into(),
                name: "Video".into(),
                extensions: vec!["mp4".into()],
                domain_patterns: vec![],
                save_dir: "/tmp/Videos".into(),
                sort_order: 2,
            },
        ],
    });

    state.apply_message(MessageBody::QueueList {
        queues: vec![QueueDto {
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
        }],
    });

    state.apply_message(MessageBody::DownloadOfferPending {
        offer: DownloadOfferDto {
            offer_id: "offer-zip-1".into(),
            browser_download_id: Some(42),
            url: "https://releases.example.com/sdk-v3.zip?token=xyz".into(),
            filename: "sdk-v3.zip".into(),
            mime: Some("application/zip".into()),
            file_size: Some(64 * 1024 * 1024),
            supports_range: Some(true),
            category: "Compressed".into(),
            save_dir: "/tmp/Archives".into(),
            queue_id: "main".into(),
            conflict_policy: ConflictPolicy::AutoRename,
            referer: Some("https://releases.example.com/".into()),
            method: "GET".into(),
            created_at: 100,
            prefetched_bytes: 8 * 1024 * 1024,
            prefetch_status: Some("prefetching".into()),
            is_media_stream: false,
            media_mode: None,
            plugin_metadata: Default::default(),
        },
    });

    state.apply_message(MessageBody::DuplicateUrlDetected {
        pending_id: "dup-42".into(),
        url: "https://releases.example.com/sdk-v3.zip?token=xyz".into(),
        existing_task_id: "task-done".into(),
        existing_filename: "sdk-v3.zip".into(),
        existing_status: "completed".into(),
        existing_output_path: "/tmp/Archives/sdk-v3.zip".into(),
        suggested_filename: "sdk-v3 (1).zip".into(),
        browser_download_id: Some(42),
    });

    state.apply_message(MessageBody::TaskList {
        tasks: vec![
            TaskStatusDto {
                task_id: "task-dl".into(),
                url: "https://mirror.example.org/ubuntu-24.04.iso".into(),
                filename: "ubuntu-24.04.iso".into(),
                output_path: "/tmp/Downloads/ubuntu-24.04.iso".into(),
                category: "Programs".into(),
                queue_id: "main".into(),
                queue_order: 0,
                task_kind: "file".into(),
                downloaded_bytes: 512 * 1024 * 1024,
                total_bytes: Some(1024 * 1024 * 1024),
                speed_bps: 12 * 1024 * 1024,
                active_workers: 4,
                total_splits: 4,
                status: "downloading".into(),
                speed_limit_bps: Some(2 * 1024 * 1024),
                completion_action: TaskCompletionAction::RevealInFolder,
                created_at: 100,
                last_attempt_at: Some(120),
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
                segments: vec![
                    SegmentDto {
                        id: 0,
                        start: 0,
                        current: 256 * 1024 * 1024,
                        end: 512 * 1024 * 1024 - 1,
                        state: "active".into(),
                        detail_state: "receiving".into(),
                        downloaded_bytes: 256 * 1024 * 1024,
                        speed_bps: 6 * 1024 * 1024,
                        stolen_from: None,
                        worker_id: None,
                    },
                    SegmentDto {
                        id: 1,
                        start: 512 * 1024 * 1024,
                        current: 768 * 1024 * 1024,
                        end: 1024 * 1024 * 1024 - 1,
                        state: "active".into(),
                        detail_state: "receiving".into(),
                        downloaded_bytes: 256 * 1024 * 1024,
                        speed_bps: 6 * 1024 * 1024,
                        stolen_from: None,
                        worker_id: None,
                    },
                ],
                protocol_label: None,
                probe_summary: None,
                trace_logs: vec![],
            },
            TaskStatusDto {
                task_id: "task-live".into(),
                url: "https://live.example.tv/stream.m3u8".into(),
                filename: "keynote-live.mp4".into(),
                output_path: "/tmp/Videos/keynote-live.mp4".into(),
                category: "Video".into(),
                queue_id: "main".into(),
                queue_order: 1,
                task_kind: "media".into(),
                downloaded_bytes: 120 * 1024 * 1024,
                total_bytes: None,
                speed_bps: 3 * 1024 * 1024,
                active_workers: 1,
                total_splits: 1,
                status: "recording".into(),
                speed_limit_bps: None,
                completion_action: TaskCompletionAction::None,
                created_at: 200,
                last_attempt_at: None,
                retry_count: 0,
                ignore_quota: false,
                force_sync_without_validator: false,
                is_live_recording: true,
                recorded_duration_secs: 645,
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
                task_id: "task-done".into(),
                url: "https://releases.example.com/sdk-v3.zip".into(),
                filename: "sdk-v3.zip".into(),
                output_path: "/tmp/Archives/sdk-v3.zip".into(),
                category: "Compressed".into(),
                queue_id: "main".into(),
                queue_order: 2,
                task_kind: "file".into(),
                downloaded_bytes: 64 * 1024 * 1024,
                total_bytes: Some(64 * 1024 * 1024),
                speed_bps: 0,
                active_workers: 0,
                total_splits: 4,
                status: "completed".into(),
                speed_limit_bps: None,
                completion_action: TaskCompletionAction::None,
                created_at: 50,
                last_attempt_at: Some(90),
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
fn ssr_renders_offer_window_with_prefetch_zip_and_inline_duplicate_in_zh_and_en() {
    for (lang, expected_title, expected_zip, expected_start) in [
        (Language::ZhCn, "确认下载信息", "预览 ZIP 内容", "立即开始"),
        (Language::En, "Download Offer", "Preview ZIP", "Start Now"),
    ] {
        let bridge = WindowBridge::for_test(rich_state(lang));
        let html = dioxus_ssr::render_element(rsx! {
            OfferWindow { bridge, offer_id: "offer-zip-1".to_string() }
        });

        assert!(html.contains(r#"data-testid="window-offer""#));
        assert!(html.contains(expected_title));
        assert!(html.contains(expected_zip));
        assert!(html.contains(expected_start));
        assert!(html.contains(r#"data-testid="offer-prefetch-box""#));
        assert!(html.contains(r#"data-testid="offer-zip-section""#));
        assert!(html.contains(r#"data-testid="offer-inline-duplicate""#));
        assert!(html.contains(r#"data-testid="btn-offer-dup-open""#));
        assert!(html.contains(r#"data-testid="btn-offer-dup-overwrite""#));
        assert!(html.contains(r#"data-testid="btn-offer-dup-as-new""#));
        assert!(html.contains("sdk-v3.zip"));
    }

    assert!(is_zip_offer("archive.ZIP", "https://example.com/a"));
    assert!(is_zip_offer("download", "https://example.com/pkg.zip?sig=1"));
    assert!(!is_zip_offer("video.mp4", "https://example.com/video.mp4"));
    assert!((prefetch_progress_pct(8 * 1024 * 1024, Some(64 * 1024 * 1024), 32) - 25.0).abs() < 0.01);

    let st = rich_state(Language::En);
    assert!(find_matching_duplicate(&st.pending_offers[0], &st.pending_duplicates).is_some());
}

#[test]
fn ssr_renders_floating_drop_target_window_in_zh_and_en() {
    for (lang, expected_title, expected_hint, expected_submit) in [
        (
            Language::ZhCn,
            "ADM 拖放篮",
            "拖入网页链接或 .url / .webloc / .txt",
            "添加",
        ),
        (
            Language::En,
            "ADM Drop Target",
            "Drop links or .url / .webloc / .txt",
            "Add",
        ),
    ] {
        let bridge = WindowBridge::for_test(rich_state(lang));
        let html = dioxus_ssr::render_element(rsx! {
            DropTargetWindow { bridge }
        });

        assert!(html.contains(r#"data-testid="window-drop-target""#));
        assert!(html.contains(r#"data-testid="drop-target-zone""#));
        assert!(html.contains(r#"data-testid="drop-url-input""#));
        assert!(html.contains(r#"data-testid="btn-drop-paste""#));
        assert!(html.contains(expected_title));
        assert!(html.contains(expected_hint));
        assert!(html.contains(expected_submit));
    }
}

#[test]
fn ssr_renders_progress_window_standard_and_live_recording_in_zh_and_en() {
    for (lang, expected_pin, expected_stop_live, expected_min) in [
        (Language::ZhCn, "窗口置顶", "停止并保存", "自动弹出时最小化"),
        (Language::En, "Always on top", "Stop &#38; Save", "Start minimized"),
    ] {
        let st = rich_state(lang);
        assert_eq!(
            format_progress_window_title(&st.tasks["task-dl"], lang),
            "50.0% — ubuntu-24.04.iso"
        );
        assert_eq!(
            format_progress_window_title(&st.tasks["task-live"], lang),
            "LIVE — keynote-live.mp4"
        );

        let bridge_dl = WindowBridge::for_test(st.clone());
        let dl_html = dioxus_ssr::render_element(rsx! {
            ProgressWindow { bridge: bridge_dl, task_id: "task-dl".to_string() }
        });
        assert!(dl_html.contains(r#"data-testid="window-progress""#));
        assert!(dl_html.contains(r#"data-testid="inspector-segment-bar""#));
        assert!(dl_html.contains(r#"data-testid="btn-toggle-connections""#));
        assert!(dl_html.contains(r#"data-testid="btn-progress-pin""#));
        assert!(dl_html.contains(r#"data-testid="btn-progress-pause""#));
        assert!(dl_html.contains(r#"data-testid="btn-progress-cancel""#));
        assert!(dl_html.contains("ubuntu-24.04.iso"));
        assert!(dl_html.contains("50.0%"));
        assert!(dl_html.contains(expected_pin));
        assert!(dl_html.contains(expected_min));

        let bridge_live = WindowBridge::for_test(st);
        let live_html = dioxus_ssr::render_element(rsx! {
            ProgressWindow { bridge: bridge_live, task_id: "task-live".to_string() }
        });
        assert!(live_html.contains(r#"data-testid="progress-live-recording""#));
        assert!(live_html.contains(r#"data-testid="btn-progress-stop-live""#));
        assert!(live_html.contains("keynote-live.mp4"));
        assert!(live_html.contains("10m 45s"));
        assert!(live_html.contains(expected_stop_live));
    }
}

#[test]
fn ssr_renders_complete_window_with_open_with_and_draggable_file_chip_in_zh_and_en() {
    for (lang, expected_title, expected_open_with, expected_drag) in [
        (Language::ZhCn, "下载完成", "打开方式…", "可拖拽文件把手"),
        (Language::En, "Download Complete", "Open With…", "Drag file out"),
    ] {
        let bridge = WindowBridge::for_test(rich_state(lang));
        let html = dioxus_ssr::render_element(rsx! {
            CompleteWindow { bridge, task_id: "task-done".to_string() }
        });

        assert!(html.contains(r#"data-testid="window-complete""#));
        assert!(html.contains(r#"data-testid="complete-drag-chip""#));
        assert!(html.contains(r#"draggable="true""#));
        assert!(html.contains(
            r#"data-download-url="application/zip:sdk-v3.zip:file:///tmp/Archives/sdk-v3.zip""#
        ));
        assert!(html.contains(r#"data-file-uri="file:///tmp/Archives/sdk-v3.zip""#));
        assert!(html.contains(r#"data-testid="btn-complete-open-file""#));
        assert!(html.contains(r#"data-testid="btn-complete-open-with""#));
        assert!(html.contains(r#"data-testid="btn-complete-reveal""#));
        assert!(html.contains(r#"data-testid="complete-checksum-badge""#));
        assert!(html.contains(expected_title));
        assert!(html.contains(expected_open_with));
        assert!(html.contains(expected_drag));
    }
}

#[test]
fn reducer_emits_window_lifecycle_triggers_for_offers_progress_and_completion_only_on_transitions() {
    let mut state = DesktopState::default();

    // Initial hydration of an already-completed task must NOT open a complete window.
    let init_done = state.apply_message(MessageBody::TaskList {
        tasks: vec![rich_state(Language::En).tasks.remove("task-done").unwrap()],
    });
    assert!(init_done.completed_task_ids.is_empty());

    // Task entering "downloading" emits started_progress_task_ids once.
    let start_out = state.apply_message(MessageBody::TaskProgress {
        task_id: "t-live-1".into(),
        url: "https://example.com/a.iso".into(),
        filename: "a.iso".into(),
        output_path: "/tmp/a.iso".into(),
        downloaded_bytes: 100,
        total_bytes: Some(1000),
        speed_bps: 100,
        active_workers: 2,
        total_splits: 2,
        status: "downloading".into(),
        is_live_recording: false,
        recorded_duration_secs: 0,
        segments: vec![],
    });
    assert_eq!(start_out.started_progress_task_ids, vec!["t-live-1".to_string()]);
    assert!(start_out.completed_task_ids.is_empty());

    // Subsequent downloading progress ticks do NOT re-emit started_progress_task_ids.
    let mid_out = state.apply_message(MessageBody::TaskProgress {
        task_id: "t-live-1".into(),
        url: "https://example.com/a.iso".into(),
        filename: "a.iso".into(),
        output_path: "/tmp/a.iso".into(),
        downloaded_bytes: 600,
        total_bytes: Some(1000),
        speed_bps: 100,
        active_workers: 2,
        total_splits: 2,
        status: "downloading".into(),
        is_live_recording: false,
        recorded_duration_secs: 0,
        segments: vec![],
    });
    assert!(mid_out.started_progress_task_ids.is_empty());

    // Transition active -> completed emits completed_task_ids once.
    let done_out = state.apply_message(MessageBody::TaskProgress {
        task_id: "t-live-1".into(),
        url: "https://example.com/a.iso".into(),
        filename: "a.iso".into(),
        output_path: "/tmp/a.iso".into(),
        downloaded_bytes: 1000,
        total_bytes: Some(1000),
        speed_bps: 0,
        active_workers: 0,
        total_splits: 2,
        status: "completed".into(),
        is_live_recording: false,
        recorded_duration_secs: 0,
        segments: vec![],
    });
    assert_eq!(done_out.completed_task_ids, vec!["t-live-1".to_string()]);

    // Offer pending -> opened_offer_ids; Offer resolved -> resolved_offer_ids.
    let offer_dto = rich_state(Language::En).pending_offers.remove(0);
    let open_off = state.apply_message(MessageBody::DownloadOfferPending { offer: offer_dto });
    assert_eq!(open_off.opened_offer_ids, vec!["offer-zip-1".to_string()]);

    let close_off = state.apply_message(MessageBody::DownloadOfferResolved {
        offer_id: "offer-zip-1".into(),
        browser_download_id: Some(42),
        accepted: false,
        action: OfferAction::Reject,
        task_id: None,
        reason: None,
    });
    assert_eq!(close_off.resolved_offer_ids, vec!["offer-zip-1".to_string()]);
}
