use std::collections::HashMap;
use std::path::Path;

use adm_ipc::{
    PluginAfterDownloadRequestDto, PluginCapability, PluginResolveUrlRequestDto, PluginStatus,
};
use adm_platform::tools::FakeToolResponse;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::Duration;

use crate::common::{
    connect_ws, make_payload, spawn_inspectable_range_server, submit_file_ws, wait_for_status,
};

use super::{
    approve_plugin_ws, ensure_example_wasm_bytes, find_plugin, list_plugins_ws, reload_plugins_ws,
    resolve_url_ws, spawn_isolated_plugin_daemon, update_plugin_settings_ws,
    wait_for_file_non_empty, wait_for_plugin_diagnostic, write_js_plugin, write_wasm_plugin,
    TEST_TOKEN,
};

const JS_LIFECYCLE_SCRIPT: &str = r#"
function on_resolve_url(req) {
  const u = req.url;
  const target = (u.endsWith("/meta") || u.includes("/redirect") || u.includes("/blocked")) ? u : `${u}/meta`;
  const resp = adm.httpRequest({ method: "GET", url: target, headers: req.headers ?? {} });
  if (resp.status < 200 || resp.status >= 300) throw new Error(`upstream status ${resp.status}`);
  const data = JSON.parse(resp.body);
  return { download_url: data.download_url, filename: data.filename || null, metadata: { runtime: "js" } };
}
function before_download(req) {
  const s = adm.getSettings();
  const out = { headers_patch: { "X-ADM-Js-Plugin": s.custom_header_value || "ok" } };
  if (s.filename_prefix) out.filename = s.filename_prefix + req.filename;
  return out;
}
function after_download(req) {
  const s = adm.getSettings();
  if (s.trigger_error) throw new Error("js intentional after_download failure");
  if (s.fs_read_path) adm.fsReadText(s.fs_read_path);
  if (s.fs_write_path) adm.fsWriteText(s.fs_write_path, "security-probe");
  const meta = JSON.stringify({ task_id: req.task_id, filename: req.filename, runtime: "js" });
  const created = [];
  if (s.write_artifact_sidecar !== false) {
    const sidecar = `${req.output_path}.meta.json`;
    adm.fsWriteText(sidecar, meta);
    created.push(sidecar);
  }
  if (s.plugin_data_file) {
    adm.fsWriteText(s.plugin_data_file, meta);
    created.push(s.plugin_data_file);
  }
  let notes = "js after_download ok";
  if (s.run_program) {
    const args = (s.run_args && s.run_args.length) ? s.run_args : [req.output_path];
    const out = adm.runProcess(s.run_program, args);
    notes = `proc:${out.exit_code}:${out.stdout.trim()}`;
  }
  return { notes, artifacts_created: created };
}
"#;

const TS_LIFECYCLE_SCRIPT: &str = r#"
interface LifecycleSettings {
  filename_prefix?: string; custom_header_value?: string; write_artifact_sidecar?: boolean;
  plugin_data_file?: string; run_program?: string; run_args?: string[];
  fs_read_path?: string; fs_write_path?: string; trigger_error?: boolean;
}
export function on_resolve_url(req: { url: string; headers?: Record<string, string> }) {
  const u: string = req.url;
  const target = (u.endsWith("/meta") || u.includes("/redirect") || u.includes("/blocked")) ? u : `${u}/meta`;
  const resp = adm.httpRequest({ method: "GET", url: target, headers: req.headers ?? {} });
  if (resp.status < 200 || resp.status >= 300) throw new Error(`upstream status ${resp.status}`);
  const data = JSON.parse(resp.body) as { download_url: string; filename?: string };
  return { download_url: data.download_url, filename: data.filename ?? null, metadata: { runtime: "ts" } };
}
export function before_download(req: { filename: string }) {
  const s = adm.getSettings() as LifecycleSettings;
  const out: { headers_patch: Record<string, string>; filename?: string } = {
    headers_patch: { "X-ADM-Ts-Plugin": s.custom_header_value || "ok" },
  };
  if (s.filename_prefix) out.filename = `${s.filename_prefix}${req.filename}`;
  return out;
}
export function after_download(req: { task_id: string; filename: string; output_path: string }) {
  const s = adm.getSettings() as LifecycleSettings;
  if (s.trigger_error) throw new Error("ts intentional after_download failure");
  if (s.fs_read_path) adm.fsReadText(s.fs_read_path);
  if (s.fs_write_path) adm.fsWriteText(s.fs_write_path, "security-probe");
  const meta = JSON.stringify({ task_id: req.task_id, filename: req.filename, runtime: "ts" });
  const created: string[] = [];
  if (s.write_artifact_sidecar !== false) {
    const sidecar = `${req.output_path}.meta.json`;
    adm.fsWriteText(sidecar, meta);
    created.push(sidecar);
  }
  if (s.plugin_data_file) { adm.fsWriteText(s.plugin_data_file, meta); created.push(s.plugin_data_file); }
  let notes = "ts after_download ok";
  if (s.run_program) {
    const args = s.run_args?.length ? s.run_args : [req.output_path];
    const out = adm.runProcess(s.run_program, args);
    notes = `proc:${out.exit_code}:${out.stdout.trim()}`;
  }
  return { notes, artifacts_created: created };
}
"#;

async fn spawn_resolve_mock_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let base = format!("http://{addr}");
    let base_srv = base.clone();

    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let base_req = base_srv.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 4096];
                let Ok(n) = sock.read(&mut buf).await else { return };
                if n == 0 { return; }
                let raw = String::from_utf8_lossy(&buf[..n]);
                let path = raw.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("/");
                let response = match path {
                    "/item/meta" => {
                        let body = json!({
                            "download_url": format!("{base_req}/files/resolved.mp4"),
                            "filename": "resolved-clip.mp4"
                        })
                        .to_string();
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        )
                    }
                    "/redirect-to-blocked" => {
                        "HTTP/1.1 302 Found\r\nLocation: http://blocked.example.test/secret\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into()
                    }
                    _ => "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(),
                };
                let _ = sock.write_all(response.as_bytes()).await;
                let _ = sock.shutdown().await;
            });
        }
    });
    base
}

fn install_lifecycle_plugin(
    plugins_dir: &Path,
    plugin_id: &str,
    runtime: &str,
    capabilities: &[&str],
    permissions: Value,
) {
    let entry = match runtime {
        "wasm" => "plugin.wasm",
        "ts" => "plugin.ts",
        _ => "plugin.js",
    };
    let manifest = json!({
        "schema_version": 1,
        "id": plugin_id,
        "name": format!("Lifecycle {runtime}"),
        "version": "1.0.0",
        "runtime": runtime,
        "entry": entry,
        "priority": 200,
        "host_patterns": ["*"],
        "capabilities": capabilities,
        "permissions": permissions,
        "settings_schema": {
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "filename_prefix": { "type": "string", "default": "" },
                "custom_header_value": { "type": "string", "default": "ok" },
                "write_artifact_sidecar": { "type": "boolean", "default": true },
                "plugin_data_file": { "type": "string", "default": "" },
                "run_program": { "type": "string", "default": "" },
                "run_args": { "type": "array", "items": { "type": "string" }, "default": [] },
                "fs_read_path": { "type": "string", "default": "" },
                "fs_write_path": { "type": "string", "default": "" },
                "trigger_error": { "type": "boolean", "default": false }
            }
        }
    });
    if runtime == "wasm" {
        write_wasm_plugin(plugins_dir, plugin_id, &manifest, entry, ensure_example_wasm_bytes());
    } else if runtime == "ts" {
        write_js_plugin(plugins_dir, plugin_id, &manifest, Some((entry, TS_LIFECYCLE_SCRIPT)));
    } else {
        write_js_plugin(plugins_dir, plugin_id, &manifest, Some((entry, JS_LIFECYCLE_SCRIPT)));
    }
}

fn resolve_req(url: String, host: &str) -> PluginResolveUrlRequestDto {
    PluginResolveUrlRequestDto {
        url,
        host: host.into(),
        headers: HashMap::new(),
    }
}

fn has_perm_denied(diagnostics: &[String]) -> bool {
    diagnostics.iter().any(|d| {
        let lower = d.to_ascii_lowercase();
        lower.contains("not permitted") || lower.contains("permission denied")
    })
}

async fn verify_resolve_url_and_ssrf_for_runtime(runtime: &str) {
    let ctx = spawn_isolated_plugin_daemon(&format!("resolve_{runtime}")).await;
    let mut ws = connect_ws(ctx.addr, TEST_TOKEN).await;
    let mut seq = 0u64;
    let base_url = spawn_resolve_mock_server().await;
    let plugin_id = format!("community.resolve-{runtime}");

    install_lifecycle_plugin(
        &ctx.plugins_dir,
        &plugin_id,
        runtime,
        &["resolve_url"],
        json!({ "network": { "domains": ["127.0.0.1"] } }),
    );
    let list = reload_plugins_ws(&mut ws, &mut seq).await;
    assert_eq!(find_plugin(&list.plugins, &plugin_id).status, PluginStatus::PendingApproval);

    // Unapproved plugin must not execute
    let unapproved = resolve_url_ws(&mut ws, &mut seq, resolve_req(format!("{base_url}/item"), "127.0.0.1")).await;
    assert!(unapproved.resolved.is_none());

    // Approve and verify allowed domain resolves cleanly
    assert!(approve_plugin_ws(&mut ws, &mut seq, &plugin_id).await.ok);
    let allowed = resolve_url_ws(&mut ws, &mut seq, resolve_req(format!("{base_url}/item"), "127.0.0.1")).await;
    let resolved = allowed
        .resolved
        .unwrap_or_else(|| panic!("expected resolved URL ({runtime}), diags: {:?}", allowed.diagnostics));
    assert_eq!(resolved.download_url, format!("{base_url}/files/resolved.mp4"));
    assert_eq!(resolved.filename.as_deref(), Some("resolved-clip.mp4"));
    assert_eq!(resolved.resolved_by_plugin_id.as_deref(), Some(plugin_id.as_str()));

    // Disallowed domain is blocked with PermissionDenied
    let blocked = resolve_url_ws(
        &mut ws,
        &mut seq,
        resolve_req("http://blocked.example.test/meta".into(), "blocked.example.test"),
    )
    .await;
    assert!(blocked.resolved.is_none());
    assert!(has_perm_denied(&blocked.diagnostics), "expected PermissionDenied ({runtime}), got {:?}", blocked.diagnostics);

    // HTTP 302 redirect from allowed domain to disallowed domain is blocked (SSRF redirect check)
    let ssrf = resolve_url_ws(
        &mut ws,
        &mut seq,
        resolve_req(format!("{base_url}/redirect-to-blocked"), "127.0.0.1"),
    )
    .await;
    assert!(ssrf.resolved.is_none());
    assert!(has_perm_denied(&ssrf.diagnostics), "expected SSRF redirect block ({runtime}), got {:?}", ssrf.diagnostics);
}

#[tokio::test]
async fn resolve_url_allows_whitelisted_domain_and_blocks_disallowed_and_ssrf_redirects() {
    verify_resolve_url_and_ssrf_for_runtime("js").await;
    verify_resolve_url_and_ssrf_for_runtime("ts").await;
    verify_resolve_url_and_ssrf_for_runtime("wasm").await;
}

async fn verify_download_hooks_and_boundaries_for_runtime(runtime: &str) {
    let ctx = spawn_isolated_plugin_daemon(&format!("hooks_{runtime}")).await;
    let mut ws = connect_ws(ctx.addr, TEST_TOKEN).await;
    let mut seq = 0u64;

    let payload = make_payload(0x55, 16 * 1024);
    let mut routes = HashMap::new();
    routes.insert("/video.bin".to_string(), payload.clone());
    let (base_url, server_state) = spawn_inspectable_range_server(routes, 0).await;

    let plugin_id = format!("community.hooks-{runtime}");
    install_lifecycle_plugin(
        &ctx.plugins_dir,
        &plugin_id,
        runtime,
        &["download_hooks"],
        json!({
            "fs": { "plugin_data": true, "download_artifacts": true },
            "process": { "programs": ["ffmpeg"] }
        }),
    );
    let _ = reload_plugins_ws(&mut ws, &mut seq).await;
    assert!(approve_plugin_ws(&mut ws, &mut seq, &plugin_id).await.ok);
    assert!(
        update_plugin_settings_ws(
            &mut ws,
            &mut seq,
            &plugin_id,
            json!({
                "filename_prefix": format!("{runtime}_patched_"),
                "custom_header_value": "ok",
                "write_artifact_sidecar": true,
                "plugin_data_file": "summary.json",
                "run_program": "ffmpeg",
                "run_args": ["-version"]
            }),
        )
        .await
        .ok
    );
    ctx.tool_runner.enqueue_response("ffmpeg", FakeToolResponse::ok("ffmpeg-fake-ok"));

    // Download triggers before_download (header + filename override) & after_download (fs + process)
    let task_id = submit_file_ws(&mut ws, &mut seq, format!("{base_url}/video.bin"), "video.bin", Some(true)).await;
    let done = wait_for_status(&mut ws, &mut seq, &task_id, "completed", Duration::from_secs(10)).await;

    let expected_name = format!("{runtime}_patched_video.bin");
    let expected_path = std::path::PathBuf::from(&done.output_path);
    assert_eq!(done.filename, expected_name);
    assert!(expected_path.starts_with(&ctx.download_dir));
    assert_eq!(expected_path.file_name().and_then(|n| n.to_str()), Some(expected_name.as_str()));
    assert_eq!(std::fs::read(&expected_path).unwrap(), payload);

    let expected_header = match runtime {
        "wasm" => "x-adm-wasm-plugin",
        "ts" => "x-adm-ts-plugin",
        _ => "x-adm-js-plugin",
    };
    let recorded_reqs = server_state.snapshot();
    assert!(
        recorded_reqs.iter().any(|r| r.headers.get(expected_header).map(String::as_str) == Some("ok")),
        "expected {expected_header}: ok ({runtime}), got {recorded_reqs:?}"
    );

    // Sidecar in output dir + plugin_data file + FakeExternalToolRunner invocation
    let sidecar_path = std::path::PathBuf::from(format!("{}.meta.json", done.output_path));
    let sidecar_json: Value = serde_json::from_str(&wait_for_file_non_empty(&sidecar_path, Duration::from_secs(5)).await).unwrap();
    assert_eq!(sidecar_json["runtime"], runtime);
    assert_eq!(sidecar_json["filename"], expected_name);

    let plugin_data_file = ctx.data_dir.join("plugin_data").join(&plugin_id).join("summary.json");
    assert!(wait_for_file_non_empty(&plugin_data_file, Duration::from_secs(5)).await.contains(&expected_name));

    let invocations = ctx.tool_runner.recorded_invocations();
    assert!(
        invocations.iter().any(|inv| inv.program == Path::new("ffmpeg") && inv.args == vec!["-version"]),
        "expected ffmpeg invocation ({runtime}), got {invocations:?}"
    );

    // Seed protected ADM files & sibling plugin_data for strict security boundary probes
    let publish_secret = ctx.data_dir.join("publish/accounts/secret.json");
    std::fs::create_dir_all(publish_secret.parent().unwrap()).unwrap();
    std::fs::write(&publish_secret, r#"{"cookie":"top-secret"}"#).unwrap();

    let adm_db = ctx.data_dir.join("adm.db");
    std::fs::write(&adm_db, "sqlite-secret").unwrap();

    let sibling_file = ctx.data_dir.join("plugin_data/community.other/private.txt");
    std::fs::create_dir_all(sibling_file.parent().unwrap()).unwrap();
    std::fs::write(&sibling_file, "sibling-secret").unwrap();

    let probe_req = PluginAfterDownloadRequestDto {
        task_id,
        url: format!("{base_url}/video.bin"),
        host: "127.0.0.1".into(),
        filename: expected_name,
        output_path: expected_path.display().to_string(),
        category: None,
        total_bytes: Some(payload.len() as u64),
    };

    let forbidden_cases = [
        ("disallowed_program", json!({ "write_artifact_sidecar": false, "run_program": "sh", "run_args": ["-c", "echo pwn"] }), "not permitted"),
        ("path_traversal", json!({ "write_artifact_sidecar": false, "fs_write_path": "../escape.txt" }), "traversal"),
        ("protected_publish_dir", json!({ "write_artifact_sidecar": false, "fs_read_path": publish_secret.display().to_string() }), "forbidden"),
        ("protected_adm_db", json!({ "write_artifact_sidecar": false, "fs_read_path": adm_db.display().to_string() }), "forbidden"),
        ("sibling_plugin_data", json!({ "write_artifact_sidecar": false, "fs_read_path": sibling_file.display().to_string() }), "forbidden"),
    ];

    let count_before_probes = ctx.tool_runner.recorded_invocations().len();
    for (label, settings, expected_needle) in forbidden_cases {
        assert!(update_plugin_settings_ws(&mut ws, &mut seq, &plugin_id, settings).await.ok);
        let artifact_dir = expected_path.parent().unwrap().to_path_buf();
        let outputs = ctx.mgr.plugin_registry().after_download(&probe_req, vec![artifact_dir]);
        assert!(outputs.is_empty(), "forbidden probe '{label}' ({runtime}) must fail");
        let list = list_plugins_ws(&mut ws, &mut seq).await;
        let diag = find_plugin(&list.plugins, &plugin_id).last_diagnostic.clone().unwrap_or_default();
        assert!(
            diag.to_ascii_lowercase().contains(expected_needle),
            "probe '{label}' ({runtime}) expected '{expected_needle}', got '{diag}'"
        );
    }

    assert_eq!(ctx.tool_runner.recorded_invocations().len(), count_before_probes);
    assert!(!ctx.data_dir.join("plugin_data/escape.txt").exists());
}

#[tokio::test]
async fn before_and_after_download_hooks_enforce_fs_and_process_boundaries_for_js_and_wasm() {
    verify_download_hooks_and_boundaries_for_runtime("js").await;
    verify_download_hooks_and_boundaries_for_runtime("ts").await;
    verify_download_hooks_and_boundaries_for_runtime("wasm").await;
}

async fn verify_failing_after_download_isolation(runtime: &str) {
    let ctx = spawn_isolated_plugin_daemon(&format!("after_fail_{runtime}")).await;
    let mut ws = connect_ws(ctx.addr, TEST_TOKEN).await;
    let mut seq = 0u64;

    let payload = make_payload(0x77, 8 * 1024);
    let mut routes = HashMap::new();
    routes.insert("/ok.bin".to_string(), payload.clone());
    let (base_url, _) = spawn_inspectable_range_server(routes, 0).await;

    let plugin_id = format!("community.failing-after-{runtime}");
    install_lifecycle_plugin(&ctx.plugins_dir, &plugin_id, runtime, &["download_hooks"], json!({}));
    let _ = reload_plugins_ws(&mut ws, &mut seq).await;
    assert!(
        update_plugin_settings_ws(
            &mut ws,
            &mut seq,
            &plugin_id,
            json!({ "trigger_error": true, "write_artifact_sidecar": false }),
        )
        .await
        .ok
    );

    let task_id = submit_file_ws(&mut ws, &mut seq, format!("{base_url}/ok.bin"), "ok.bin", Some(true)).await;
    let done = wait_for_status(&mut ws, &mut seq, &task_id, "completed", Duration::from_secs(10)).await;
    assert!(done.status.starts_with("completed"));

    let diag = wait_for_plugin_diagnostic(&mut ws, &mut seq, &plugin_id, "intentional after_download failure", Duration::from_secs(5)).await;
    assert!(!diag.is_empty());

    // Completed task remains completed and artifact stays intact
    let still_done = wait_for_status(&mut ws, &mut seq, &task_id, "completed", Duration::from_secs(2)).await;
    assert!(still_done.status.starts_with("completed"));
    assert_eq!(std::fs::read(&still_done.output_path).unwrap(), payload);
}

#[tokio::test]
async fn failing_after_download_records_diagnostic_without_failing_completed_task() {
    verify_failing_after_download_isolation("js").await;
    verify_failing_after_download_isolation("ts").await;
    verify_failing_after_download_isolation("wasm").await;
}

#[tokio::test]
async fn reserved_publish_and_ui_capabilities_return_explicit_diagnostic_errors() {
    let ctx = spawn_isolated_plugin_daemon("reserved_caps").await;
    let mut ws = connect_ws(ctx.addr, TEST_TOKEN).await;
    let mut seq = 0u64;

    write_js_plugin(
        &ctx.plugins_dir,
        "community.future-caps",
        &json!({
            "schema_version": 1,
            "id": "community.future-caps",
            "name": "Future Capabilities",
            "version": "1.0.0",
            "runtime": "declarative",
            "capabilities": ["capture", "publish", "ui"],
            "permissions": { "publish": { "platforms": ["bilibili"] } }
        }),
        None,
    );
    let _ = reload_plugins_ws(&mut ws, &mut seq).await;

    let pub_err = ctx
        .mgr
        .plugin_registry()
        .invoke_reserved_capability("community.future-caps", PluginCapability::Publish)
        .expect_err("publish must return reserved error");
    assert!(pub_err.to_string().contains("publish") && pub_err.to_string().contains("reserved"));

    let ui_err = ctx
        .mgr
        .plugin_registry()
        .invoke_reserved_capability("community.future-caps", PluginCapability::Ui)
        .expect_err("ui must return reserved error");
    assert!(ui_err.to_string().contains("ui") && ui_err.to_string().contains("reserved"));

    let list = list_plugins_ws(&mut ws, &mut seq).await;
    let summary = find_plugin(&list.plugins, "community.future-caps");
    assert!(summary
        .last_diagnostic
        .as_deref()
        .is_some_and(|d| d.contains("ui") && d.contains("reserved")));
}
