use adm_daemon::{run_ws_server_on_listener, DownloadManager};
use adm_desktop::app::{IpcHandle, ShellRoot};
use adm_desktop::i18n::Language;
use adm_desktop::ipc_client::{AdmWsClient, WsClientConfig, WsEvent};
use adm_desktop::prefs::DesktopUiPrefs;
use adm_desktop::state::{ActiveDialog, ActiveView, ConnectionStatus, DesktopState};
use adm_ipc::{
    BilibiliPublishMetadata, CompleteManualPublishRequest, CreatePublishAccountRequest,
    DouyinPublishMetadata, ExternalToolKindDto, MessageBody, PublishAdapterKind,
    PublishContentKind, PublishPlatform, PublishTaskMetadata, PublishTaskStatus,
    PublishTaskTargetDraft, SetExternalToolPathRequest, SubmitPublishDraftRequest,
};
use adm_platform::tools::{FakeExternalToolRunner, FakeToolResponse};
use adm_platform::{FakeOsPlatform, PlatformAction};
use adm_store::TaskStore;
use dioxus::prelude::*;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::timeout;

#[derive(Clone)]
struct HarnessState(DesktopState);
impl PartialEq for HarnessState {
    fn eq(&self, _other: &Self) -> bool {
        false
    }
}

#[component]
fn PublishSsrHarness(initial: HarnessState) -> Element {
    let state = use_signal(move || initial.0.clone());
    rsx! {
        ShellRoot { state, ipc: IpcHandle::noop() }
    }
}

fn render_shell(state: DesktopState) -> String {
    dioxus_ssr::render_element(rsx! {
        PublishSsrHarness { initial: HarnessState(state) }
    })
}

async fn spawn_video_server() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let bytes = b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isomiso2".to_vec();
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let body = bytes.clone();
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
async fn full_download_to_multi_platform_publish_loop_and_ssr_views() {
    let dir = std::env::temp_dir().join(format!("adm_desktop_t10_{}", uuid::Uuid::new_v4()));
    let data_dir = dir.join("portable_data");
    let video_dir = dir.join("Video");
    std::fs::create_dir_all(&data_dir).unwrap();
    std::fs::create_dir_all(&video_dir).unwrap();

    let platform = Arc::new(FakeOsPlatform::new());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let store = TaskStore::open_in_memory().unwrap();
    let mgr = DownloadManager::with_platform(
        dir.clone(),
        "tok-desk-10".into(),
        addr.port(),
        store,
        platform.clone(),
    )
    .unwrap();

    let fake_biliup = dir.join("biliup");
    let fake_bili = dir.join("bili");
    let fake_douyin = dir.join("douyin-open-cli");
    let extra_p2 = dir.join("part2.mp4");
    for p in [&fake_biliup, &fake_bili, &fake_douyin, &extra_p2] {
        std::fs::write(p, b"data").unwrap();
    }

    let runner = Arc::new(FakeExternalToolRunner::new());
    runner.add_handler(|inv| {
        let stem = inv.program.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if stem == "biliup" && inv.args.iter().any(|a| a == "upload") {
            return Some(FakeToolResponse {
                exit_code: 0,
                stdout_lines: vec![
                    "Uploading 60%".into(),
                    r#"{"code":0,"data":{"bvid":"BV1DeskTop10"}}"#.into(),
                ],
                stderr_lines: vec![],
                timed_out: false,
                cancelled: false,
            });
        }
        if stem == "bili" && inv.args.first().map(String::as_str) == Some("dynamic-post") {
            return Some(FakeToolResponse::ok(r#"{"ok":true,"data":{"dynamic_id":"555010"}}"#));
        }
        if stem == "douyin-open-cli" {
            if inv.args.starts_with(&["video".into(), "--help".into()]) {
                return Some(FakeToolResponse::ok("Available Commands:\n  list\n  parse\n"));
            }
            if inv.args.starts_with(&["video".into(), "list".into()]) {
                return Some(FakeToolResponse::ok(
                    r#"{"data":{"list":[{"item_id":"dy_t10","share_url":"https://www.douyin.com/video/1010"}]}}"#,
                ));
            }
        }
        Some(FakeToolResponse::ok("1.0.0"))
    });
    mgr.set_tool_runner(runner);
    mgr.set_data_dir(data_dir);
    mgr.set_platform_target_override(Some(("macos".into(), "aarch64".into())));

    let server_mgr = mgr.clone();
    tokio::spawn(async move {
        let _ = run_ws_server_on_listener(listener, server_mgr).await;
    });

    let (client, mut rx) = AdmWsClient::start(WsClientConfig::with_token(addr.port(), "tok-desk-10"));
    let mut state = DesktopState::default();

    for (tool, path) in [
        (ExternalToolKindDto::Biliup, &fake_biliup),
        (ExternalToolKindDto::BilibiliCli, &fake_bili),
        (ExternalToolKindDto::DouyinOpenCli, &fake_douyin),
    ] {
        let r = client
            .request(MessageBody::SetExternalToolPath(SetExternalToolPathRequest {
                tool,
                custom_path: path.display().to_string(),
            }))
            .await
            .unwrap();
        state.apply_message(r);
    }

    // Create 1 Bilibili + 1 Douyin account.
    let c1 = client
        .request(MessageBody::CreatePublishAccount(CreatePublishAccountRequest {
            platform: PublishPlatform::Bilibili,
            alias: "B站主力".into(),
            set_default: true,
        }))
        .await
        .unwrap();
    state.apply_message(c1);
    let c2 = client
        .request(MessageBody::CreatePublishAccount(CreatePublishAccountRequest {
            platform: PublishPlatform::Douyin,
            alias: "抖音主力".into(),
            set_default: true,
        }))
        .await
        .unwrap();
    state.apply_message(c2);

    let bili_acc_id = state
        .creator
        .publish_accounts
        .iter()
        .find(|a| a.platform == PublishPlatform::Bilibili)
        .unwrap()
        .id
        .clone();
    let dy_acc_id = state
        .creator
        .publish_accounts
        .iter()
        .find(|a| a.platform == PublishPlatform::Douyin)
        .unwrap()
        .id
        .clone();

    // 1. Download video with X-ADM-Publish-Draft-On-Complete + sidecar subtitle -> auto opens PublishDraft dialog!
    std::fs::write(
        video_dir.join("creator_demo.zh-Hans.srt"),
        "1\n00:00:01,000 --> 00:00:02,000\n中文字幕\n",
    )
    .unwrap();
    let vid_addr = spawn_video_server().await;
    let _ = client
        .request(MessageBody::DownloadFile {
            url: format!("http://{vid_addr}/creator_demo.mp4"),
            filename: Some("creator_demo.mp4".into()),
            headers: HashMap::from([
                ("Referer".into(), "https://www.youtube.com/watch?v=desk10".into()),
                ("X-ADM-Publish-Draft-On-Complete".into(), "1".into()),
            ]),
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
        })
        .await
        .unwrap();

    let draft_seed = timeout(Duration::from_secs(5), async {
        while let Some(ev) = rx.recv().await {
            if let WsEvent::Message(msg) = ev {
                let outcome = state.apply_message(msg);
                if let Some(ActiveDialog::PublishDraft(seed)) = state.ui.active_dialog.clone() {
                    assert!(outcome.focus_window);
                    return seed;
                }
            }
        }
        panic!("closed before PublishDraftPrompt opened PublishDraft dialog");
    })
    .await
    .expect("timed out waiting for auto-opened PublishDraft dialog");

    assert!(draft_seed.has_companion_subtitles);
    assert!(draft_seed.subtitle_lossless_notice.is_some());
    assert_eq!(
        draft_seed.source_url.as_deref(),
        Some("https://www.youtube.com/watch?v=desk10")
    );

    // SSR check: PublishDraft modal renders multi-P files, target accounts, and ADR-0003 lossless notice!
    let mut draft_ssr_state = state.clone();
    draft_ssr_state.set_connection_status(ConnectionStatus::Connected);
    let draft_html = render_shell(draft_ssr_state);
    assert!(draft_html.contains("publish-draft-dialog"));
    assert!(draft_html.contains("draft-lossless-notice"));
    assert!(draft_html.contains("软字幕"));
    assert!(draft_html.contains("B站主力"));
    assert!(draft_html.contains("抖音主力"));

    // 2. Submit multi-platform multi-P draft (Bilibili + Douyin simultaneously).
    let mut files = draft_seed.media_files.clone();
    files.push(extra_p2.display().to_string());
    let sub = client
        .request(MessageBody::SubmitPublishDraft(SubmitPublishDraftRequest {
            targets: vec![
                PublishTaskTargetDraft {
                    platform: PublishPlatform::Bilibili,
                    account_id: bili_acc_id.clone(),
                    adapter_override: None,
                    metadata: None,
                },
                PublishTaskTargetDraft {
                    platform: PublishPlatform::Douyin,
                    account_id: dy_acc_id.clone(),
                    adapter_override: None,
                    metadata: None,
                },
            ],
            content_kind: PublishContentKind::Video,
            source_task_id: draft_seed.source_task_id.clone(),
            media_files: files,
            cover_path: None,
            title: "全链路发布演示".into(),
            default_metadata: PublishTaskMetadata {
                bilibili: Some(BilibiliPublishMetadata {
                    tid: 188,
                    tags: vec!["Rust".into()],
                    copyright: 2,
                    source_url: draft_seed.source_url.clone(),
                    ..Default::default()
                }),
                douyin: Some(DouyinPublishMetadata {
                    hashtags: vec!["效率工具".into()],
                    description: "全链路测试".into(),
                }),
                ..Default::default()
            },
            confirm_start: true,
        }))
        .await
        .unwrap();
    state.apply_message(sub);

    // Wait for Bilibili upload Published + Douyin PendingManual.
    timeout(Duration::from_secs(5), async {
        loop {
            let list = client.request(MessageBody::ListPublishTasks).await.unwrap();
            state.apply_message(list);
            let bili_ok = state.creator.publish_tasks.iter().any(|t| {
                t.platform == PublishPlatform::Bilibili
                    && t.status == PublishTaskStatus::Published
                    && t.remote_id.as_deref() == Some("BV1DeskTop10")
            });
            let dy_pending = state.creator.publish_tasks.iter().any(|t| {
                t.platform == PublishPlatform::Douyin
                    && t.adapter_kind == PublishAdapterKind::DouyinManualHandoff
                    && t.status == PublishTaskStatus::PendingManual
            });
            if bili_ok && dy_pending {
                break;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .expect("timed out waiting for cross-platform publish results");

    assert!(platform
        .actions()
        .iter()
        .any(|a| matches!(a, PlatformAction::OpenUrl(u) if u == "https://creator.douyin.com/")));

    // SSR check: Publish Center renders Bilibili Published card & Douyin PendingManual buttons in ZhCn & En.
    let mut pub_state = state.clone();
    pub_state.ui.active_dialog = None;
    pub_state.ui.active_view = ActiveView::Publish;
    let pub_zh = render_shell(pub_state.clone());
    assert!(pub_zh.contains("view-publish"));
    assert!(pub_zh.contains("全链路发布演示"));
    assert!(pub_zh.contains("https://www.bilibili.com/video/BV1DeskTop10"));
    assert!(pub_zh.contains("btn-pub-mark-done"));
    assert!(pub_zh.contains("btn-pub-rehandoff"));

    let mut en_prefs = DesktopUiPrefs::default();
    en_prefs.language = Language::En.code().to_string();
    let mut pub_en_state = DesktopState::from_prefs(en_prefs, false);
    pub_en_state.creator = pub_state.creator.clone();
    pub_en_state.ui.active_view = ActiveView::Publish;
    let pub_en = render_shell(pub_en_state);
    assert!(pub_en.contains("Creator Publish Center"));

    // Mark Douyin task complete via CLI match.
    let dy_tid = state
        .creator
        .publish_tasks
        .iter()
        .find(|t| t.platform == PublishPlatform::Douyin)
        .unwrap()
        .id
        .clone();
    let done = client
        .request(MessageBody::CompleteManualPublishTask(
            CompleteManualPublishRequest {
                publish_task_id: dy_tid,
                remote_id: None,
                remote_url: None,
                match_latest_via_cli: true,
            },
        ))
        .await
        .unwrap();
    state.apply_message(done);

    // SSR check: AddDownloadDialog renders open-publish-on-complete toggle, and Inspector renders publish button.
    let mut add_state = state.clone();
    add_state.ui.active_view = ActiveView::Tasks;
    add_state.ui.active_dialog = Some(ActiveDialog::AddDownload { initial_url: None });
    let add_html = render_shell(add_state);
    assert!(add_html.contains("chk-open-publish-draft"));

    let tlist = client.request(MessageBody::ListTasks).await.unwrap();
    state.apply_message(tlist);
    if let Some(tid) = state.tasks.keys().next().cloned() {
        let mut insp_state = state.clone();
        insp_state.ui.active_dialog = None;
        insp_state.ui.active_view = ActiveView::Tasks;
        insp_state.active_inspector_id = Some(tid);
        let insp_html = render_shell(insp_state);
        assert!(insp_html.contains("btn-inspector-publish"));
    }

    client.shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}
