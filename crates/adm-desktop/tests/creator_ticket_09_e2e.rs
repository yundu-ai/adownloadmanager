use adm_core::{compute_file_checksum, ChecksumAlgorithm};
use adm_daemon::{run_ws_server_on_listener, DownloadManager};
use adm_desktop::app::{IpcHandle, ShellRoot};
use adm_desktop::i18n::Language;
use adm_desktop::ipc_client::{AdmWsClient, WsClientConfig, WsEvent};
use adm_desktop::prefs::DesktopUiPrefs;
use adm_desktop::state::{ActiveView, ConnectionStatus, DesktopState, SettingsTab};
use adm_ipc::{
    AuthStatus, CreatePublishAccountRequest, ExternalToolKindDto, ExternalToolProgressEvent,
    FetchSubtitlesFromUrlRequest, InstallExternalToolRequest, MessageBody, OpenDownSubRequest,
    PublishAccountAuthEvent, PublishAdapterKind, PublishPlatform, SetExternalToolPathRequest,
    StartPublishAccountLoginRequest, SubtitleOutputFormatDto, ToolPathSourceDto,
    UpdatePublishAccountRequest,
};
use adm_platform::tools::{FakeExternalToolRunner, FakeToolResponse};
use adm_platform::{FakeOsPlatform, PlatformAction};
use adm_store::TaskStore;
use dioxus::prelude::*;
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
fn CreatorSsrHarness(initial: HarnessState) -> Element {
    let state = use_signal(move || initial.0.clone());
    rsx! {
        ShellRoot { state, ipc: IpcHandle::noop() }
    }
}

fn render_shell(state: DesktopState) -> String {
    dioxus_ssr::render_element(rsx! {
        CreatorSsrHarness { initial: HarnessState(state) }
    })
}

async fn spawn_release_server(payload: Vec<u8>) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let body = payload.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 2048];
                let _ = sock.read(&mut buf).await;
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = sock.write_all(head.as_bytes()).await;
                let _ = sock.write_all(&body).await;
            });
        }
    });
    addr
}

#[tokio::test]
async fn tools_center_multi_account_and_subtitles_roundtrip_and_ssr_render() {
    let dir = std::env::temp_dir().join(format!("adm_desktop_t09_{}", uuid::Uuid::new_v4()));
    let data_dir = dir.join("portable_data");
    std::fs::create_dir_all(&data_dir).unwrap();

    let platform = Arc::new(FakeOsPlatform::new());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let store = TaskStore::open_in_memory().unwrap();
    let mgr = DownloadManager::with_platform(
        dir.clone(),
        "tok-desk-09".into(),
        addr.port(),
        store,
        platform.clone(),
    )
    .unwrap();

    let fake_bili = dir.join("bili");
    let fake_douyin = dir.join("douyin-open-cli");
    std::fs::write(&fake_bili, b"bin").unwrap();
    std::fs::write(&fake_douyin, b"bin").unwrap();

    let runner = Arc::new(FakeExternalToolRunner::new());
    runner.add_handler(|inv| {
        let stem = inv.program.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if stem == "biliup" && inv.args.iter().any(|a| a == "--version") {
            return Some(FakeToolResponse::ok("biliup 1.3.8"));
        }
        if stem == "python3" || stem == "python" {
            return Some(FakeToolResponse::ok("Python 3.12.2"));
        }
        if stem == "bili" && inv.args.first().map(String::as_str) == Some("video") {
            return Some(FakeToolResponse::ok("1\n00:00:01,000 --> 00:00:03,000\n桌面端快捷字幕\n"));
        }
        if stem == "douyin-open-cli" {
            if inv.args.contains(&"--begin".to_string()) {
                return Some(FakeToolResponse::ok(r#"{"qr_image_path":"/tmp/qr_t09.png"}"#));
            }
            if inv.args.contains(&"--complete".to_string()) {
                return Some(FakeToolResponse::ok(r#"{"authenticated":true,"open_id":"dy_09"}"#));
            }
            if inv.args.starts_with(&["auth".into(), "status".into()]) {
                return Some(FakeToolResponse::ok(
                    r#"{"authenticated":true,"open_id":"dy_09","nickname":"抖音主号昵称"}"#,
                ));
            }
        }
        Some(FakeToolResponse::ok("1.0.0"))
    });
    mgr.set_tool_runner(runner);
    mgr.set_data_dir(data_dir.clone());
    mgr.set_platform_target_override(Some(("macos".into(), "aarch64".into())));

    let server_mgr = mgr.clone();
    tokio::spawn(async move {
        let _ = run_ws_server_on_listener(listener, server_mgr).await;
    });

    let (client, mut rx) = AdmWsClient::start(WsClientConfig::with_token(addr.port(), "tok-desk-09"));
    let mut state = DesktopState::default();

    // Hydrate until initial ExternalToolsList arrives automatically on connect.
    timeout(Duration::from_secs(5), async {
        while let Some(ev) = rx.recv().await {
            if let WsEvent::Message(msg) = ev {
                state.apply_message(msg);
                if state.creator.external_tools.len() == 4 {
                    break;
                }
            }
        }
    })
    .await
    .expect("timed out hydrating external tools");

    // 1. Install biliup via local release server (good SHA256) and reject mismatch.
    let bin_bytes = b"#!/bin/sh\necho biliup 1.3.8\n".to_vec();
    let sample = dir.join("sample_biliup");
    std::fs::write(&sample, &bin_bytes).unwrap();
    let sha = compute_file_checksum(&sample, ChecksumAlgorithm::Sha256).unwrap();
    let rel_addr = spawn_release_server(bin_bytes).await;
    let rel_url = format!("http://{rel_addr}/biliup");

    let bad_res = client
        .request(MessageBody::InstallExternalTool(InstallExternalToolRequest {
            tool: ExternalToolKindDto::Biliup,
            download_url_override: Some(rel_url.clone()),
            expected_sha256_override: Some("f".repeat(64)),
            force: true,
        }))
        .await
        .unwrap();
    assert!(matches!(bad_res, MessageBody::Error { ref code, .. } if code == "tool_checksum_mismatch"));

    let ok_res = client
        .request(MessageBody::InstallExternalTool(InstallExternalToolRequest {
            tool: ExternalToolKindDto::Biliup,
            download_url_override: Some(rel_url),
            expected_sha256_override: Some(sha),
            force: true,
        }))
        .await
        .unwrap();
    state.apply_message(ok_res);
    let biliup = state
        .creator
        .external_tools
        .iter()
        .find(|t| t.tool == ExternalToolKindDto::Biliup)
        .unwrap();
    assert!(biliup.installed);
    assert_eq!(biliup.source, ToolPathSourceDto::Managed);

    // Register fake douyin & bili paths so login & subtitle extraction work.
    for (tool, path) in [
        (ExternalToolKindDto::DouyinOpenCli, &fake_douyin),
        (ExternalToolKindDto::BilibiliCli, &fake_bili),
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

    // 2. Multi-account CRUD + QR login roundtrip.
    let c1 = client
        .request(MessageBody::CreatePublishAccount(CreatePublishAccountRequest {
            platform: PublishPlatform::Bilibili,
            alias: "B站矩阵1号".into(),
            set_default: true,
        }))
        .await
        .unwrap();
    state.apply_message(c1);
    let c2 = client
        .request(MessageBody::CreatePublishAccount(CreatePublishAccountRequest {
            platform: PublishPlatform::Douyin,
            alias: "抖音主账号".into(),
            set_default: true,
        }))
        .await
        .unwrap();
    state.apply_message(c2);
    assert_eq!(state.creator.publish_accounts.len(), 2);

    let dy_id = state
        .creator
        .publish_accounts
        .iter()
        .find(|a| a.platform == PublishPlatform::Douyin)
        .unwrap()
        .id
        .clone();

    let login_res = client
        .request(MessageBody::StartPublishAccountLogin(
            StartPublishAccountLoginRequest {
                account_id: dy_id.clone(),
                adapter: PublishAdapterKind::DouyinOpenCli,
            },
        ))
        .await
        .unwrap();
    state.apply_message(login_res);
    let dy_after = state
        .creator
        .publish_accounts
        .iter()
        .find(|a| a.id == dy_id)
        .unwrap();
    assert_eq!(dy_after.douyin_cli_auth_status, AuthStatus::Authenticated);
    assert_eq!(dy_after.remote_nickname.as_deref(), Some("抖音主号昵称"));

    let upd_acc = client
        .request(MessageBody::UpdatePublishAccount(UpdatePublishAccountRequest {
            account_id: dy_id.clone(),
            alias: Some("抖音核心号".into()),
            is_default: Some(true),
        }))
        .await
        .unwrap();
    state.apply_message(upd_acc);
    assert_eq!(
        state
            .creator
            .publish_accounts
            .iter()
            .find(|a| a.id == dy_id)
            .unwrap()
            .alias,
        "抖音核心号"
    );

    // 3. Subtitle preferences save + quick URL extract + DownSub open.
    let snap_msg = client.request(MessageBody::GetSettings).await.unwrap();
    state.apply_message(snap_msg);
    let mut next_settings = state.settings.clone();
    next_settings.subtitle_preferences.default_output_format = SubtitleOutputFormatDto::Vtt;
    next_settings.subtitle_preferences.default_bilingual_merge = true;
    next_settings.subtitle_preferences.preferred_translate_languages =
        vec!["en".into(), "zh-Hans".into()];
    let saved = client
        .request(MessageBody::UpdateSettings {
            settings: next_settings,
        })
        .await
        .unwrap();
    state.apply_message(saved);
    assert_eq!(
        state.settings.subtitle_preferences.default_output_format,
        SubtitleOutputFormatDto::Vtt
    );

    let sub_fetch = client
        .request(MessageBody::FetchSubtitlesFromUrl(FetchSubtitlesFromUrlRequest {
            page_url: "https://www.bilibili.com/video/BV1Desktop09".into(),
            title: Some("Desktop Quick Sub".into()),
            languages: vec!["zh-Hans".into()],
            save_dir: Some(dir.display().to_string()),
            ..Default::default()
        }))
        .await
        .unwrap();
    state.apply_message(sub_fetch);
    assert_eq!(
        state
            .creator
            .last_subtitle_fetch
            .as_ref()
            .and_then(|r| r.fallback_used.as_deref()),
        Some("bilibili_cli")
    );

    let ds = client
        .request(MessageBody::OpenDownSubFallback(OpenDownSubRequest {
            page_url: "https://www.youtube.com/watch?v=desk09".into(),
            page_title: Some("Desk YT".into()),
            save_dir: Some(dir.display().to_string()),
        }))
        .await
        .unwrap();
    state.apply_message(ds);
    assert!(platform
        .actions()
        .iter()
        .any(|a| matches!(a, PlatformAction::OpenUrl(u) if u.contains("downsub.com"))));

    // 4. SSR verification for ExternalTools tab, Subtitles tab, and Accounts view (with QR modal).
    let mut ssr_state = state.clone();
    ssr_state.set_connection_status(ConnectionStatus::Connected);
    ssr_state.creator.tool_progress.insert(
        ExternalToolKindDto::YtDlp,
        ExternalToolProgressEvent {
            tool: ExternalToolKindDto::YtDlp,
            stage: "verifying".into(),
            downloaded_bytes: 1024,
            total_bytes: Some(2048),
            message: "verifying sha256".into(),
        },
    );
    ssr_state.ui.active_view = ActiveView::Settings;
    ssr_state.ui.active_settings_tab = SettingsTab::ExternalTools;
    let tools_html = render_shell(ssr_state.clone());
    assert!(tools_html.contains("settings-tab-external_tools"));
    assert!(tools_html.contains("biliup 1.3.8"));
    assert!(tools_html.contains("uv tool install bilibili-cli"));

    ssr_state.ui.active_settings_tab = SettingsTab::Subtitles;
    let subs_html = render_shell(ssr_state.clone());
    assert!(subs_html.contains("settings-tab-subtitles"));
    assert!(subs_html.contains("zh-Hans"));
    assert!(subs_html.contains("btn-quick-downsub"));

    ssr_state.ui.active_view = ActiveView::Accounts;
    ssr_state.creator.active_qr_auth = Some(PublishAccountAuthEvent {
        session_id: "qr_test".into(),
        account_id: dy_id.clone(),
        adapter: PublishAdapterKind::DouyinOpenCli,
        state: "qr_ready".into(),
        qr_image_path: None,
        qr_text: Some("QR_ASCII_DEMO".into()),
        message: "scan QR code".into(),
        account: None,
    });
    let acc_html = render_shell(ssr_state.clone());
    assert!(acc_html.contains("view-accounts"));
    assert!(acc_html.contains("B站矩阵1号"));
    assert!(acc_html.contains("抖音核心号"));
    assert!(acc_html.contains("QR_ASCII_DEMO"));

    // Verify English locale rendering too.
    let mut en_prefs = DesktopUiPrefs::default();
    en_prefs.language = Language::En.code().to_string();
    let mut en_state = DesktopState::from_prefs(en_prefs, false);
    en_state.creator = ssr_state.creator.clone();
    en_state.ui.active_view = ActiveView::Accounts;
    let en_html = render_shell(en_state);
    assert!(en_html.contains("view-accounts"));

    // Delete account cleanup roundtrip.
    let del = client
        .request(MessageBody::DeletePublishAccount { account_id: dy_id })
        .await
        .unwrap();
    state.apply_message(del);
    assert_eq!(state.creator.publish_accounts.len(), 1);

    client.shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}
