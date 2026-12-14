use crate::common;
use adm_ipc::{
    BilibiliPublishMetadata, CompleteManualPublishRequest, CreatePublishAccountRequest,
    DouyinPublishMetadata, ExternalToolKindDto, MessageBody, PublishAdapterKind,
    PublishContentKind, PublishPlatform, PublishTaskMetadata, PublishTaskStatus,
    PublishTaskTargetDraft, SetExternalToolPathRequest, SubmitPublishDraftRequest,
};
use adm_platform::tools::{FakeExternalToolRunner, FakeToolResponse};
use adm_platform::PlatformAction;
use adm_store::TaskStore;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[tokio::test]
async fn executes_douyin_manual_handoff_cross_platform_fanout_and_future_direct_upload_slot() {
    let dir = common::temp_test_dir("creator_t08_douyin");
    let portable_data = dir.join("data");
    std::fs::create_dir_all(&portable_data).unwrap();
    let store = TaskStore::open_in_memory().unwrap();
    let (ws_addr, mgr, _clock, platform) =
        common::spawn_daemon_with_clock_and_platform(dir.clone(), store, "tok-t08").await;

    let fake_biliup = dir.join("biliup");
    let fake_douyin = dir.join("douyin-open-cli");
    let video_path = dir.join("creator_clip.mp4");
    for p in [&fake_biliup, &fake_douyin, &video_path] {
        std::fs::write(p, b"video").unwrap();
    }

    let enable_direct_upload = Arc::new(AtomicBool::new(false));
    let direct_flag = enable_direct_upload.clone();
    let runner = Arc::new(FakeExternalToolRunner::new());
    runner.add_handler(move |inv| {
        let stem = inv.program.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if stem == "biliup" && inv.args.iter().any(|a| a == "upload") {
            return Some(FakeToolResponse::ok(
                r#"{"code":0,"data":{"bvid":"BV1Cross008"}}"#,
            ));
        }
        if stem == "douyin-open-cli" {
            if inv.args.starts_with(&["video".into(), "--help".into()]) {
                if direct_flag.load(Ordering::SeqCst) {
                    return Some(FakeToolResponse::ok(
                        "Available Commands:\n  list\n  parse\n  text\n  upload   Upload and publish a video\n",
                    ));
                } else {
                    return Some(FakeToolResponse::ok(
                        "Available Commands:\n  list\n  parse\n  text\n",
                    ));
                }
            }
            if inv.args.starts_with(&["video".into(), "list".into()]) {
                return Some(FakeToolResponse::ok(
                    r#"{"data":{"list":[{"item_id":"dy_item_999","share_url":"https://www.douyin.com/video/7999"}]}}"#,
                ));
            }
            if inv.args.starts_with(&["video".into(), "upload".into()]) {
                return Some(FakeToolResponse {
                    exit_code: 0,
                    stdout_lines: vec![
                        "Uploading 50%".into(),
                        r#"{"data":{"item_id":"dy_direct_1001","share_url":"https://www.douyin.com/video/1001"}}"#.into(),
                    ],
                    stderr_lines: vec![],
                    timed_out: false,
                    cancelled: false,
                });
            }
            return Some(FakeToolResponse::ok("douyin-open-cli 1.0.12"));
        }
        Some(FakeToolResponse::ok("ok"))
    });
    mgr.set_tool_runner(runner.clone());
    mgr.set_data_dir(portable_data.clone());
    mgr.set_platform_target_override(Some(("macos".into(), "aarch64".into())));

    let mut ws = common::connect_ws(ws_addr, "tok-t08").await;
    let _ = common::send_req(
        &mut ws,
        1,
        MessageBody::SetExternalToolPath(SetExternalToolPathRequest {
            tool: ExternalToolKindDto::Biliup,
            custom_path: fake_biliup.display().to_string(),
        }),
    )
    .await;
    let _ = common::send_req(
        &mut ws,
        2,
        MessageBody::SetExternalToolPath(SetExternalToolPathRequest {
            tool: ExternalToolKindDto::DouyinOpenCli,
            custom_path: fake_douyin.display().to_string(),
        }),
    )
    .await;

    // Create one Bilibili account and one Douyin account.
    let c1 = common::send_req(
        &mut ws,
        3,
        MessageBody::CreatePublishAccount(CreatePublishAccountRequest {
            platform: PublishPlatform::Bilibili,
            alias: "B站号".into(),
            set_default: true,
        }),
    )
    .await;
    let MessageBody::PublishAccountsList { accounts: accs1 } = c1.body else {
        panic!("expected PublishAccountsList");
    };
    let bili_acc = accs1[0].clone();

    let c2 = common::send_req(
        &mut ws,
        4,
        MessageBody::CreatePublishAccount(CreatePublishAccountRequest {
            platform: PublishPlatform::Douyin,
            alias: "抖音号".into(),
            set_default: true,
        }),
    )
    .await;
    let MessageBody::PublishAccountsList { accounts: accs2 } = c2.body else {
        panic!("expected PublishAccountsList");
    };
    let dy_acc = accs2
        .iter()
        .find(|a| a.platform == PublishPlatform::Douyin)
        .unwrap()
        .clone();

    // 1. Cross-platform draft submit: Bilibili uploads in background, Douyin routes to manual handoff.
    let sub = common::send_req(
        &mut ws,
        5,
        MessageBody::SubmitPublishDraft(SubmitPublishDraftRequest {
            targets: vec![
                PublishTaskTargetDraft {
                    platform: PublishPlatform::Bilibili,
                    account_id: bili_acc.id.clone(),
                    adapter_override: None,
                    metadata: None,
                },
                PublishTaskTargetDraft {
                    platform: PublishPlatform::Douyin,
                    account_id: dy_acc.id.clone(),
                    adapter_override: None,
                    metadata: None,
                },
            ],
            content_kind: PublishContentKind::Video,
            media_files: vec![video_path.display().to_string()],
            title: "全平台字幕工具实测".into(),
            default_metadata: PublishTaskMetadata {
                bilibili: Some(BilibiliPublishMetadata {
                    tid: 188,
                    tags: vec!["效率".into()],
                    copyright: 1,
                    ..Default::default()
                }),
                douyin: Some(DouyinPublishMetadata {
                    hashtags: vec!["AI工具".into(), "#效率神器".into()],
                    description: "一键嗅探多平台字幕".into(),
                }),
                ..Default::default()
            },
            confirm_start: true,
            ..Default::default()
        }),
    )
    .await;
    let MessageBody::PublishTasksList { tasks } = sub.body else {
        panic!("expected PublishTasksList");
    };
    let bili_task = tasks
        .iter()
        .find(|t| t.platform == PublishPlatform::Bilibili)
        .unwrap();
    let dy_task = tasks
        .iter()
        .find(|t| t.platform == PublishPlatform::Douyin)
        .unwrap();
    assert_eq!(dy_task.adapter_kind, PublishAdapterKind::DouyinManualHandoff);
    assert_eq!(dy_task.status, PublishTaskStatus::PendingManual);

    // Verify manual handoff executed clipboard copy, reveal in folder, and opened creator.douyin.com.
    let actions = platform.actions();
    assert!(actions.iter().any(|a| matches!(
        a,
        PlatformAction::CopyClipboard(txt) if txt.contains("全平台字幕工具实测") && txt.contains("#AI工具") && txt.contains("#效率神器")
    )));
    assert!(actions.iter().any(|a| matches!(
        a,
        PlatformAction::RevealInFolder(p) if p == &video_path
    )));
    assert!(actions.iter().any(|a| matches!(
        a,
        PlatformAction::OpenUrl(u) if u == "https://creator.douyin.com/"
    )));

    // Wait for Bilibili sibling task to complete independently.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let list = common::send_req(&mut ws, 6, MessageBody::ListPublishTasks).await;
        if let MessageBody::PublishTasksList { tasks } = list.body {
            if tasks.iter().find(|t| t.id == bili_task.id).unwrap().status
                == PublishTaskStatus::Published
            {
                break;
            }
        }
        assert!(tokio::time::Instant::now() < deadline);
        tokio::time::sleep(Duration::from_millis(30)).await;
    }

    // 2. Re-trigger manual handoff and then mark Published linking latest item via CLI.
    let trig = common::send_req(
        &mut ws,
        7,
        MessageBody::TriggerManualPublishHandoff {
            publish_task_id: dy_task.id.clone(),
        },
    )
    .await;
    assert!(matches!(trig.body, MessageBody::PublishTaskUpdate { .. }));

    let done = common::send_req(
        &mut ws,
        8,
        MessageBody::CompleteManualPublishTask(CompleteManualPublishRequest {
            publish_task_id: dy_task.id.clone(),
            remote_id: None,
            remote_url: None,
            match_latest_via_cli: true,
        }),
    )
    .await;
    let MessageBody::PublishTaskUpdate { task: dy_done } = done.body else {
        panic!("expected PublishTaskUpdate, got {:?}", done.body);
    };
    assert_eq!(dy_done.status, PublishTaskStatus::Published);
    assert_eq!(dy_done.remote_id.as_deref(), Some("dy_item_999"));
    assert_eq!(
        dy_done.remote_url.as_deref(),
        Some("https://www.douyin.com/video/7999")
    );

    // Completing an already-Published task must be rejected by state machine guard.
    let invalid_recomplete = common::send_req(
        &mut ws,
        80,
        MessageBody::CompleteManualPublishTask(CompleteManualPublishRequest {
            publish_task_id: dy_task.id.clone(),
            remote_id: None,
            remote_url: None,
            match_latest_via_cli: false,
        }),
    )
    .await;
    assert!(matches!(
        invalid_recomplete.body,
        MessageBody::Error { ref code, .. } if code == "invalid_publish_task_state"
    ));

    // 3. When douyin-open-cli exposes official `video upload`, routing automatically switches to direct CLI upload!
    enable_direct_upload.store(true, Ordering::SeqCst);
    let direct_sub = common::send_req(
        &mut ws,
        9,
        MessageBody::SubmitPublishDraft(SubmitPublishDraftRequest {
            targets: vec![PublishTaskTargetDraft {
                platform: PublishPlatform::Douyin,
                account_id: dy_acc.id.clone(),
                adapter_override: None,
                metadata: None,
            }],
            content_kind: PublishContentKind::Video,
            media_files: vec![video_path.display().to_string()],
            title: "官方直传测试".into(),
            confirm_start: true,
            ..Default::default()
        }),
    )
    .await;
    let MessageBody::PublishTasksList { tasks: direct_tasks } = direct_sub.body else {
        panic!("expected PublishTasksList");
    };
    assert_eq!(direct_tasks[0].adapter_kind, PublishAdapterKind::DouyinOpenCli);
    let direct_tid = direct_tasks[0].id.clone();

    let deadline2 = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let list = common::send_req(&mut ws, 10, MessageBody::ListPublishTasks).await;
        if let MessageBody::PublishTasksList { tasks } = list.body {
            let t = tasks.iter().find(|t| t.id == direct_tid).unwrap();
            if t.status == PublishTaskStatus::Published {
                assert_eq!(t.remote_id.as_deref(), Some("dy_direct_1001"));
                assert_eq!(
                    t.remote_url.as_deref(),
                    Some("https://www.douyin.com/video/1001")
                );
                break;
            }
        }
        assert!(tokio::time::Instant::now() < deadline2, "direct upload did not complete");
        tokio::time::sleep(Duration::from_millis(30)).await;
    }

    // Verify direct upload passed isolated DOUYIN_OPEN_CLI_AUTH_DIR for dy_acc.
    assert!(runner.recorded_invocations().iter().any(|i| {
        i.args.starts_with(&["video".into(), "upload".into()])
            && i.env
                .get("DOUYIN_OPEN_CLI_AUTH_DIR")
                .is_some_and(|d| d.contains(&dy_acc.credential_dir_key))
    }));
}
