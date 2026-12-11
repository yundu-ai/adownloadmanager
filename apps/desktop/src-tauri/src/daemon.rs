use adm_ipc::{DEFAULT_WS_PORT, load_or_create_token};
use adm_platform::{ENV_DATA_DIR, data_dir, exe_name, is_portable_mode, spawn_sibling_daemon};
use serde::Serialize;
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize)]
pub struct DaemonConnectionInfo {
    pub ws_url: String,
    pub auth_token: String,
    pub port: u16,
    pub portable_mode: bool,
    pub data_dir: String,
    pub daemon_spawned: bool,
}

fn is_port_listening(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&addr, Duration::from_millis(120)).is_ok()
}

/// Fallback used during `cargo tauri dev` when `adm-daemon` lives in the workspace `target/` dir
/// instead of alongside the `src-tauri` binary.
fn spawn_dev_workspace_daemon(port: u16) -> bool {
    let bin = exe_name("adm-daemon");
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let candidates = [
        manifest_dir.join("../../../target/debug").join(&bin),
        manifest_dir.join("../../../target/release").join(&bin),
    ];
    for candidate in candidates {
        if candidate.exists() {
            let mut cmd = Command::new(candidate);
            if is_portable_mode() {
                cmd.env(ENV_DATA_DIR, data_dir());
            }
            cmd.args(["serve", "--port", &port.to_string()]);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
            if cmd.spawn().is_ok() {
                return true;
            }
        }
    }
    false
}

fn ensure_daemon_running(port: u16) -> bool {
    if is_port_listening(port) {
        return false;
    }
    let spawned = spawn_sibling_daemon(Some(port)) || spawn_dev_workspace_daemon(port);
    if !spawned {
        return false;
    }
    // Give the freshly launched daemon a short window to bind its local WebSocket listener.
    let deadline = Instant::now() + Duration::from_millis(1800);
    while Instant::now() < deadline {
        if is_port_listening(port) {
            break;
        }
        std::thread::sleep(Duration::from_millis(60));
    }
    true
}

#[tauri::command]
pub async fn get_daemon_connection_info(port: Option<u16>) -> Result<DaemonConnectionInfo, String> {
    let target_port = port.unwrap_or(DEFAULT_WS_PORT);
    let daemon_spawned = tauri::async_runtime::spawn_blocking(move || ensure_daemon_running(target_port))
        .await
        .map_err(|e| format!("failed to probe/launch adm-daemon: {e}"))?;

    let auth_token = load_or_create_token()
        .map_err(|e| format!("failed to load local IPC token: {e}"))?;

    Ok(DaemonConnectionInfo {
        ws_url: format!("ws://127.0.0.1:{target_port}"),
        auth_token,
        port: target_port,
        portable_mode: is_portable_mode(),
        data_dir: data_dir().display().to_string(),
        daemon_spawned,
    })
}
