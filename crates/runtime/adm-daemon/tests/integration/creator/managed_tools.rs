use crate::common;
use adm_core::{compute_file_checksum, ChecksumAlgorithm};
use adm_ipc::{
    ExternalToolKindDto, InstallExternalToolRequest, MessageBody, SetExternalToolPathRequest,
    ToolPathSourceDto,
};
use adm_platform::tools::{FakeExternalToolRunner, FakeToolResponse};
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

async fn spawn_tool_release_server(payload: Vec<u8>) -> SocketAddr {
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
                    "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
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
async fn installs_verifies_sha256_overrides_path_and_reports_platform_limits() {
    let dir = common::temp_test_dir("creator_t04_tools");
    let portable_data = dir.join("portable_data");
    std::fs::create_dir_all(&portable_data).unwrap();
    let (ws_addr, mgr, _store) = common::spawn_test_daemon(dir.clone(), "tok-t04").await;

    let fake_runner = Arc::new(FakeExternalToolRunner::new());
    fake_runner.add_handler(|inv| {
        let stem = inv
            .program
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        if inv.args.iter().any(|a| a == "--version" || a == "-V") {
            match stem {
                "biliup" => Some(FakeToolResponse::ok("biliup 1.3.8")),
                "python3" | "python" => Some(FakeToolResponse::ok("Python 3.12.4")),
                _ => None,
            }
        } else {
            None
        }
    });
    mgr.set_tool_runner(fake_runner.clone());
    mgr.set_data_dir(portable_data.clone());
    mgr.set_platform_target_override(Some(("linux".into(), "aarch64".into())));

    let mut ws = common::connect_ws(ws_addr, "tok-t04").await;

    // 1. Initial listing surfaces Linux arm64 douyin limitation and Python hint for bilibili-cli.
    let list1 = common::send_req(&mut ws, 1, MessageBody::ListExternalTools).await;
    let MessageBody::ExternalToolsList { tools } = list1.body else {
        panic!("expected ExternalToolsList, got {:?}", list1.body);
    };
    assert_eq!(tools.len(), 4);
    let douyin = tools
        .iter()
        .find(|t| t.tool == ExternalToolKindDto::DouyinOpenCli)
        .unwrap();
    assert!(!douyin.platform_supported);
    assert!(douyin.platform_note.as_deref().unwrap_or("").contains("arm64"));
    let bili_cli = tools
        .iter()
        .find(|t| t.tool == ExternalToolKindDto::BilibiliCli)
        .unwrap();
    assert!(!bili_cli.managed_install_supported);
    assert!(bili_cli
        .install_hint
        .as_deref()
        .unwrap_or("")
        .contains("bilibili-cli"));

    // 2. Reject SHA256 mismatch cleanly without installing.
    let fake_binary = b"#!/bin/sh\necho biliup 1.3.8\n".to_vec();
    let sample_file = dir.join("sample_bin");
    std::fs::write(&sample_file, &fake_binary).unwrap();
    let good_sha = compute_file_checksum(&sample_file, ChecksumAlgorithm::Sha256).unwrap();
    let release_addr = spawn_tool_release_server(fake_binary).await;
    let release_url = format!("http://{release_addr}/biliup");

    let bad = common::send_req(
        &mut ws,
        2,
        MessageBody::InstallExternalTool(InstallExternalToolRequest {
            tool: ExternalToolKindDto::Biliup,
            download_url_override: Some(release_url.clone()),
            expected_sha256_override: Some("0".repeat(64)),
            force: true,
        }),
    )
    .await;
    assert!(matches!(bad.body, MessageBody::Error { ref code, .. } if code == "tool_checksum_mismatch"));
    assert!(!adm_platform::tools::managed_tool_binary_path(&portable_data, "biliup").exists());

    // 2b. Missing SHA256 digest is also refused cleanly (no unverified installs).
    let no_sha = common::send_req(
        &mut ws,
        20,
        MessageBody::InstallExternalTool(InstallExternalToolRequest {
            tool: ExternalToolKindDto::Biliup,
            download_url_override: Some(release_url.clone()),
            expected_sha256_override: None,
            force: true,
        }),
    )
    .await;
    assert!(matches!(no_sha.body, MessageBody::Error { ref code, .. } if code == "tool_checksum_missing"));

    // 3. Valid SHA256 installs atomically into portable data dir and reports Managed + version.
    let ok = common::send_req(
        &mut ws,
        3,
        MessageBody::InstallExternalTool(InstallExternalToolRequest {
            tool: ExternalToolKindDto::Biliup,
            download_url_override: Some(release_url),
            expected_sha256_override: Some(good_sha),
            force: true,
        }),
    )
    .await;
    let MessageBody::ExternalToolsList { tools: after_install } = ok.body else {
        panic!("expected ExternalToolsList after install, got {:?}", ok.body);
    };
    let biliup = after_install
        .iter()
        .find(|t| t.tool == ExternalToolKindDto::Biliup)
        .unwrap();
    assert!(biliup.installed);
    assert_eq!(biliup.source, ToolPathSourceDto::Managed);
    assert_eq!(biliup.version.as_deref(), Some("biliup 1.3.8"));

    // 4. Custom path overrides Managed path.
    let custom_bin = dir.join("custom_biliup");
    std::fs::write(&custom_bin, b"custom").unwrap();
    let set_custom = common::send_req(
        &mut ws,
        4,
        MessageBody::SetExternalToolPath(SetExternalToolPathRequest {
            tool: ExternalToolKindDto::Biliup,
            custom_path: custom_bin.display().to_string(),
        }),
    )
    .await;
    let MessageBody::ExternalToolsList { tools: after_custom } = set_custom.body else {
        panic!("expected ExternalToolsList");
    };
    let biliup_custom = after_custom
        .iter()
        .find(|t| t.tool == ExternalToolKindDto::Biliup)
        .unwrap();
    assert_eq!(biliup_custom.source, ToolPathSourceDto::Custom);
    assert_eq!(
        biliup_custom.resolved_path.as_deref(),
        Some(custom_bin.to_str().unwrap())
    );

    // 5. Python CLI managed install returns explicit guidance error.
    let py_err = common::send_req(
        &mut ws,
        5,
        MessageBody::InstallExternalTool(InstallExternalToolRequest {
            tool: ExternalToolKindDto::BilibiliCli,
            download_url_override: None,
            expected_sha256_override: None,
            force: false,
        }),
    )
    .await;
    assert!(matches!(py_err.body, MessageBody::Error { ref code, .. } if code == "tool_not_managed"));
}
