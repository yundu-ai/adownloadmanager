use std::collections::{BTreeMap, HashMap};

use adm_desktop_core::i18n::Language;
use adm_desktop_core::state::DesktopState;
use adm_desktop_core::window_types::WindowKey;
use adm_ipc::{
    ConflictPolicy, DownloadOfferDto, MessageBody, OfferAction, TaskCompletionAction, TaskStatusDto,
};
use ironside_core::component::{DropPayload, Event, ExternalDropEvent, ExternalDropKind};
use ironside_core::geometry::Size;
use ironside_platform::WindowHandle;
use ironside_widget::UiTestHarness;

use crate::context::AppCtx;
use crate::ipc::IpcHandle;
use crate::ui::kit::click_text;
use crate::windows::complete::CompleteWindow;
use crate::windows::drop_target::DropTargetWindow;
use crate::windows::manager::{WindowManager, build_child_window_config};
use crate::windows::offer::OfferWindow;
use crate::windows::progress::{ProgressWindow, format_progress_window_title};

fn sample_task(id: &str, status: &str, done: u64) -> TaskStatusDto {
    TaskStatusDto {
        task_id: id.into(),
        url: "https://cdn.example.com/archive.iso".into(),
        filename: "archive.iso".into(),
        output_path: "/tmp/archive.iso".into(),
        category: "Archives".into(),
        queue_id: "main".into(),
        queue_order: 0,
        task_kind: "direct".into(),
        downloaded_bytes: done,
        total_bytes: Some(1000),
        speed_bps: 4096,
        active_workers: 4,
        total_splits: 4,
        status: status.into(),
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
fn child_window_configs_and_manager_dedup_match_os_window_requirements() {
    let mut st = DesktopState::default();
    st.tasks
        .insert("t1".into(), sample_task("t1", "downloading", 500));

    let drop_cfg = build_child_window_config(&WindowKey::DropTarget, &st, false);
    assert!(drop_cfg.always_on_top);
    assert!(!drop_cfg.decorations);
    assert!(!drop_cfg.resizable);

    let prog_cfg = build_child_window_config(&WindowKey::Progress("t1".into()), &st, true);
    assert!(prog_cfg.start_minimized);
    assert!(prog_cfg.title.contains("archive.iso"));

    let offer_cfg = build_child_window_config(&WindowKey::Offer("o1".into()), &st, false);
    assert!(offer_cfg.always_on_top);
    assert!(offer_cfg.min_width.is_some());

    let mut mgr = WindowManager::new();
    mgr.track(WindowKey::DropTarget, WindowHandle(2));
    assert!(mgr.is_open(&WindowKey::DropTarget));
    assert_eq!(mgr.open_count(), 1);
    mgr.on_window_closed(WindowHandle(2));
    assert!(!mgr.is_open(&WindowKey::DropTarget));
    assert_eq!(mgr.open_count(), 0);
}

#[test]
fn all_four_child_windows_render_and_dispatch_expected_ipc_via_ui_test_harness() {
    let mut st = DesktopState::default();
    st.pending_offers.push(DownloadOfferDto {
        offer_id: "off-1".into(),
        browser_download_id: Some(7),
        url: "https://cdn.example.com/setup.pkg".into(),
        filename: "setup.pkg".into(),
        mime: Some("application/octet-stream".into()),
        file_size: Some(10_485_760),
        supports_range: Some(true),
        category: "Programs".into(),
        save_dir: "/tmp".into(),
        queue_id: "main".into(),
        conflict_policy: ConflictPolicy::AutoRename,
        referer: None,
        method: "GET".into(),
        created_at: 0,
        prefetched_bytes: 0,
        prefetch_status: None,
        is_media_stream: false,
        media_mode: None,
        plugin_metadata: BTreeMap::new(),
    });
    st.tasks
        .insert("t1".into(), sample_task("t1", "downloading", 500));
    st.tasks
        .insert("t2".into(), sample_task("t2", "completed", 1000));

    let (ipc, log) = IpcHandle::recorded();
    let ctx = AppCtx::for_test(st, ipc);

    // 1. Download Offer window -> StartNow emits RespondDownloadOffer
    let mut ho = UiTestHarness::mount(
        OfferWindow::new(ctx.clone(), "off-1".into()),
        Size::new(520.0, 480.0),
    );
    assert!(ho.rendered_texts().iter().any(|t| t.contains("setup.pkg")));
    click_text(&mut ho, ctx.strings().dialogs.start_now);
    assert!(log.lock().unwrap().iter().any(|m| matches!(
        m,
        MessageBody::RespondDownloadOffer { offer_id, action: OfferAction::StartNow, .. }
        if offer_id == "off-1"
    )));

    // 2. Floating Drop Target window -> ExternalDrop emits OfferDownload
    let mut hd = UiTestHarness::mount(DropTargetWindow::new(ctx.clone()), Size::new(240.0, 176.0));
    let root_id = hd.runtime().widget_tree().unwrap().root().id();
    hd.runtime_mut()
        .dispatch_event(Event::ExternalDrop(ExternalDropEvent {
            widget_id: root_id,
            kind: ExternalDropKind::Drop {
                payload: DropPayload::Url("https://cdn.example.com/dropped.tar.gz".into()),
                position: (40.0, 40.0),
            },
        }))
        .unwrap();
    hd.update();
    assert!(log.lock().unwrap().iter().any(|m| matches!(
        m,
        MessageBody::OfferDownload(req) if req.url == "https://cdn.example.com/dropped.tar.gz"
    )));

    // 3. Independent Progress window -> Pause emits CancelTask + title formatting
    let mut hp = UiTestHarness::mount(
        ProgressWindow::new(ctx.clone(), "t1".into()),
        Size::new(480.0, 340.0),
    );
    assert!(
        format_progress_window_title(ctx.state.get().tasks.get("t1"), Language::En)
            .contains("50.0%")
    );
    click_text(&mut hp, ctx.strings().windows.progress_pause_btn);
    assert!(log.lock().unwrap().iter().any(|m| matches!(
        m,
        MessageBody::CancelTask { task_id } if task_id == "t1"
    )));

    // 4. Download Complete window -> Open File emits OpenTaskFile
    let mut hc = UiTestHarness::mount(
        CompleteWindow::new(ctx.clone(), "t2".into()),
        Size::new(460.0, 280.0),
    );
    click_text(&mut hc, ctx.strings().windows.complete_open_file);
    assert!(log.lock().unwrap().iter().any(|m| matches!(
        m,
        MessageBody::OpenTaskFile { task_id } if task_id == "t2"
    )));
}
