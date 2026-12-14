use adm_ipc::{
    CategoryRule, MessageBody, QueueCompletionAction, QueueDto, QueueScheduleDto, QueueType,
    SegmentDto, TaskStatusDto,
};
use dioxus::prelude::*;
use std::collections::HashMap;

use crate::app::{IpcHandle, ShellRoot};
use crate::components::tasks::context_menu::{ContextMenuState, TaskContextMenu};
use crate::i18n::Language;
use crate::prefs::{DesktopUiPrefs, ALL_TABLE_COLUMNS};
use crate::state::{ActiveDialog, DesktopState, DuplicateUrlPending};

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

#[component]
fn ContextMenuHarness(initial: HarnessState, task_id: String) -> Element {
    let state = use_signal(move || initial.0.clone());
    let menu = use_signal(move || {
        Some(ContextMenuState {
            task_id: task_id.clone(),
            x: 120.0,
            y: 160.0,
        })
    });
    rsx! {
        TaskContextMenu { state, ipc: IpcHandle::noop(), menu_state: menu }
    }
}

fn render_shell(state: DesktopState) -> String {
    dioxus_ssr::render_element(rsx! {
        ShellHarness { initial: HarnessState(state) }
    })
}

fn render_context_menu(state: DesktopState, task_id: &str) -> String {
    dioxus_ssr::render_element(rsx! {
        ContextMenuHarness {
            initial: HarnessState(state),
            task_id: task_id.to_string(),
        }
    })
}

fn fixture_state(lang: Language) -> DesktopState {
    let mut prefs = DesktopUiPrefs::default();
    prefs.language = lang.code().to_string();
    prefs.visible_columns = ALL_TABLE_COLUMNS.iter().map(|s| (*s).to_string()).collect();
    prefs.push_url_history("https://mirror.example.org/releases/app-2.0.zip");
    let mut st = DesktopState::from_prefs(prefs, false);
    st.settings.download_dir = "/tmp/downloads".into();

    st.apply_message(MessageBody::CategoryList {
        categories: vec![
            CategoryRule {
                id: "compressed".into(),
                name: "Compressed".into(),
                extensions: vec!["zip".into(), "tar".into()],
                domain_patterns: vec![],
                save_dir: "/tmp/downloads/Compressed".into(),
                sort_order: 1,
            },
            CategoryRule {
                id: "video".into(),
                name: "Video".into(),
                extensions: vec!["mp4".into()],
                domain_patterns: vec![],
                save_dir: "/tmp/downloads/Video".into(),
                sort_order: 2,
            },
        ],
    });

    st.apply_message(MessageBody::QueueList {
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
                queue_id: "sync-1".into(),
                name: "Nightly Sync".into(),
                queue_type: QueueType::Sync,
                max_concurrent: 2,
                running: false,
                sync_interval_mins: 30,
                retry_interval_secs: 30,
                max_retries: 5,
                schedule: QueueScheduleDto::default(),
                completion_action: QueueCompletionAction::None,
                completion_command: None,
                force_shutdown: false,
            },
        ],
    });

    st.apply_message(MessageBody::TaskList {
        tasks: vec![
            TaskStatusDto {
                task_id: "t-zip".into(),
                url: "https://mirror.example.org/releases/app-2.0.zip".into(),
                filename: "app-2.0.zip".into(),
                output_path: "/tmp/downloads/Compressed/app-2.0.zip".into(),
                category: "Compressed".into(),
                queue_id: "main".into(),
                queue_order: 0,
                task_kind: "file".into(),
                downloaded_bytes: 500_000,
                total_bytes: Some(1_000_000),
                speed_bps: 256_000,
                active_workers: 2,
                total_splits: 3,
                status: "downloading".into(),
                speed_limit_bps: Some(512 * 1024),
                completion_action: Default::default(),
                created_at: 1_768_516_245,
                last_attempt_at: Some(1_768_516_300),
                retry_count: 1,
                ignore_quota: true,
                force_sync_without_validator: false,
                is_live_recording: false,
                recorded_duration_secs: 0,
                server_last_modified: None,
                referer: Some("https://mirror.example.org/downloads".into()),
                description: Some("Release archive".into()),
                expected_checksum: Some("sha256:abcdef".into()),
                actual_checksum: Some("sha256:abcdef".into()),
                checksum_status: Some("verified".into()),
                post_process_result: Some("OK".into()),
                awaiting_address_refresh: true,
                headers: HashMap::from([
                    ("User-Agent".into(), "ADM-Test/1.0".into()),
                    ("Accept-Language".into(), "zh-CN".into()),
                ]),
                segments: vec![
                    SegmentDto {
                        id: 0,
                        start: 0,
                        current: 499_999,
                        end: 499_999,
                        state: "done".into(),
                        detail_state: "completed".into(),
                        downloaded_bytes: 500_000,
                        speed_bps: 0,
                        stolen_from: None,
                        worker_id: None,
                    },
                    SegmentDto {
                        id: 1,
                        start: 500_000,
                        current: 750_000,
                        end: 999_999,
                        state: "active".into(),
                        detail_state: "receiving".into(),
                        downloaded_bytes: 250_000,
                        speed_bps: 256_000,
                        stolen_from: None,
                        worker_id: None,
                    },
                ],
                protocol_label: None,
                probe_summary: None,
                trace_logs: vec![],
            },
            TaskStatusDto {
                task_id: "t-live".into(),
                url: "https://live.example.org/stream/index.m3u8".into(),
                filename: "keynote-live.ts".into(),
                output_path: "/tmp/downloads/Video/keynote-live.ts".into(),
                category: "Video".into(),
                queue_id: "main".into(),
                queue_order: 1,
                task_kind: "media".into(),
                downloaded_bytes: 24 * 1024 * 1024,
                total_bytes: None,
                speed_bps: 1024 * 1024,
                active_workers: 1,
                total_splits: 1,
                status: "recording".into(),
                speed_limit_bps: None,
                completion_action: Default::default(),
                created_at: 1_768_516_400,
                last_attempt_at: None,
                retry_count: 0,
                ignore_quota: false,
                force_sync_without_validator: false,
                is_live_recording: true,
                recorded_duration_secs: 185,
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
                task_id: "t-conflict".into(),
                url: "https://files.example.org/dup.iso".into(),
                filename: "dup.iso".into(),
                output_path: "/tmp/downloads/dup.iso".into(),
                category: "Compressed".into(),
                queue_id: "sync-1".into(),
                queue_order: 2,
                task_kind: "file".into(),
                downloaded_bytes: 0,
                total_bytes: Some(4096),
                speed_bps: 0,
                active_workers: 0,
                total_splits: 1,
                status: "conflict".into(),
                speed_limit_bps: None,
                completion_action: Default::default(),
                created_at: 1_768_516_500,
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

    st
}

#[test]
fn ssr_renders_all_13_columns_and_task_context_menu_bilingually() {
    for (lang, expect_col, expect_ctx) in [
        (Language::ZhCn, "上次尝试", "批量修改保存目录"),
        (Language::En, "Last Attempt", "Batch Change Save Directory"),
    ] {
        let mut st = fixture_state(lang);
        st.ui.task_view_mode = crate::prefs::TaskViewMode::Table;
        let html = render_shell(st.clone());

        assert!(html.contains(r#"data-testid="btn-customize-columns""#));
        assert!(html.contains(r#"data-testid="btn-customize-toolbar""#));
        for col in ALL_TABLE_COLUMNS {
            assert!(
                html.contains(&format!(r#"data-col-key="{col}""#)),
                "missing table column {col} for {lang:?}"
            );
        }
        assert!(html.contains(expect_col));
        assert!(html.contains("Release archive"));
        assert!(html.contains("https://mirror.example.org/downloads"));
        assert!(html.contains("adm-inspector-drawer"));
        assert!(!html.contains(r#"class="adm-modal-backdrop""#));

        let ctx_html = render_context_menu(st, "t-zip");
        assert!(ctx_html.contains(r#"data-testid="task-context-menu""#));
        assert!(ctx_html.contains(r#"data-testid="ctx-progress-window""#));
        assert!(ctx_html.contains(r#"data-testid="ctx-properties""#));
        assert!(ctx_html.contains(r#"data-testid="ctx-address-refresh""#));
        assert!(ctx_html.contains(r#"data-testid="ctx-batch-save-dir""#));
        assert!(ctx_html.contains(r#"data-testid="ctx-clear-completed""#));
        assert!(ctx_html.contains(r#"data-testid="ctx-delete-tasks""#));
        assert!(ctx_html.contains(expect_ctx));
    }
}

#[test]
fn ssr_renders_inspector_segments_connections_checksum_zip_live_and_conflict() {
    for (lang, stop_label, verified_label, conflict_label) in [
        (Language::ZhCn, "停止并保存", "校验通过", "自动重命名"),
        (Language::En, "Stop &#38; Save", "Verified", "Auto Rename"),
    ] {
        // 1. Active segmented download with checksum & ZIP preview
        let mut st = fixture_state(lang);
        st.select_single("t-zip");
        let html = render_shell(st.clone());
        assert!(html.contains(r#"class="adm-inspector-drawer is-open""#));
        assert!(html.contains(r#"data-testid="inspector-segment-bar""#));
        assert!(html.contains(r#"data-segment-count="2""#));
        assert!(html.contains(r#"data-testid="inspector-connection-table""#));
        assert!(html.contains(r#"data-testid="inspector-quick-controls""#));
        assert!(html.contains(r#"data-testid="inspector-checksum-panel""#));
        assert!(html.contains(verified_label));
        assert!(html.contains("sha256:abcdef"));
        assert!(html.contains(r#"data-testid="inspector-zip-panel""#));
        assert!(html.contains(r#"data-testid="btn-preview-remote-zip""#));
        assert!(html.contains(r#"data-testid="inspector-metadata""#));

        // 2. Live recording task shows Stop & Save banner
        st.select_single("t-live");
        let live_html = render_shell(st.clone());
        assert!(live_html.contains(r#"data-testid="inspector-live-recording""#));
        assert!(live_html.contains(r#"data-testid="btn-stop-live-recording""#));
        assert!(live_html.contains(stop_label));

        // 3. Conflict task shows inline 3-way resolution banner
        st.select_single("t-conflict");
        let conflict_html = render_shell(st);
        assert!(conflict_html.contains(r#"data-testid="inspector-conflict-banner""#));
        assert!(conflict_html.contains(r#"data-testid="btn-conflict-rename""#));
        assert!(conflict_html.contains(conflict_label));
    }
}

#[test]
fn ssr_renders_all_task_dialogs_and_duplicate_modal_bilingually() {
    for (lang, add_title, media_title, prop_title, clip_title, del_check, dup_title) in [
        (
            Language::ZhCn,
            "新建下载任务",
            "流媒体探测与选轨下载",
            "任务属性",
            "从剪贴板批量导入",
            "同时删除磁盘上的本地文件",
            "检测到重复下载链接",
        ),
        (
            Language::En,
            "New Download",
            "Media Stream Probe &#38; Download",
            "Task Properties",
            "Batch Import from Clipboard",
            "Also delete local files from disk",
            "Duplicate Download URL Detected",
        ),
    ] {
        // AddDownload
        let mut st = fixture_state(lang);
        st.open_dialog(ActiveDialog::AddDownload {
            initial_url: Some("https://cdn.example.org/pkg.zip".into()),
        });
        let add_html = render_shell(st.clone());
        assert!(add_html.contains(r#"data-testid="dialog-add-download""#));
        assert!(add_html.contains(add_title));
        assert!(add_html.contains("https://cdn.example.org/pkg.zip"));
        assert!(add_html.contains(r#"data-testid="btn-url-history""#));
        assert!(add_html.contains(r#"data-testid="btn-add-preview-zip""#));
        assert!(add_html.contains(r#"data-testid="btn-toggle-advanced-headers""#));

        // AddMedia
        st.open_dialog(ActiveDialog::AddMedia {
            initial_url: Some("https://live.example.org/master.m3u8".into()),
        });
        let media_html = render_shell(st.clone());
        assert!(media_html.contains(r#"data-testid="dialog-add-media""#));
        assert!(media_html.contains(media_title));
        assert!(media_html.contains(r#"data-testid="btn-probe-media""#));
        assert!(media_html.contains(r#"data-testid="select-remux-backend""#));

        // TaskProperties (echoes non-sensitive headers, checksum/post-process results & address refresh)
        st.open_dialog(ActiveDialog::TaskProperties {
            task_id: "t-zip".into(),
        });
        let prop_html = render_shell(st.clone());
        assert!(prop_html.contains(r#"data-testid="dialog-task-properties""#));
        assert!(prop_html.contains(prop_title));
        assert!(prop_html.contains(r#"data-testid="prop-checksum-postprocess""#));
        assert!(prop_html.contains(r#"data-testid="prop-checksum-status""#));
        assert!(prop_html.contains(r#"data-testid="prop-actual-checksum""#));
        assert!(prop_html.contains("sha256:abcdef"));
        assert!(prop_html.contains(r#"data-testid="prop-post-process-result""#));
        assert!(prop_html.contains(">OK<"));
        assert!(prop_html.contains(r#"data-testid="prop-headers-editor""#));
        assert!(prop_html.contains("ADM-Test/1.0"));
        assert!(prop_html.contains(r#"data-testid="btn-prop-address-refresh""#));
        assert!(prop_html.contains(r#"data-testid="chk-force-sync""#));

        // ClipboardImport
        st.open_dialog(ActiveDialog::ClipboardImport);
        let clip_html = render_shell(st.clone());
        assert!(clip_html.contains(r#"data-testid="dialog-clipboard-import""#));
        assert!(clip_html.contains(clip_title));
        assert!(clip_html.contains(r#"data-testid="btn-read-os-clipboard""#));
        assert!(clip_html.contains(r#"data-testid="clipboard-preview-list""#));

        // BatchSaveDir
        st.open_dialog(ActiveDialog::BatchSaveDir {
            task_ids: vec!["t-zip".into(), "t-live".into()],
        });
        let batch_html = render_shell(st.clone());
        assert!(batch_html.contains(r#"data-testid="dialog-batch-save-dir""#));
        assert!(batch_html.contains(r#"data-testid="input-batch-save-dir""#));

        // DeleteTasks
        st.open_dialog(ActiveDialog::DeleteTasks {
            task_ids: vec!["t-zip".into(), "t-live".into()],
        });
        let del_html = render_shell(st.clone());
        assert!(del_html.contains(r#"data-testid="dialog-delete-tasks""#));
        assert!(del_html.contains(r#"data-testid="chk-delete-local-files""#));
        assert!(del_html.contains(del_check));

        // DuplicateUrlModal (auto-mounted when pending_duplicates is non-empty)
        st.close_dialog();
        st.pending_duplicates.push(DuplicateUrlPending {
            pending_id: "dup-1".into(),
            url: "https://mirror.example.org/releases/app-2.0.zip".into(),
            existing_task_id: "t-zip".into(),
            existing_filename: "app-2.0.zip".into(),
            existing_status: "downloading".into(),
            existing_output_path: "/tmp/downloads/Compressed/app-2.0.zip".into(),
            suggested_filename: "app-2.0 (1).zip".into(),
            browser_download_id: None,
        });
        let dup_html = render_shell(st);
        assert!(dup_html.contains(r#"data-testid="dialog-duplicate-url""#));
        assert!(dup_html.contains(dup_title));
        assert!(dup_html.contains("app-2.0 (1).zip"));
        assert!(dup_html.contains(r#"data-testid="btn-dup-open-existing""#));
        assert!(dup_html.contains(r#"data-testid="btn-dup-overwrite""#));
        assert!(dup_html.contains(r#"data-testid="btn-dup-as-new""#));
        assert!(dup_html.contains(r#"data-testid="btn-dup-cancel""#));
    }
}
