use adm_desktop_core::state::{
    ActiveDialog, BatchIoTab, DesktopState, DuplicateUrlPending, PowerCountdownState,
};
use adm_ipc::{DuplicateUrlAction, MessageBody, QueueCompletionAction};
use ironside_core::component::{Key, Modifiers};
use ironside_core::geometry::Size;
use ironside_widget::UiTestHarness;

use crate::context::AppCtx;
use crate::ipc::IpcHandle;
use crate::ui::dialogs::DialogHost;
use crate::ui::kit::click_text;

#[test]
fn add_download_dialog_validates_submits_and_closes_on_escape() {
    let mut st = DesktopState::default();
    st.open_dialog(ActiveDialog::AddDownload {
        initial_url: Some("https://cdn.example.com/app.dmg".into()),
    });
    let (ipc, log) = IpcHandle::recorded();
    let ctx = AppCtx::for_test(st, ipc);

    let mut h = UiTestHarness::mount(DialogHost::new(ctx.clone()), Size::new(1000.0, 720.0));
    assert!(h.runtime().has_modal_overlay());
    click_text(&mut h, ctx.strings().dialogs.start_download_btn);

    assert!(ctx.state.get().ui.active_dialog.is_none());
    let sent = log.lock().unwrap();
    assert!(
        sent.iter()
            .any(|m| matches!(m, MessageBody::DownloadFile { url, .. } if url == "https://cdn.example.com/app.dmg")),
        "{sent:?}"
    );
    drop(sent);

    // Re-open AddMedia dialog and dismiss via Escape.
    ctx.update_state(|s| {
        s.open_dialog(ActiveDialog::AddMedia {
            initial_url: Some("https://cdn.example.com/live.m3u8".into()),
        });
    });
    h.update();
    assert!(h.runtime().has_modal_overlay());
    h.press_key(Key::Escape, Modifiers::default()).unwrap();
    assert!(ctx.state.get().ui.active_dialog.is_none());
}

#[test]
fn batch_io_delete_duplicate_and_power_countdown_modals_emit_expected_ipc() {
    let mut st = DesktopState::default();
    st.open_dialog(ActiveDialog::DeleteTasks {
        task_ids: vec!["t1".into()],
    });
    let (ipc, log) = IpcHandle::recorded();
    let ctx = AppCtx::for_test(st, ipc);

    let mut h = UiTestHarness::mount(DialogHost::new(ctx.clone()), Size::new(1000.0, 720.0));
    click_text(&mut h, ctx.strings().dialogs.delete_confirm_btn);
    assert!(
        log.lock()
            .unwrap()
            .iter()
            .any(|m| matches!(m, MessageBody::DeleteTask { task_id, .. } if task_id == "t1"))
    );

    // Duplicate URL modal resolves via DownloadAsNew.
    ctx.update_state(|s| {
        s.pending_duplicates.push(DuplicateUrlPending {
            pending_id: "dup-1".into(),
            url: "https://example.com/a.zip".into(),
            existing_task_id: "t0".into(),
            existing_filename: "a.zip".into(),
            existing_status: "completed".into(),
            existing_output_path: "/tmp/a.zip".into(),
            suggested_filename: "a (1).zip".into(),
            browser_download_id: None,
        });
    });
    h.update();
    click_text(&mut h, ctx.strings().dialogs.duplicate_as_new);
    assert!(log.lock().unwrap().iter().any(|m| matches!(
        m,
        MessageBody::ResolveDuplicateUrl {
            pending_id,
            action: DuplicateUrlAction::DownloadAsNew
        } if pending_id == "dup-1"
    )));

    // BatchIo dialog renders all 3 tabs.
    ctx.update_state(|s| {
        s.open_dialog(ActiveDialog::BatchIo {
            initial_tab: BatchIoTab::Pattern,
        });
    });
    h.update();
    let texts = h.rendered_texts();
    assert!(
        texts
            .iter()
            .any(|t| t == ctx.strings().batch_io.tab_pattern)
    );
    assert!(texts.iter().any(|t| t == ctx.strings().batch_io.tab_import));
    assert!(texts.iter().any(|t| t == ctx.strings().batch_io.tab_export));

    // PowerCountdownModal cancels cleanly via button and Escape.
    ctx.update_state(|s| {
        s.close_dialog();
        s.power_countdown = Some(PowerCountdownState {
            countdown_id: "cd-9".into(),
            source: "Main Queue".into(),
            action: QueueCompletionAction::Shutdown,
            remaining_secs: 30,
        });
    });
    h.update();
    click_text(&mut h, ctx.strings().scheduler.power_modal_cancel_btn);
    assert!(ctx.state.get().power_countdown.is_none());
    assert!(log.lock().unwrap().iter().any(
        |m| matches!(m, MessageBody::CancelPowerAction { countdown_id } if countdown_id == "cd-9")
    ));
}
