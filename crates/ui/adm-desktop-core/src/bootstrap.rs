use adm_ipc::{
    DEFAULT_WS_PORT, Envelope, MessageBody, load_or_create_token, read_frame_async,
    write_frame_async,
};
use adm_platform::{
    LockError, SingleInstanceLock, data_dir, gui_lock_path, init_data_dir_override, ipc_token_path,
    is_portable_mode, local_socket_endpoint, spawn_sibling_daemon,
};
use clap::Parser;
use futures_util::{SinkExt, StreamExt};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message;
use tracing::{debug, info};

use crate::prefs::{DesktopUiPrefs, load_prefs};

#[derive(Debug, Clone, Parser)]
#[command(
    name = "adm-desktop",
    about = "ADM - Modern Cross-Platform Download Manager"
)]
pub struct DesktopCli {
    /// Override ADM data directory (enables Portable Mode identical to `adm-daemon`).
    #[arg(long)]
    pub data_dir: Option<PathBuf>,

    /// WebSocket IPC port used to reach `adm-daemon`.
    #[arg(long, default_value_t = DEFAULT_WS_PORT)]
    pub port: u16,
}

#[derive(Debug, Clone)]
pub struct DesktopLaunchContext {
    pub ws_port: u16,
    pub portable_mode: bool,
    pub data_dir: PathBuf,
    pub initial_prefs: DesktopUiPrefs,
}

impl DesktopLaunchContext {
    pub fn from_cli(cli: &DesktopCli) -> Self {
        Self {
            ws_port: cli.port,
            portable_mode: is_portable_mode(),
            data_dir: data_dir(),
            initial_prefs: load_prefs(),
        }
    }
}

/// Apply portable mode `--data-dir` override before touching locks, tokens, or preferences.
pub fn init_portable_mode(cli: &DesktopCli) {
    if let Some(ref dir) = cli.data_dir {
        init_data_dir_override(Some(dir.clone()));
    }
}

/// Acquire single-instance desktop lock. If another desktop instance already owns the lock,
/// send `MessageBody::FocusGui` over local IPC / WebSocket and return `Ok(None)`.
pub fn acquire_single_instance_or_focus(
    port: u16,
) -> Result<Option<SingleInstanceLock>, LockError> {
    let lock_path = gui_lock_path();
    match SingleInstanceLock::try_acquire(&lock_path)? {
        Some(lock) => Ok(Some(lock)),
        None => {
            info!(lock = %lock_path.display(), "another adm-desktop instance is active; requesting focus");
            if let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                rt.block_on(send_focus_gui_to_running_daemon(port));
            }
            Ok(None)
        }
    }
}

/// Send a one-shot `FocusGui` request via local IPC socket (preferred) or WebSocket fallback.
pub async fn send_focus_gui_to_running_daemon(port: u16) -> bool {
    if send_focus_via_local_ipc().await {
        return true;
    }
    send_focus_via_ws(port, None).await
}

async fn send_focus_via_local_ipc() -> bool {
    let endpoint = local_socket_endpoint();
    #[cfg(unix)]
    let stream_res = tokio::net::UnixStream::connect(&endpoint).await;
    #[cfg(windows)]
    let stream_res = tokio::net::windows::named_pipe::ClientOptions::new().open(&endpoint);

    let Ok(mut stream) = stream_res else {
        return false;
    };
    let env = Envelope::request(1, MessageBody::FocusGui);
    if write_frame_async(&mut stream, &env).await.is_err() {
        return false;
    }
    let _ = tokio::time::timeout(
        Duration::from_millis(400),
        read_frame_async::<_, Envelope>(&mut stream),
    )
    .await;
    true
}

pub async fn send_focus_via_ws(port: u16, explicit_token: Option<&str>) -> bool {
    let token = match explicit_token {
        Some(tok) => tok.to_string(),
        None => read_token_best_effort(),
    };
    if token.is_empty() {
        return false;
    }
    let url = format!("ws://127.0.0.1:{port}/?token={token}");
    let Ok((mut ws, _)) = tokio_tungstenite::connect_async(&url).await else {
        return false;
    };
    let env = Envelope::request(1, MessageBody::FocusGui);
    let sent = if let Ok(json) = serde_json::to_string(&env) {
        ws.send(Message::Text(json.into())).await.is_ok()
    } else {
        false
    };
    if sent {
        let _ = tokio::time::timeout(Duration::from_millis(400), ws.next()).await;
    }
    let _ = ws.close(None).await;
    sent
}

fn read_token_best_effort() -> String {
    let path = ipc_token_path();
    if let Ok(raw) = std::fs::read_to_string(&path) {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    load_or_create_token().unwrap_or_default()
}

/// Probe whether `adm-daemon` is reachable on local WS port (or local socket); if not,
/// spawn sibling `adm-daemon serve --port <port>` in background so startup stays snappy.
pub fn ensure_daemon_auto_launched(port: u16) -> bool {
    let addr: SocketAddr = ([127, 0, 0, 1], port).into();
    if TcpStream::connect_timeout(&addr, Duration::from_millis(120)).is_ok() {
        debug!(port, "adm-daemon WS port already reachable");
        return false;
    }
    #[cfg(unix)]
    {
        let endpoint = local_socket_endpoint();
        if std::os::unix::net::UnixStream::connect(&endpoint).is_ok() {
            debug!(%endpoint, "adm-daemon local socket already reachable");
            return false;
        }
    }
    let spawned = spawn_sibling_daemon(Some(port));
    info!(
        port,
        spawned, "adm-daemon not reachable on startup; attempted sibling auto-launch"
    );
    spawned
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_data_dir_and_port_flags() {
        let cli = DesktopCli::try_parse_from([
            "adm-desktop",
            "--data-dir",
            "/tmp/adm-portable",
            "--port",
            "18999",
        ])
        .unwrap();
        assert_eq!(cli.data_dir, Some(PathBuf::from("/tmp/adm-portable")));
        assert_eq!(cli.port, 18999);
    }

    #[test]
    fn defaults_ws_port_without_flags() {
        let cli = DesktopCli::try_parse_from(["adm-desktop"]).unwrap();
        assert_eq!(cli.data_dir, None);
        assert_eq!(cli.port, DEFAULT_WS_PORT);
    }
}
