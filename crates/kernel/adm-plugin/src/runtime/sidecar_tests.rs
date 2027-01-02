use adm_ipc::{
    PluginSubtitleFetchRequestDto, PluginTransferCanHandleRequestDto,
    PluginTransferExecuteRequestDto, PluginTransferProgressDto,
};
use serde_json::json;
use std::collections::HashMap;
use std::io::Cursor;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::runtime::sidecar::{
    build_sanitized_env_from, invoke_sidecar_hook, invoke_sidecar_subtitle_fetch,
    invoke_sidecar_transfer_can_handle, invoke_sidecar_transfer_execute, is_sensitive_env_key,
    read_frame, write_frame, SidecarSpec, MAX_FRAME_BYTES,
};
use crate::runtime::HookKind;
use crate::PluginError;

#[test]
fn framing_roundtrip_and_multiple_messages() {
    let mut buf = Vec::new();
    let msg1 = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}});
    let msg2 = json!({"jsonrpc": "2.0", "id": 2, "result": {"ok": true, "unicode": "测试"}});

    write_frame(&mut buf, &msg1).expect("write msg1");
    write_frame(&mut buf, &msg2).expect("write msg2");

    let mut cursor = Cursor::new(buf);
    assert_eq!(read_frame(&mut cursor).expect("read msg1"), Some(msg1));
    assert_eq!(read_frame(&mut cursor).expect("read msg2"), Some(msg2));
    assert_eq!(read_frame(&mut cursor).expect("eof"), None);
}

#[test]
fn framing_accepts_case_insensitive_and_extra_headers() {
    let body = r#"{"jsonrpc":"2.0","id":7,"result":42}"#;
    let raw = format!(
        "Content-Type: application/vscode-jsonrpc; charset=utf-8\r\ncontent-length: {}\r\n\r\n{}",
        body.len(),
        body
    );
    let mut cursor = Cursor::new(raw.into_bytes());
    let frame = read_frame(&mut cursor).expect("read valid frame").unwrap();
    assert_eq!(frame["id"], 7);
    assert_eq!(frame["result"], 42);
}

#[test]
fn framing_rejects_oversized_frames() {
    let raw = format!("Content-Length: {}\r\n\r\n{{}}", MAX_FRAME_BYTES + 1);
    let mut cursor = Cursor::new(raw.into_bytes());
    let err = read_frame(&mut cursor).expect_err("oversized inbound frame must fail");
    assert!(err.to_string().contains("exceeds maximum limit"));

    let huge = json!({ "blob": "a".repeat(MAX_FRAME_BYTES + 16) });
    let mut out = Vec::new();
    let err = write_frame(&mut out, &huge).expect_err("oversized outbound frame must fail");
    assert!(err.to_string().contains("exceeds maximum limit"));
}

#[test]
fn framing_rejects_malformed_headers_and_truncated_body() {
    let cases = [
        "NoColonHeader\r\n\r\n{}",
        "Content-Type: application/json\r\n\r\n{}",
        "Content-Length: not-a-number\r\n\r\n{}",
        "Content-Length: 0\r\n\r\n",
        "Content-Length: 10\r\nContent-Length: 20\r\n\r\n0123456789",
        "Content-Length: 20\r\n\r\n{\"short\":1}",
        "Content-Length: 5\r\n",
        "\r\n{}",
    ];
    for raw in cases {
        let mut cursor = Cursor::new(raw.as_bytes());
        assert!(
            read_frame(&mut cursor).is_err(),
            "expected error for malformed frame: {raw:?}"
        );
    }
}

#[test]
fn sanitized_env_isolates_host_and_blocks_sensitive_keys() {
    let host_env = vec![
        ("PATH".to_string(), "/usr/bin:/bin".to_string()),
        ("HOME".to_string(), "/Users/tester".to_string()),
        ("LANG".to_string(), "en_US.UTF-8".to_string()),
        ("CUSTOM_SAFE_FLAG".to_string(), "enabled".to_string()),
        ("UNLISTED_HOST_VAR".to_string(), "leak".to_string()),
        ("AWS_SECRET_ACCESS_KEY".to_string(), "topsecret".to_string()),
        ("MY_API_TOKEN".to_string(), "tok_123".to_string()),
        ("DYLD_INSERT_LIBRARIES".to_string(), "/evil.dylib".to_string()),
    ];
    let allowlist = vec![
        "CUSTOM_SAFE_FLAG".to_string(),
        "AWS_SECRET_ACCESS_KEY".to_string(),
        "MY_API_TOKEN".to_string(),
        "DYLD_INSERT_LIBRARIES".to_string(),
    ];

    let sanitized: HashMap<String, String> =
        build_sanitized_env_from(host_env, &allowlist).into_iter().collect();

    assert_eq!(sanitized.get("PATH").map(String::as_str), Some("/usr/bin:/bin"));
    assert_eq!(sanitized.get("HOME").map(String::as_str), Some("/Users/tester"));
    assert_eq!(sanitized.get("LANG").map(String::as_str), Some("en_US.UTF-8"));
    assert_eq!(
        sanitized.get("CUSTOM_SAFE_FLAG").map(String::as_str),
        Some("enabled")
    );
    assert!(!sanitized.contains_key("UNLISTED_HOST_VAR"));
    assert!(!sanitized.contains_key("AWS_SECRET_ACCESS_KEY"));
    assert!(!sanitized.contains_key("MY_API_TOKEN"));
    assert!(!sanitized.contains_key("DYLD_INSERT_LIBRARIES"));

    assert!(is_sensitive_env_key("GITHUB_TOKEN"));
    assert!(is_sensitive_env_key("db_password"));
    assert!(!is_sensitive_env_key("HTTP_PROXY"));
}

const MOCK_SIDECAR_PY: &str = r#"
import json, os, sys, time

def read_msg():
    headers = {}
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        text = line.decode("utf-8").strip()
        if not text:
            break
        k, v = text.split(":", 1)
        headers[k.strip().lower()] = v.strip()
    length = int(headers["content-length"])
    body = sys.stdin.buffer.read(length)
    return json.loads(body.decode("utf-8"))

def write_msg(obj):
    raw = json.dumps(obj).encode("utf-8")
    sys.stdout.buffer.write(f"Content-Length: {len(raw)}\r\n\r\n".encode("ascii") + raw)
    sys.stdout.buffer.flush()

mode = sys.argv[1]

while True:
    msg = read_msg()
    if msg is None:
        break
    method = msg.get("method")
    req_id = msg.get("id")
    params = msg.get("params") or {}

    if method == "initialize":
        write_msg({"jsonrpc": "2.0", "id": req_id, "result": {"serverInfo": {"name": "mock"}}})
        continue

    if mode == "hook":
        if params.get("abstain"):
            write_msg({"jsonrpc": "2.0", "id": req_id, "result": None})
        else:
            write_msg({
                "jsonrpc": "2.0",
                "id": req_id,
                "result": {
                    "method": method,
                    "seen_allowed": os.environ.get("ADM_TEST_SAFE_ENV"),
                    "seen_secret": os.environ.get("ADM_TEST_SECRET_TOKEN"),
                },
            })
        break

    if mode == "can_handle":
        url = params.get("url", "")
        write_msg({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {
                "can_handle": "example.com" in url,
                "mode": "sidecar-mock",
                "reason": "matched host",
            },
        })
        break

    if mode == "transfer_ok":
        for pct, downloaded in [(25.0, 256), (75.0, 768)]:
            write_msg({
                "jsonrpc": "2.0",
                "method": "$/progress",
                "params": {
                    "task_id": params["task_id"],
                    "stage": "downloading",
                    "downloaded_bytes": downloaded,
                    "total_bytes": 1024,
                    "speed_bps": 512,
                    "percent": pct,
                    "message": f"at {pct}%",
                },
            })
        write_msg({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {
                "output_path": params["output_path"],
                "total_bytes": 1024,
                "title": "Demo Video",
                "executor_plugin_id": "mock.sidecar",
            },
        })
        break

    if mode == "transfer_cancel":
        write_msg({
            "jsonrpc": "2.0",
            "method": "$/progress",
            "params": {
                "task_id": params["task_id"],
                "stage": "starting",
                "downloaded_bytes": 64,
            },
        })
        # Wait for $/cancelRequest notification, then respond with JSON-RPC cancelled error.
        next_msg = read_msg()
        if next_msg and next_msg.get("method") == "$/cancelRequest":
            write_msg({
                "jsonrpc": "2.0",
                "id": req_id,
                "error": {"code": -32800, "message": "cancelled by client"},
            })
        break

    if mode == "transfer_cancel_hang":
        write_msg({
            "jsonrpc": "2.0",
            "method": "$/progress",
            "params": {"task_id": params["task_id"], "stage": "stuck", "downloaded_bytes": 0},
        })
        time.sleep(10)
        break

    if mode == "subtitle":
        write_msg({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {
                "provider_name": "mock-sub",
                "tracks": [{
                    "language": "en",
                    "label": "English",
                    "format": "vtt",
                    "content": "WEBVTT\n\n00:00:00.000 --> 00:00:01.000\nHello",
                    "is_auto_generated": False,
                }],
            },
        })
        break

    if mode == "hang":
        time.sleep(10)
        break
"#;

fn python_sidecar_spec(mode: &str, env_allowlist: Vec<String>) -> SidecarSpec {
    SidecarSpec {
        command: "python3".to_string(),
        args: vec![
            "-u".to_string(),
            "-c".to_string(),
            MOCK_SIDECAR_PY.to_string(),
            mode.to_string(),
        ],
        working_dir: None,
        env_allowlist,
    }
}

#[test]
fn sidecar_hook_returns_value_and_none_when_abstaining() {
    let spec = python_sidecar_spec("hook", vec!["ADM_TEST_SAFE_ENV".to_string()]);
    let out = invoke_sidecar_hook(&spec, HookKind::ResolveUrl, &json!({"url": "https://a.test"}), 5_000)
        .expect("hook should succeed")
        .expect("hook should return Some");
    assert_eq!(out["method"], "hooks/resolve_url");
    assert!(out["seen_secret"].is_null());

    let abstained = invoke_sidecar_hook(&spec, HookKind::BeforeDownload, &json!({"abstain": true}), 5_000)
        .expect("abstaining hook should succeed");
    assert!(abstained.is_none());
}

#[test]
fn sidecar_transfer_can_handle_and_execute_with_streaming_progress() {
    let probe_spec = python_sidecar_spec("can_handle", Vec::new());
    let probe = invoke_sidecar_transfer_can_handle(
        &probe_spec,
        &PluginTransferCanHandleRequestDto {
            url: "https://example.com/watch?v=1".to_string(),
            host: "example.com".to_string(),
            headers: HashMap::new(),
        },
        5_000,
    )
    .expect("canHandle should succeed");
    assert!(probe.can_handle);
    assert_eq!(probe.mode.as_deref(), Some("sidecar-mock"));

    let exec_spec = python_sidecar_spec("transfer_ok", Vec::new());
    let cancel_flag = Arc::new(AtomicBool::new(false));
    let mut events: Vec<PluginTransferProgressDto> = Vec::new();
    let result = invoke_sidecar_transfer_execute(
        &exec_spec,
        &PluginTransferExecuteRequestDto {
            task_id: "task-42".to_string(),
            url: "https://example.com/watch?v=1".to_string(),
            output_path: "/tmp/demo.mp4".to_string(),
            ..Default::default()
        },
        cancel_flag,
        |progress| events.push(progress),
        5_000,
    )
    .expect("transfer/execute should succeed");

    assert_eq!(result.output_path, "/tmp/demo.mp4");
    assert_eq!(result.total_bytes, 1024);
    assert_eq!(result.title.as_deref(), Some("Demo Video"));
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].downloaded_bytes, 256);
    assert_eq!(events[1].downloaded_bytes, 768);
}

#[test]
fn sidecar_transfer_cancel_sends_cancel_request_and_kills_unresponsive_child() {
    // 1. Cooperative sidecar reacts to $/cancelRequest immediately.
    let spec = python_sidecar_spec("transfer_cancel", Vec::new());
    let cancel_flag = Arc::new(AtomicBool::new(false));
    let flag_clone = Arc::clone(&cancel_flag);

    let err = invoke_sidecar_transfer_execute(
        &spec,
        &PluginTransferExecuteRequestDto {
            task_id: "task-cancel-1".to_string(),
            url: "https://example.com/v".to_string(),
            output_path: "/tmp/c1.mp4".to_string(),
            ..Default::default()
        },
        cancel_flag,
        move |_progress| {
            flag_clone.store(true, Ordering::Relaxed);
        },
        5_000,
    )
    .expect_err("cancelled transfer must return error");
    assert!(err.to_string().contains("cancelled"));

    // 2. Unresponsive sidecar is force-killed after cancel grace period.
    let hang_spec = python_sidecar_spec("transfer_cancel_hang", Vec::new());
    let cancel_flag2 = Arc::new(AtomicBool::new(false));
    let flag_clone2 = Arc::clone(&cancel_flag2);
    let started = Instant::now();

    let err2 = invoke_sidecar_transfer_execute(
        &hang_spec,
        &PluginTransferExecuteRequestDto {
            task_id: "task-cancel-2".to_string(),
            url: "https://example.com/v".to_string(),
            output_path: "/tmp/c2.mp4".to_string(),
            ..Default::default()
        },
        cancel_flag2,
        move |_progress| {
            flag_clone2.store(true, Ordering::Relaxed);
        },
        5_000,
    )
    .expect_err("force-killed transfer must return error");
    assert!(err2.to_string().contains("cancelled"));
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "unresponsive sidecar should be killed promptly after grace period"
    );
}

#[test]
fn sidecar_subtitle_fetch_and_timeout_enforcement() {
    let sub_spec = python_sidecar_spec("subtitle", Vec::new());
    let resp = invoke_sidecar_subtitle_fetch(
        &sub_spec,
        &PluginSubtitleFetchRequestDto {
            page_url: "https://example.com/watch?v=1".to_string(),
            host: "example.com".to_string(),
            languages: vec!["en".to_string()],
            ..Default::default()
        },
        5_000,
    )
    .expect("subtitle/fetch should succeed");
    assert_eq!(resp.provider_name.as_deref(), Some("mock-sub"));
    assert_eq!(resp.tracks.len(), 1);
    assert_eq!(resp.tracks[0].language, "en");

    let hang_spec = python_sidecar_spec("hang", Vec::new());
    let started = Instant::now();
    let err = invoke_sidecar_hook(&hang_spec, HookKind::CaptureEnrich, &json!({}), 250)
        .expect_err("hanging sidecar must time out");
    assert!(matches!(err, PluginError::Timeout(250)));
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "timeout must kill hanging child promptly"
    );
}
