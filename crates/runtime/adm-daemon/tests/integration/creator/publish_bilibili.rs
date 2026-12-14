use crate::common;
use adm_ipc::{
    BilibiliPublishMetadata, CreatePublishAccountRequest, Envelope, ExternalToolKindDto,
    MessageBody, PublishContentKind, PublishPlatform, PublishTaskMetadata, PublishTaskStatus,
    PublishTaskTargetDraft, SetExternalToolPathRequest, SubmitPublishDraftRequest,
};
use adm_platform::tools::{FakeExternalToolRunner, FakeToolResponse};
use futures_util::StreamExt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;

async fn spawn_simple_video_server() -> std::net::SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let video = b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isomiso2".to_vec();
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let body = video.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 2048];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let method = req
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().next())
                    .unwrap_or("GET");
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = sock.write_all(head.as_bytes()).await;
                if method != "HEAD" {
                    let _ = sock.write_all(&body).await;
                }
            });
        }
    });
    addr
}

#[tokio::test]
async fn fans_out_multi_account_bilibili_uploads_supports_retry_dynamics_and_completion_prompt() {
    let dir = common::temp_test_dir("creator_t07_bili");
    let portable_data = dir.join("data");
    std::fs::create_dir_all(&portable_data).unwrap();
    let (ws_addr, mgr, _store) = common::spawn_test_daemon(dir.clone(), "tok-t07").await;

    let fake_biliup = dir.join("biliup");
    let fake_bili = dir.join("bili");
    let v1 = dir.join("part1.mp4");
    let v2 = dir.join("part2.mp4");
    let cover = dir.join("cover.jpg");
    for p in [&fake_biliup, &fake_bili, &v1, &v2, &cover] {
        std::fs::write(p, b"data").unwrap();
    }

    let acc_b_attempts = Arc::new(AtomicUsize::new(0));
    let acc_b_flag = acc_b_attempts.clone();
    let fail_key = Arc::new(std::sync::Mutex::new(String::new()));
    let fail_key_handler = fail_key.clone();
    let runner = Arc::new(FakeExternalToolRunner::new());
    runner.add_handler(move |inv| {
        let stem = inv.program.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if stem == "biliup" && inv.args.iter().any(|a| a == "upload") {
            let cookie = inv
                .args
                .iter()
                .position(|a| a == "-u")
                .and_then(|i| inv.args.get(i + 1))
                .cloned()
                .unwrap_or_default();
            let target_key = fail_key_handler.lock().unwrap().clone();
            if !target_key.is_empty() && cookie.contains(&target_key) {
                if acc_b_flag.fetch_add(1, Ordering::SeqCst) == 0 {
                    return Some(FakeToolResponse::fail(1, "temporary line error"));
                }
            }
            return Some(FakeToolResponse {
                exit_code: 0,
                stdout_lines: vec![
                    "Uploading 45%".into(),
                    "Uploading 100%".into(),
                    r#"{"code":0,"data":{"bvid":"BV1Creator07"}}"#.into(),
                ],
                stderr_lines: vec![],
                timed_out: false,
                cancelled: false,
            });
        }
        if stem == "bili" && inv.args.first().map(String::as_str) == Some("dynamic-post") {
            return Some(FakeToolResponse::ok(
                r#"{"ok":true,"data":{"dynamic_id":"987654321"}}"#,
            ));
        }
        if stem == "bili" && inv.args.first().map(String::as_str) == Some("dynamic-delete") {
            return Some(FakeToolResponse::ok(r#"{"ok":true}"#));
        }
        Some(FakeToolResponse::ok("ok"))
    });
    mgr.set_tool_runner(runner.clone());
    mgr.set_data_dir(portable_data.clone());

    let mut ws = common::connect_ws(ws_addr, "tok-t07").await;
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
            tool: ExternalToolKindDto::BilibiliCli,
            custom_path: fake_bili.display().to_string(),
        }),
    )
    .await;

    // Create two Bilibili accounts (mark second account's credential_dir_key to simulate transient failure).
    let a1_resp = common::send_req(
        &mut ws,
        3,
        MessageBody::CreatePublishAccount(CreatePublishAccountRequest {
            platform: PublishPlatform::Bilibili,
            alias: "UP主A".into(),
            set_default: true,
        }),
    )
    .await;
    let MessageBody::PublishAccountsList { accounts: list_a } = a1_resp.body else {
        panic!("expected PublishAccountsList");
    };
    let acc_a = list_a[0].clone();

    let a2_resp = common::send_req(
        &mut ws,
        4,
        MessageBody::CreatePublishAccount(CreatePublishAccountRequest {
            platform: PublishPlatform::Bilibili,
            alias: "UP主B".into(),
            set_default: false,
        }),
    )
    .await;
    let MessageBody::PublishAccountsList { accounts: list_b } = a2_resp.body else {
        panic!("expected PublishAccountsList");
    };
    let acc_b = list_b.iter().find(|a| a.alias == "UP主B").unwrap().clone();
    *fail_key.lock().unwrap() = acc_b.credential_dir_key.clone();

    // 1. Unconfirmed draft (`confirm_start: false`) persists as Draft and runs zero CLI calls.
    runner.clear_invocations();
    let draft_only = common::send_req(
        &mut ws,
        5,
        MessageBody::SubmitPublishDraft(SubmitPublishDraftRequest {
            targets: vec![PublishTaskTargetDraft {
                platform: PublishPlatform::Bilibili,
                account_id: acc_a.id.clone(),
                adapter_override: None,
                metadata: None,
            }],
            content_kind: PublishContentKind::Video,
            media_files: vec![v1.display().to_string()],
            title: "Draft Only".into(),
            confirm_start: false,
            ..Default::default()
        }),
    )
    .await;
    let MessageBody::PublishTasksList { tasks: draft_tasks } = draft_only.body else {
        panic!("expected PublishTasksList, got {:?}", draft_only.body);
    };
    assert_eq!(draft_tasks.len(), 1);
    assert_eq!(draft_tasks[0].status, PublishTaskStatus::Draft);
    assert!(runner.recorded_invocations().is_empty());

    // 2. Confirmed fan-out across 2 accounts (multi-P): A succeeds, B fails -> retry B succeeds!
    let submit = common::send_req(
        &mut ws,
        6,
        MessageBody::SubmitPublishDraft(SubmitPublishDraftRequest {
            targets: vec![
                PublishTaskTargetDraft {
                    platform: PublishPlatform::Bilibili,
                    account_id: acc_a.id.clone(),
                    adapter_override: None,
                    metadata: None,
                },
                PublishTaskTargetDraft {
                    platform: PublishPlatform::Bilibili,
                    account_id: acc_b.id.clone(),
                    adapter_override: None,
                    metadata: None,
                },
            ],
            content_kind: PublishContentKind::Video,
            media_files: vec![v1.display().to_string(), v2.display().to_string()],
            cover_path: Some(cover.display().to_string()),
            title: "Rust 字幕工具合集".into(),
            default_metadata: PublishTaskMetadata {
                bilibili: Some(BilibiliPublishMetadata {
                    tid: 188,
                    tags: vec!["Rust".into(), "工具".into()],
                    description: "多P演示简介".into(),
                    copyright: 2,
                    source_url: Some("https://www.youtube.com/watch?v=demo".into()),
                    dtime: Some(1_893_456_000),
                    upload_line: Some("bda2".into()),
                    dynamic_text: None,
                }),
                ..Default::default()
            },
            confirm_start: true,
            ..Default::default()
        }),
    )
    .await;
    let MessageBody::PublishTasksList { tasks: fanout } = submit.body else {
        panic!("expected PublishTasksList");
    };
    assert_eq!(fanout.len(), 2);
    let tid_a = fanout.iter().find(|t| t.account_id == acc_a.id).unwrap().id.clone();
    let tid_b = fanout.iter().find(|t| t.account_id == acc_b.id).unwrap().id.clone();

    // Wait for both background tasks to reach terminal states.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let list = common::send_req(&mut ws, 7, MessageBody::ListPublishTasks).await;
        if let MessageBody::PublishTasksList { tasks } = list.body {
            let ta = tasks.iter().find(|t| t.id == tid_a).unwrap();
            let tb = tasks.iter().find(|t| t.id == tid_b).unwrap();
            if ta.status == PublishTaskStatus::Published && tb.status == PublishTaskStatus::Failed {
                assert_eq!(ta.remote_id.as_deref(), Some("BV1Creator07"));
                assert_eq!(
                    ta.remote_url.as_deref(),
                    Some("https://www.bilibili.com/video/BV1Creator07")
                );
                assert_eq!(ta.progress_percent, 100);
                break;
            }
        }
        assert!(tokio::time::Instant::now() < deadline, "timed out waiting for fan-out tasks");
        tokio::time::sleep(Duration::from_millis(40)).await;
    }

    // Verify full biliup CLI flags (tid, tag, desc, cover, copyright, source, dtime, line, multi-P).
    let upload_inv = runner
        .recorded_invocations()
        .into_iter()
        .find(|i| i.args.iter().any(|a| a == "upload"))
        .unwrap();
    for flag in [
        "--title",
        "--tid",
        "--tag",
        "--desc",
        "--cover",
        "--copyright",
        "--source",
        "--dtime",
        "--line",
    ] {
        assert!(
            upload_inv.args.iter().any(|a| a == flag),
            "missing flag {flag} in {:?}",
            upload_inv.args
        );
    }
    assert!(upload_inv.args.contains(&v1.display().to_string()));
    assert!(upload_inv.args.contains(&v2.display().to_string()));

    // Retry failed task B -> succeeds cleanly.
    let _ = common::send_req(
        &mut ws,
        8,
        MessageBody::RetryPublishTask {
            publish_task_id: tid_b.clone(),
        },
    )
    .await;
    let deadline2 = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let list = common::send_req(&mut ws, 9, MessageBody::ListPublishTasks).await;
        if let MessageBody::PublishTasksList { tasks } = list.body {
            if tasks.iter().find(|t| t.id == tid_b).unwrap().status == PublishTaskStatus::Published
            {
                break;
            }
        }
        assert!(tokio::time::Instant::now() < deadline2, "retry did not succeed");
        tokio::time::sleep(Duration::from_millis(40)).await;
    }

    // 3. Bilibili text dynamic post & delete via bilibili-cli.
    let dyn_sub = common::send_req(
        &mut ws,
        10,
        MessageBody::SubmitPublishDraft(SubmitPublishDraftRequest {
            targets: vec![PublishTaskTargetDraft {
                platform: PublishPlatform::Bilibili,
                account_id: acc_a.id.clone(),
                adapter_override: None,
                metadata: None,
            }],
            content_kind: PublishContentKind::TextDynamic,
            title: "动态测试".into(),
            default_metadata: PublishTaskMetadata {
                text_dynamic: Some("新视频已发布，欢迎围观！".into()),
                ..Default::default()
            },
            confirm_start: true,
            ..Default::default()
        }),
    )
    .await;
    let MessageBody::PublishTasksList { tasks: dyn_tasks } = dyn_sub.body else {
        panic!("expected PublishTasksList");
    };
    let dyn_tid = dyn_tasks[0].id.clone();
    let deadline3 = tokio::time::Instant::now() + Duration::from_secs(5);
    let remote_dyn_id = loop {
        let list = common::send_req(&mut ws, 11, MessageBody::ListPublishTasks).await;
        if let MessageBody::PublishTasksList { tasks } = list.body {
            let dt = tasks.iter().find(|t| t.id == dyn_tid).unwrap();
            if dt.status == PublishTaskStatus::Published {
                break dt.remote_id.clone();
            }
        }
        assert!(tokio::time::Instant::now() < deadline3, "dynamic post did not complete");
        tokio::time::sleep(Duration::from_millis(40)).await;
    };
    assert_eq!(remote_dyn_id.as_deref(), Some("987654321"));

    let del_dyn = common::send_req(
        &mut ws,
        12,
        MessageBody::DeleteBilibiliDynamic {
            account_id: acc_a.id.clone(),
            dynamic_id: "987654321".into(),
        },
    )
    .await;
    assert!(matches!(del_dyn.body, MessageBody::Ack { ok: true, .. }));

    // 4. Download task with `open_publish_draft_on_complete = true` broadcasts PublishDraftPrompt on finish.
    let mut ev_ws = common::connect_ws(ws_addr, "tok-t07").await;
    let vid_addr = spawn_simple_video_server().await;
    // Place a sidecar subtitle so the completion prompt detects companion subtitles.
    std::fs::write(dir.join("auto_draft_video.zh-Hans.srt"), "1\n00:00:01,000 --> 00:00:02,000\nhi\n").unwrap();
    let dl = common::send_req(
        &mut ws,
        13,
        MessageBody::DownloadFile {
            url: format!("http://{vid_addr}/auto_draft_video.mp4"),
            filename: Some("auto_draft_video.mp4".into()),
            headers: std::collections::HashMap::from([(
                "Referer".into(),
                "https://www.youtube.com/watch?v=prompt1".into(),
            )]),
            max_connections: Some(1),
            speed_limit_bps: None,
            conflict_policy: None,
            method: None,
            post_body_b64: None,
            expected_checksum: None,
            proxy_override: None,
            save_dir: None,
            queue_id: None,
            start_now: Some(true),
            completion_action: None,
        },
    )
    .await;
    let MessageBody::DownloadDecision {
        task_id: Some(dl_tid),
        ..
    } = dl.body
    else {
        panic!("expected DownloadDecision");
    };
    let _ = common::send_req(
        &mut ws,
        14,
        MessageBody::SetTaskPublishDraftOnComplete {
            task_id: dl_tid.clone(),
            enabled: true,
        },
    )
    .await;
    // Even if download finished before flag arrived, also test setting flag on a paused task then resuming!
    let dl2 = common::send_req(
        &mut ws,
        15,
        MessageBody::DownloadFile {
            url: format!("http://{vid_addr}/auto_draft_video2.mp4"),
            filename: Some("auto_draft_video2.mp4".into()),
            headers: std::collections::HashMap::from([(
                "Referer".into(),
                "https://www.youtube.com/watch?v=prompt2".into(),
            )]),
            max_connections: Some(1),
            speed_limit_bps: None,
            conflict_policy: None,
            method: None,
            post_body_b64: None,
            expected_checksum: None,
            proxy_override: None,
            save_dir: None,
            queue_id: None,
            start_now: Some(true),
            completion_action: None,
        },
    )
    .await;
    let MessageBody::DownloadDecision {
        task_id: Some(dl2_tid),
        ..
    } = dl2.body
    else {
        panic!("expected DownloadDecision");
    };
    let video_cat_dir = dir.join("Video");
    std::fs::create_dir_all(&video_cat_dir).unwrap();
    std::fs::write(
        video_cat_dir.join("auto_draft_video2.zh-Hans.srt"),
        "1\n00:00:01,000 --> 00:00:02,000\nhi\n",
    )
    .unwrap();
    let _ = common::send_req(
        &mut ws,
        16,
        MessageBody::SetTaskPublishDraftOnComplete {
            task_id: dl2_tid.clone(),
            enabled: true,
        },
    )
    .await;
    let _ = common::send_req(&mut ws, 17, MessageBody::RedownloadTask { task_id: dl2_tid.clone() }).await;

    let prompt = timeout(Duration::from_secs(5), async {
        while let Some(Ok(Message::Text(txt))) = ev_ws.next().await {
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            if let MessageBody::PublishDraftPrompt(p) = env.body {
                if p.source_task_id == dl2_tid {
                    return p;
                }
            }
        }
        panic!("WS closed before PublishDraftPrompt");
    })
    .await
    .expect("timed out waiting for PublishDraftPrompt");
    assert_eq!(prompt.source_task_id, dl2_tid);
    assert!(prompt.has_companion_subtitles);
    assert!(prompt.subtitle_lossless_notice.is_some());
    assert_eq!(
        prompt.source_url.as_deref(),
        Some("https://www.youtube.com/watch?v=prompt2")
    );
}
