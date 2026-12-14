use adm_ipc::batch_io::{expand_batch_pattern, parse_import_file, DEFAULT_MAX_BATCH_ITEMS};
use adm_ipc::{
    CategoryRule, MessageBody, QueueCompletionAction, QueueDto, QueueScheduleDto, QueueType,
    TaskStatusDto,
};
use dioxus::prelude::*;
use std::collections::HashMap;

use super::import_tab::transfer_entry_to_batch_item;
use super::pattern_tab::build_pattern_batch_items;
use crate::app::{IpcHandle, ShellRoot};
use crate::i18n::Language;
use crate::prefs::DesktopUiPrefs;
use crate::state::{ActiveDialog, BatchIoTab, DesktopState};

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

fn batch_io_fixture(lang: Language) -> DesktopState {
    let mut prefs = DesktopUiPrefs::default();
    prefs.language = lang.code().to_string();
    let mut st = DesktopState::from_prefs(prefs, false);

    st.apply_message(MessageBody::CategoryList {
        categories: vec![CategoryRule {
            id: "images".into(),
            name: "Images".into(),
            extensions: vec!["jpg".into(), "png".into()],
            domain_patterns: vec![],
            save_dir: "/tmp/Images".into(),
            sort_order: 1,
        }],
    });
    st.apply_message(MessageBody::QueueList {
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
    st.apply_message(MessageBody::TaskList {
        tasks: vec![TaskStatusDto {
            task_id: "t-1".into(),
            url: "https://cdn.example.org/file.zip".into(),
            filename: "file.zip".into(),
            output_path: "/tmp/file.zip".into(),
            category: "Images".into(),
            queue_id: "main".into(),
            queue_order: 0,
            task_kind: "file".into(),
            downloaded_bytes: 100,
            total_bytes: Some(200),
            speed_bps: 0,
            active_workers: 0,
            total_splits: 1,
            status: "completed".into(),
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
        }],
    });
    st.select_single("t-1");
    st
}

#[test]
fn reuses_adm_ipc_batch_io_and_preserves_ef2_metadata_and_credentials() {
    let urls = expand_batch_pattern(
        "https://cdn.example.org/ch[01-03:2]_[a-b].png",
        DEFAULT_MAX_BATCH_ITEMS,
    )
    .expect("cartesian pattern expansion");
    assert_eq!(
        urls,
        vec![
            "https://cdn.example.org/ch01_a.png",
            "https://cdn.example.org/ch01_b.png",
            "https://cdn.example.org/ch03_a.png",
            "https://cdn.example.org/ch03_b.png",
        ]
    );

    let items = build_pattern_batch_items(&urls, "https://example.org/gallery", "alice", "s3cr3t");
    assert_eq!(items.len(), 4);
    assert_eq!(items[0].referer.as_deref(), Some("https://example.org/gallery"));
    assert_eq!(items[0].username.as_deref(), Some("alice"));
    assert_eq!(items[0].password.as_deref(), Some("s3cr3t"));

    // Oversized pattern (>10,000) returns explicit error
    assert!(expand_batch_pattern("https://ex.org/[00001-20000].bin", DEFAULT_MAX_BATCH_ITEMS).is_err());

    // `.ef2` import preserves every metadata field into BatchDownloadItem
    let ef2 = "<\nhttps://files.example.org/secret.tar\nfilename: custom.tar\nreferer: https://files.example.org/\ncookie: sid=xyz\nUser-Agent: ADM/1.0\nusername: bob\npassword: pw\ndescription: Nightly dump\n>\n";
    let entries = parse_import_file(ef2, Some("export.ef2")).expect("parse ef2");
    assert_eq!(entries.len(), 1);
    let mapped = transfer_entry_to_batch_item(entries[0].clone());
    assert_eq!(mapped.filename.as_deref(), Some("custom.tar"));
    assert_eq!(mapped.referer.as_deref(), Some("https://files.example.org/"));
    assert_eq!(mapped.cookies.as_deref(), Some("sid=xyz"));
    assert_eq!(mapped.user_agent.as_deref(), Some("ADM/1.0"));
    assert_eq!(mapped.username.as_deref(), Some("bob"));
    assert_eq!(mapped.password.as_deref(), Some("pw"));
    assert_eq!(mapped.description.as_deref(), Some("Nightly dump"));
}

#[test]
fn ssr_renders_all_three_batch_io_tabs_and_topbar_buttons_bilingually() {
    for (lang, pattern_title, import_btn, export_btn) in [
        (Language::ZhCn, "批量通配生成与导入导出", "选择 .txt / .ef2 文件…", "生成导出内容"),
        (
            Language::En,
            "Batch Pattern &#38; .txt / .ef2 Import/Export",
            "Open .txt / .ef2 File…",
            "Generate Export",
        ),
    ] {
        // 1. Pattern Tab + both Batch I/O and Clipboard Import buttons reachable from TopBar
        let mut st = batch_io_fixture(lang);
        st.open_dialog(ActiveDialog::BatchIo {
            initial_tab: BatchIoTab::Pattern,
        });
        let pat_html = render_shell(st.clone());
        assert!(pat_html.contains(r#"data-testid="btn-batch-io""#));
        assert!(pat_html.contains(r#"data-testid="btn-batch-clipboard""#));
        assert!(pat_html.contains(r#"data-testid="dialog-batch-io""#));
        assert!(pat_html.contains(pattern_title));
        assert!(pat_html.contains(r#"data-testid="batch-tab-pattern""#));
        assert!(pat_html.contains(r#"data-testid="input-batch-pattern""#));
        assert!(pat_html.contains(r#"data-testid="batch-pattern-preview""#));
        assert!(pat_html.contains(r#"data-testid="input-batch-referer""#));
        assert!(pat_html.contains(r#"data-testid="input-batch-username""#));
        assert!(pat_html.contains(r#"data-testid="input-batch-password""#));
        assert!(pat_html.contains(r#"data-testid="select-batch-pattern-category""#));
        assert!(pat_html.contains(r#"data-testid="select-batch-pattern-queue""#));
        assert!(pat_html.contains(r#"data-testid="btn-submit-batch-pattern""#));

        // 2. Import (.txt / .ef2) Tab
        st.open_dialog(ActiveDialog::BatchIo {
            initial_tab: BatchIoTab::Import,
        });
        let imp_html = render_shell(st.clone());
        assert!(imp_html.contains(r#"data-testid="batch-tab-import""#));
        assert!(imp_html.contains(r#"data-testid="btn-pick-import-file""#));
        assert!(imp_html.contains(import_btn));
        assert!(imp_html.contains(r#"data-testid="input-batch-import-text""#));
        assert!(imp_html.contains(r#"data-testid="btn-import-select-all""#));
        assert!(imp_html.contains(r#"data-testid="btn-import-select-none""#));
        assert!(imp_html.contains(r#"data-testid="btn-submit-batch-import""#));

        // 3. Export (.ef2 / .txt) Tab
        st.open_dialog(ActiveDialog::BatchIo {
            initial_tab: BatchIoTab::Export,
        });
        let exp_html = render_shell(st);
        assert!(exp_html.contains(r#"data-testid="batch-tab-export""#));
        assert!(exp_html.contains(r#"data-testid="btn-export-scope-all""#));
        assert!(exp_html.contains(r#"data-testid="btn-export-scope-selected""#));
        assert!(exp_html.contains(r#"data-testid="btn-export-scope-queue""#));
        assert!(exp_html.contains(r#"data-testid="btn-export-fmt-ef2""#));
        assert!(exp_html.contains(r#"data-testid="btn-export-fmt-txt""#));
        assert!(exp_html.contains(r#"data-testid="btn-generate-export""#));
        assert!(exp_html.contains(export_btn));
        assert!(exp_html.contains(r#"data-testid="batch-export-preview""#));
        assert!(exp_html.contains(r#"data-testid="btn-save-export-file""#));
        assert!(exp_html.contains(r#"data-testid="btn-copy-export""#));
    }
}
