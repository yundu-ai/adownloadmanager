mod discovery_and_ipc;
mod js_pipeline_and_douyin;
mod lifecycle_and_permissions;
mod review_regressions;
mod wasm_wit_parity;

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, OnceLock};

use adm_daemon::DownloadManager;
use adm_ipc::{
    ApprovePluginPermissionsRequest, CaptureEnrichRequestDto, CaptureEnrichResponseDto,
    CaptureRuleDto, Envelope, ImportPluginRequest, MessageBody, PluginActionResultDto,
    PluginResolveUrlRequestDto, PluginResolveUrlResultDto, PluginSummaryDto, PluginsListPayload,
    RevokePluginPermissionsRequest, SetPluginEnabledRequest, SiteRule, UpdatePluginSettingsRequest,
};
use adm_platform::tools::FakeExternalToolRunner;
use futures_util::StreamExt;
use serde_json::Value;
use tokio::time::{sleep, timeout, Duration};
use tokio_tungstenite::tungstenite::Message;

use crate::common::{send_req, spawn_test_daemon, temp_test_dir, WsClient};

pub const TEST_TOKEN: &str = "plugin-it-token";

pub struct IsolatedPluginDaemon {
    pub addr: SocketAddr,
    pub mgr: DownloadManager,
    pub download_dir: PathBuf,
    pub data_dir: PathBuf,
    pub plugins_dir: PathBuf,
    pub tool_runner: Arc<FakeExternalToolRunner>,
}

/// Spawn an isolated daemon with temp `download_dir`, temp `data_dir`, and `FakeExternalToolRunner`.
pub async fn spawn_isolated_plugin_daemon(tag: &str) -> IsolatedPluginDaemon {
    let root = temp_test_dir(tag);
    let download_dir = root.join("downloads");
    let data_dir = root.join("data");
    let plugins_dir = data_dir.join("plugins");
    std::fs::create_dir_all(&download_dir).unwrap();
    std::fs::create_dir_all(&plugins_dir).unwrap();

    let (addr, mgr, _store) = spawn_test_daemon(download_dir.clone(), TEST_TOKEN).await;
    let tool_runner = Arc::new(FakeExternalToolRunner::new());
    mgr.set_tool_runner(tool_runner.clone());
    mgr.set_data_dir(data_dir.clone());

    IsolatedPluginDaemon {
        addr,
        mgr,
        download_dir,
        data_dir,
        plugins_dir,
        tool_runner,
    }
}

/// Locate or build once (via `OnceLock`) the real compiled Wasm Component (`wasm32-wasip2`).
pub fn ensure_example_wasm_bytes() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    BYTES.get_or_init(|| {
        let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .and_then(Path::parent)
            .expect("workspace root");
        let example_dir = workspace_root.join("examples").join("wasm-plugin-example");
        let manifest_path = example_dir.join("Cargo.toml");
        let wasm_path = example_dir
            .join("target")
            .join("wasm32-wasip2")
            .join("release")
            .join("adm_plugin_wasm_example.wasm");

        let needs_build = if !wasm_path.is_file() {
            true
        } else {
            let wasm_mtime = std::fs::metadata(&wasm_path)
                .and_then(|m| m.modified())
                .ok();
            let src_mtime = std::fs::metadata(example_dir.join("src").join("lib.rs"))
                .and_then(|m| m.modified())
                .ok();
            let wit_mtime = std::fs::metadata(workspace_root.join("wit/adm-plugin/world.wit"))
                .and_then(|m| m.modified())
                .ok();
            match wasm_mtime {
                Some(wm) => src_mtime.is_some_and(|sm| sm > wm) || wit_mtime.is_some_and(|wt| wt > wm),
                None => true,
            }
        };

        if needs_build {
            let status = Command::new("cargo")
                .arg("build")
                .arg("--manifest-path")
                .arg(&manifest_path)
                .arg("--target")
                .arg("wasm32-wasip2")
                .arg("--release")
                .status()
                .expect("failed to invoke cargo build for wasm-plugin-example");
            assert!(
                status.success(),
                "building examples/wasm-plugin-example for wasm32-wasip2 failed"
            );
        }

        std::fs::read(&wasm_path).unwrap_or_else(|e| {
            panic!("failed to read compiled Wasm component {}: {e}", wasm_path.display())
        })
    })
}

pub fn write_js_plugin(
    plugins_dir: &Path,
    folder: &str,
    manifest: &Value,
    js_entry: Option<(&str, &str)>,
) -> PathBuf {
    let dir = plugins_dir.join(folder);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("manifest.json"),
        serde_json::to_string_pretty(manifest).unwrap(),
    )
    .unwrap();
    if let Some((entry_name, code)) = js_entry {
        std::fs::write(dir.join(entry_name), code).unwrap();
    }
    dir
}

pub fn write_wasm_plugin(
    plugins_dir: &Path,
    folder: &str,
    manifest: &Value,
    entry_name: &str,
    wasm_bytes: &[u8],
) -> PathBuf {
    let dir = plugins_dir.join(folder);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("manifest.json"),
        serde_json::to_string_pretty(manifest).unwrap(),
    )
    .unwrap();
    std::fs::write(dir.join(entry_name), wasm_bytes).unwrap();
    dir
}

pub async fn list_plugins_ws(ws: &mut WsClient, seq: &mut u64) -> PluginsListPayload {
    *seq += 1;
    match send_req(ws, *seq, MessageBody::ListPlugins).await.body {
        MessageBody::PluginsList(payload) => payload,
        other => panic!("expected PluginsList, got {other:?}"),
    }
}

pub async fn reload_plugins_ws(ws: &mut WsClient, seq: &mut u64) -> PluginsListPayload {
    *seq += 1;
    match send_req(ws, *seq, MessageBody::ReloadPlugins).await.body {
        MessageBody::PluginsList(payload) => payload,
        other => panic!("expected PluginsList from ReloadPlugins, got {other:?}"),
    }
}

pub async fn set_plugin_enabled_ws(
    ws: &mut WsClient,
    seq: &mut u64,
    plugin_id: &str,
    enabled: bool,
) -> PluginActionResultDto {
    *seq += 1;
    match send_req(
        ws,
        *seq,
        MessageBody::SetPluginEnabled(SetPluginEnabledRequest {
            plugin_id: plugin_id.to_string(),
            enabled,
        }),
    )
    .await
    .body
    {
        MessageBody::PluginActionResult(res) => res,
        other => panic!("expected PluginActionResult, got {other:?}"),
    }
}

pub async fn approve_plugin_ws(
    ws: &mut WsClient,
    seq: &mut u64,
    plugin_id: &str,
) -> PluginActionResultDto {
    *seq += 1;
    match send_req(
        ws,
        *seq,
        MessageBody::ApprovePluginPermissions(ApprovePluginPermissionsRequest {
            plugin_id: plugin_id.to_string(),
        }),
    )
    .await
    .body
    {
        MessageBody::PluginActionResult(res) => res,
        other => panic!("expected PluginActionResult, got {other:?}"),
    }
}

pub async fn revoke_plugin_ws(
    ws: &mut WsClient,
    seq: &mut u64,
    plugin_id: &str,
) -> PluginActionResultDto {
    *seq += 1;
    match send_req(
        ws,
        *seq,
        MessageBody::RevokePluginPermissions(RevokePluginPermissionsRequest {
            plugin_id: plugin_id.to_string(),
        }),
    )
    .await
    .body
    {
        MessageBody::PluginActionResult(res) => res,
        other => panic!("expected PluginActionResult, got {other:?}"),
    }
}

pub async fn update_plugin_settings_ws(
    ws: &mut WsClient,
    seq: &mut u64,
    plugin_id: &str,
    settings: Value,
) -> PluginActionResultDto {
    *seq += 1;
    match send_req(
        ws,
        *seq,
        MessageBody::UpdatePluginSettings(UpdatePluginSettingsRequest {
            plugin_id: plugin_id.to_string(),
            settings,
        }),
    )
    .await
    .body
    {
        MessageBody::PluginActionResult(res) => res,
        other => panic!("expected PluginActionResult, got {other:?}"),
    }
}

pub async fn import_plugin_ws(
    ws: &mut WsClient,
    seq: &mut u64,
    source_path: &Path,
    overwrite: bool,
) -> PluginActionResultDto {
    *seq += 1;
    match send_req(
        ws,
        *seq,
        MessageBody::ImportPlugin(ImportPluginRequest {
            source_path: source_path.display().to_string(),
            overwrite,
        }),
    )
    .await
    .body
    {
        MessageBody::PluginActionResult(res) => res,
        other => panic!("expected PluginActionResult, got {other:?}"),
    }
}

pub async fn enrich_capture_ws(
    ws: &mut WsClient,
    seq: &mut u64,
    req: CaptureEnrichRequestDto,
) -> CaptureEnrichResponseDto {
    *seq += 1;
    match send_req(ws, *seq, MessageBody::EnrichCapture(req)).await.body {
        MessageBody::CaptureEnriched(resp) => resp,
        other => panic!("expected CaptureEnriched, got {other:?}"),
    }
}

pub async fn resolve_url_ws(
    ws: &mut WsClient,
    seq: &mut u64,
    req: PluginResolveUrlRequestDto,
) -> PluginResolveUrlResultDto {
    *seq += 1;
    match send_req(ws, *seq, MessageBody::ResolveUrlWithPlugins(req))
        .await
        .body
    {
        MessageBody::UrlResolved(resp) => resp,
        other => panic!("expected UrlResolved, got {other:?}"),
    }
}

pub async fn send_hello_ws(
    ws: &mut WsClient,
    seq: &mut u64,
) -> (Vec<SiteRule>, Vec<CaptureRuleDto>) {
    *seq += 1;
    let env = send_req(
        ws,
        *seq,
        MessageBody::Hello {
            client_version: "0.1.0-test".into(),
            browser: "chromium".into(),
            auth_token: Some(TEST_TOKEN.into()),
        },
    )
    .await;
    match env.body {
        MessageBody::Welcome {
            site_rules,
            capture_rules,
            ..
        } => (site_rules, capture_rules),
        other => panic!("expected Welcome, got {other:?}"),
    }
}

pub async fn next_config_updated_ws(
    ws: &mut WsClient,
    max_wait: Duration,
) -> (Vec<SiteRule>, Vec<CaptureRuleDto>) {
    timeout(max_wait, async {
        while let Some(Ok(Message::Text(txt))) = ws.next().await {
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            if let MessageBody::ConfigUpdated {
                site_rules,
                capture_rules,
                ..
            } = env.body
            {
                return (site_rules, capture_rules);
            }
        }
        panic!("WS closed before receiving ConfigUpdated");
    })
    .await
    .expect("timed out waiting for ConfigUpdated")
}

pub fn find_plugin<'a>(plugins: &'a [PluginSummaryDto], id: &str) -> &'a PluginSummaryDto {
    plugins
        .iter()
        .find(|p| p.id == id)
        .unwrap_or_else(|| panic!("plugin '{id}' not found in {plugins:?}"))
}

pub async fn wait_for_file_non_empty(path: &Path, max_wait: Duration) -> String {
    timeout(max_wait, async {
        loop {
            if let Ok(content) = std::fs::read_to_string(path) {
                if !content.is_empty() {
                    return content;
                }
            }
            sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out waiting for file {}", path.display()))
}

pub async fn wait_for_plugin_diagnostic(
    ws: &mut WsClient,
    seq: &mut u64,
    plugin_id: &str,
    needle: &str,
    max_wait: Duration,
) -> String {
    timeout(max_wait, async {
        loop {
            let list = list_plugins_ws(ws, seq).await;
            if let Some(p) = list.plugins.iter().find(|p| p.id == plugin_id) {
                if let Some(diag) = &p.last_diagnostic {
                    if diag.to_ascii_lowercase().contains(&needle.to_ascii_lowercase()) {
                        return diag.clone();
                    }
                }
            }
            sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .unwrap_or_else(|_| {
        panic!("timed out waiting for plugin '{plugin_id}' diagnostic containing '{needle}'")
    })
}
