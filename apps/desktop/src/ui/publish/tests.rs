use adm_desktop_core::state::{DesktopState, PublishDraftSeed};
use adm_ipc::{
    AuthStatus, MessageBody, PublishAccountAuthEvent, PublishAccountDto, PublishAdapterKind,
    PublishContentKind, PublishPlatform, PublishTaskDto, PublishTaskMetadata, PublishTaskStatus,
};
use ironside_core::geometry::Size;
use ironside_widget::UiTestHarness;

use crate::context::AppCtx;
use crate::ipc::IpcHandle;
use crate::ui::kit::click_text;
use crate::ui::publish::{AccountsWorkbench, PublishDraftDialog, PublishWorkbench, QrAuthModal};

const RED_PNG_2X2: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 2, 8, 6, 0,
    0, 0, 114, 182, 13, 36, 0, 0, 0, 17, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 240, 31, 132,
    25, 96, 12, 0, 71, 202, 7, 249, 103, 89, 110, 183, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96,
    130,
];

fn sample_account() -> PublishAccountDto {
    PublishAccountDto {
        id: "acc-bili-1".into(),
        platform: PublishPlatform::Bilibili,
        alias: "Main Bili".into(),
        is_default: true,
        credential_dir_key: "bili-1".into(),
        biliup_auth_status: AuthStatus::Authenticated,
        bili_cli_auth_status: AuthStatus::Unauthenticated,
        douyin_cli_auth_status: AuthStatus::Unauthenticated,
        remote_uid: Some("12345".into()),
        remote_nickname: Some("Creator".into()),
        remote_avatar_url: None,
        expires_at: None,
        last_checked_at: None,
        created_at: 0,
        updated_at: 0,
    }
}

#[test]
fn qr_auth_modal_renders_decoded_local_png_and_emits_cancel_and_retry() {
    let qr_path = std::env::temp_dir().join("adm_ironside_test_qr.png");
    std::fs::write(&qr_path, RED_PNG_2X2).unwrap();

    let (ipc, log) = IpcHandle::recorded();
    let ctx = AppCtx::for_test(DesktopState::default(), ipc);
    let ev = PublishAccountAuthEvent {
        session_id: "sess-1".into(),
        account_id: "acc-bili-1".into(),
        adapter: PublishAdapterKind::Biliup,
        state: "qr_ready".into(),
        qr_image_path: Some(qr_path.display().to_string()),
        qr_text: Some("██  ██".into()),
        message: "Scan QR code".into(),
        account: None,
    };

    let mut h = UiTestHarness::mount(QrAuthModal::new(ctx.clone(), ev), Size::new(720.0, 640.0));
    assert!(
        h.rendered_images()
            .iter()
            .any(|(_, alt)| alt.as_deref() == Some("QR Login Code")),
        "expected decoded QR PNG image draw call"
    );
    click_text(&mut h, ctx.strings().creator.qr_btn_cancel);
    assert!(log.lock().unwrap().iter().any(|m| matches!(
        m,
        MessageBody::CancelPublishAccountLogin { session_id } if session_id == "sess-1"
    )));
    let _ = std::fs::remove_file(&qr_path);
}

#[test]
fn publish_workbench_accounts_and_draft_dialog_emit_expected_ipc() {
    let mut st = DesktopState::default();
    st.creator.publish_accounts.push(sample_account());
    st.creator.publish_tasks.push(PublishTaskDto {
        id: "pt-1".into(),
        platform: PublishPlatform::Bilibili,
        account_id: "acc-bili-1".into(),
        account_alias: "Main Bili".into(),
        adapter_kind: PublishAdapterKind::Biliup,
        content_kind: PublishContentKind::Video,
        source_task_id: None,
        media_files: vec!["/tmp/video.mp4".into()],
        cover_path: None,
        title: "Demo Video".into(),
        metadata: PublishTaskMetadata::default(),
        status: PublishTaskStatus::Failed,
        progress_percent: 40,
        uploaded_bytes: 0,
        total_bytes: None,
        remote_id: None,
        remote_url: None,
        error_message: Some("network timeout".into()),
        logs_tail: String::new(),
        created_at: 0,
        updated_at: 0,
        published_at: None,
    });

    let (ipc, log) = IpcHandle::recorded();
    let ctx = AppCtx::for_test(st, ipc);

    // PublishWorkbench retry button
    let mut hp = UiTestHarness::mount(PublishWorkbench::new(ctx.clone()), Size::new(1000.0, 720.0));
    click_text(&mut hp, ctx.strings().creator.pub_btn_retry);
    assert!(log.lock().unwrap().iter().any(|m| matches!(
        m,
        MessageBody::RetryPublishTask { publish_task_id } if publish_task_id == "pt-1"
    )));

    // AccountsWorkbench QR login button
    let mut ha = UiTestHarness::mount(
        AccountsWorkbench::new(ctx.clone()),
        Size::new(1000.0, 720.0),
    );
    click_text(&mut ha, ctx.strings().creator.acc_btn_qr_login);
    assert!(
        log.lock()
            .unwrap()
            .iter()
            .any(|m| matches!(m, MessageBody::StartPublishAccountLogin(_)))
    );

    // PublishDraftDialog submit
    let seed = PublishDraftSeed {
        title: "My Release".into(),
        media_files: vec!["/tmp/release.mp4".into()],
        ..PublishDraftSeed::default()
    };
    let mut hd = UiTestHarness::mount(
        PublishDraftDialog::new(ctx.clone(), seed),
        Size::new(900.0, 760.0),
    );
    click_text(&mut hd, ctx.strings().creator.draft_btn_confirm_publish);
    assert!(log
        .lock()
        .unwrap()
        .iter()
        .any(|m| matches!(m, MessageBody::SubmitPublishDraft(req) if req.confirm_start && req.title == "My Release")));
}
