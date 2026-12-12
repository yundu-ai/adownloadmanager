use crate::common;
use adm_ipc::{
    DownloadSubtitlesRequest, ExternalToolKindDto, FetchSubtitlesFromUrlRequest, MessageBody,
    OpenDownSubRequest, SetExternalToolPathRequest, SubtitleProtocolKind, SubtitleSourceKind,
    SubtitleTrackDto,
};
use adm_platform::tools::{FakeExternalToolRunner, FakeToolResponse};
use adm_platform::PlatformAction;
use adm_store::TaskStore;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

async fn spawn_failing_subtitle_server() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            tokio::spawn(async move {
                let mut buf = vec![0u8; 2048];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("/");
                let resp = if path.contains("empty") {
                    "HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                } else {
                    "HTTP/1.1 403 Forbidden\r\nContent-Length: 9\r\nConnection: close\r\n\r\nforbidden"
                };
                let _ = sock.write_all(resp.as_bytes()).await;
            });
        }
    });
    addr
}

#[tokio::test]
async fn falls_back_to_yt_dlp_bilibili_cli_and_downsub_when_direct_fetch_fails() {
    let dir = common::temp_test_dir("creator_t05_fallback");
    let store = TaskStore::open_in_memory().unwrap();
    let (ws_addr, mgr, _clock, platform) =
        common::spawn_daemon_with_clock_and_platform(dir.clone(), store, "tok-t05").await;
    let failing_addr = spawn_failing_subtitle_server().await;

    // Create dummy executable files for yt-dlp and bili so tool resolver finds them via Custom path.
    let fake_ytdlp_bin = dir.join("yt-dlp");
    let fake_bili_bin = dir.join("bili");
    std::fs::write(&fake_ytdlp_bin, b"bin").unwrap();
    std::fs::write(&fake_bili_bin, b"bin").unwrap();

    let fake_runner = Arc::new(FakeExternalToolRunner::new());
    fake_runner.add_handler(|inv| {
        let stem = inv.program.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if stem == "yt-dlp" && inv.args.iter().any(|a| a == "--write-subs") {
            // Find `-o <template>` and write a VTT file into that directory.
            if let Some(pos) = inv.args.iter().position(|a| a == "-o") {
                if let Some(tpl) = inv.args.get(pos + 1) {
                    let parent = PathBuf::from(tpl).parent().unwrap().to_path_buf();
                    let _ = std::fs::create_dir_all(&parent);
                    let vtt_path = parent.join("sub.zh-Hans.vtt");
                    let _ = std::fs::write(
                        &vtt_path,
                        "WEBVTT\n\n00:00:01.000 --> 00:00:03.000\n来自 yt-dlp 兜底字幕\n",
                    );
                }
            }
            return Some(FakeToolResponse::ok("[info] Writing video subtitles"));
        }
        if stem == "bili" && inv.args.first().map(String::as_str) == Some("video") {
            return Some(FakeToolResponse::ok(
                "1\n00:00:02,000 --> 00:00:04,500\n来自 bilibili-cli 兜底字幕\n",
            ));
        }
        Some(FakeToolResponse::ok("1.0.0"))
    });
    mgr.set_tool_runner(fake_runner.clone());
    mgr.set_data_dir(dir.join("data"));

    let mut ws = common::connect_ws(ws_addr, "tok-t05").await;
    let _ = common::send_req(
        &mut ws,
        1,
        MessageBody::SetExternalToolPath(SetExternalToolPathRequest {
            tool: ExternalToolKindDto::YtDlp,
            custom_path: fake_ytdlp_bin.display().to_string(),
        }),
    )
    .await;
    let _ = common::send_req(
        &mut ws,
        2,
        MessageBody::SetExternalToolPath(SetExternalToolPathRequest {
            tool: ExternalToolKindDto::BilibiliCli,
            custom_path: fake_bili_bin.display().to_string(),
        }),
    )
    .await;

    // 1. Direct YouTube timedtext returns 403 -> automatically falls back to yt-dlp.
    let yt_reply = common::send_req(
        &mut ws,
        3,
        MessageBody::DownloadSubtitles(DownloadSubtitlesRequest {
            tracks: vec![SubtitleTrackDto {
                id: "yt_zh".into(),
                url: format!("http://{failing_addr}/api/timedtext?v=abc&tlang=zh-Hans"),
                language: "zh-Hans".into(),
                label: "Chinese".into(),
                source_kind: SubtitleSourceKind::AutoTranslated,
                protocol: SubtitleProtocolKind::YoutubeTimedtext,
                ..Default::default()
            }],
            title: Some("YouTube Talk".into()),
            page_url: Some("https://www.youtube.com/watch?v=abc".into()),
            save_dir: Some(dir.display().to_string()),
            ..Default::default()
        }),
    )
    .await;
    let MessageBody::SubtitlesDownloadResult(yt_res) = yt_reply.body else {
        panic!("expected SubtitlesDownloadResult, got {:?}", yt_reply.body);
    };
    assert_eq!(yt_res.fallback_used.as_deref(), Some("yt_dlp"));
    assert_eq!(yt_res.output_paths.len(), 1);
    let yt_txt = std::fs::read_to_string(&yt_res.output_paths[0]).unwrap();
    assert!(yt_txt.contains("来自 yt-dlp 兜底字幕"));

    // 2. Direct page URL fetch for Bilibili routes to bilibili-cli.
    let bili_reply = common::send_req(
        &mut ws,
        4,
        MessageBody::FetchSubtitlesFromUrl(FetchSubtitlesFromUrlRequest {
            page_url: "https://www.bilibili.com/video/BV1ABcsztEcY".into(),
            title: Some("Bili Video".into()),
            languages: vec!["zh-Hans".into()],
            save_dir: Some(dir.display().to_string()),
            ..Default::default()
        }),
    )
    .await;
    let MessageBody::SubtitlesDownloadResult(bili_res) = bili_reply.body else {
        panic!("expected SubtitlesDownloadResult, got {:?}", bili_reply.body);
    };
    assert_eq!(bili_res.fallback_used.as_deref(), Some("bilibili_cli"));
    let bili_txt = std::fs::read_to_string(&bili_res.output_paths[0]).unwrap();
    assert!(bili_txt.contains("来自 bilibili-cli 兜底字幕"));

    // 3. When CLI fallback is disabled, returns DownSub URL cleanly without failing crash.
    let snap = common::send_req(&mut ws, 5, MessageBody::GetSettings).await;
    let MessageBody::SettingsSnapshot { mut settings, .. } = snap.body else {
        panic!("expected SettingsSnapshot");
    };
    settings.subtitle_preferences.enable_cli_fallback = false;
    let _ = common::send_req(&mut ws, 6, MessageBody::UpdateSettings { settings }).await;

    let ds_reply = common::send_req(
        &mut ws,
        7,
        MessageBody::FetchSubtitlesFromUrl(FetchSubtitlesFromUrlRequest {
            page_url: "https://www.youtube.com/watch?v=xyz".into(),
            title: Some("Fallback Video".into()),
            languages: vec!["zh-Hans".into()],
            save_dir: Some(dir.display().to_string()),
            ..Default::default()
        }),
    )
    .await;
    let MessageBody::SubtitlesDownloadResult(ds_res) = ds_reply.body else {
        panic!("expected SubtitlesDownloadResult with downsub_url, got {:?}", ds_reply.body);
    };
    assert!(ds_res.output_paths.is_empty());
    assert_eq!(
        ds_res.downsub_url.as_deref(),
        Some("https://downsub.com/?url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3Dxyz")
    );

    // 4. OpenDownSubFallback triggers OsPlatform::open_url and returns session DTO.
    let open_reply = common::send_req(
        &mut ws,
        8,
        MessageBody::OpenDownSubFallback(OpenDownSubRequest {
            page_url: "https://www.youtube.com/watch?v=xyz".into(),
            page_title: Some("Fallback Video".into()),
            save_dir: Some(dir.display().to_string()),
        }),
    )
    .await;
    assert!(matches!(open_reply.body, MessageBody::DownSubSessionStarted(_)));
    assert!(platform.actions().iter().any(|a| matches!(
        a,
        PlatformAction::OpenUrl(u) if u == "https://downsub.com/?url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3Dxyz"
    )));
}
