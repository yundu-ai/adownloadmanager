use adm_ipc::{AppSettings, Envelope, MessageBody, TaskStatusDto};
use futures_util::{SinkExt, StreamExt};
use std::process::Command;
use std::sync::{Arc, Mutex};
use tokio::runtime::Runtime;
use tokio::sync::mpsc;
use tokio::time::{sleep, Duration};
use tokio_tungstenite::tungstenite::Message;
use tracing::{info, warn};

#[derive(Debug, Clone)]
pub struct ClientSnapshot {
    pub connected: bool,
    pub tasks: Vec<TaskStatusDto>,
    pub settings: AppSettings,
    pub settings_version: u64,
    pub resolved_proxy: String,
    pub status_msg: String,
}

impl Default for ClientSnapshot {
    fn default() -> Self {
        Self {
            connected: false,
            tasks: Vec::new(),
            settings: AppSettings::default(),
            settings_version: 0,
            resolved_proxy: "connecting...".into(),
            status_msg: "Connecting to adm-daemon...".into(),
        }
    }
}

/// Thin WebSocket client connecting `adm-gui` to the single-instance `adm-daemon`.
/// Zero direct engine or SQLite coupling (mirrors the future Tauri v2 client contract).
#[derive(Clone)]
pub struct DaemonClient {
    cmd_tx: mpsc::UnboundedSender<MessageBody>,
    state: Arc<Mutex<ClientSnapshot>>,
}

impl DaemonClient {
    pub fn connect(rt: &Arc<Runtime>, port: u16, token: String) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let state = Arc::new(Mutex::new(ClientSnapshot::default()));
        let bg_state = state.clone();
        rt.spawn(async move {
            run_ws_loop(port, token, cmd_rx, bg_state).await;
        });
        Self { cmd_tx, state }
    }

    pub fn snapshot(&self) -> ClientSnapshot {
        self.state.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn send(&self, body: MessageBody) {
        let _ = self.cmd_tx.send(body);
    }
}

async fn run_ws_loop(
    port: u16,
    token: String,
    mut cmd_rx: mpsc::UnboundedReceiver<MessageBody>,
    state: Arc<Mutex<ClientSnapshot>>,
) {
    let url = format!("ws://127.0.0.1:{port}/?token={token}");
    let mut seq: u64 = 1;
    let mut launched_once = false;

    loop {
        match tokio_tungstenite::connect_async(&url).await {
            Ok((ws, _)) => {
                info!(%port, "adm-gui connected to adm-daemon over WebSocket");
                if let Ok(mut g) = state.lock() {
                    g.connected = true;
                    g.status_msg = format!("Connected: ws://127.0.0.1:{port}");
                }

                let (mut ws_write, mut ws_read) = ws.split();

                for init_msg in [
                    MessageBody::Hello {
                        client_version: env!("CARGO_PKG_VERSION").into(),
                        browser: "adm-gui".into(),
                        auth_token: Some(token.clone()),
                    },
                    MessageBody::GetSettings,
                    MessageBody::ListTasks,
                ] {
                    let env = Envelope::request(seq, init_msg);
                    seq += 1;
                    if let Ok(json) = serde_json::to_string(&env) {
                        if ws_write.send(Message::Text(json.into())).await.is_err() {
                            break;
                        }
                    }
                }

                let mut sync_tick = tokio::time::interval(Duration::from_millis(800));
                loop {
                    tokio::select! {
                        Some(cmd) = cmd_rx.recv() => {
                            let env = Envelope::request(seq, cmd);
                            seq += 1;
                            if let Ok(json) = serde_json::to_string(&env) {
                                if ws_write.send(Message::Text(json.into())).await.is_err() {
                                    break;
                                }
                            }
                        }
                        _ = sync_tick.tick() => {
                            let env = Envelope::request(seq, MessageBody::ListTasks);
                            seq += 1;
                            if let Ok(json) = serde_json::to_string(&env) {
                                if ws_write.send(Message::Text(json.into())).await.is_err() {
                                    break;
                                }
                            }
                        }
                        incoming = ws_read.next() => {
                            match incoming {
                                Some(Ok(Message::Text(txt))) => {
                                    if let Ok(env) = serde_json::from_str::<Envelope>(&txt) {
                                        let needs_refresh = apply_incoming(&state, env);
                                        if needs_refresh {
                                            let req = Envelope::request(seq, MessageBody::ListTasks);
                                            seq += 1;
                                            if let Ok(json) = serde_json::to_string(&req) {
                                                let _ = ws_write.send(Message::Text(json.into())).await;
                                            }
                                        }
                                    }
                                }
                                Some(Ok(Message::Close(_))) | None => break,
                                Some(Err(e)) => {
                                    warn!(error = %e, "WS read error in adm-gui");
                                    break;
                                }
                                _ => {}
                            }
                        }
                    }
                }

                if let Ok(mut g) = state.lock() {
                    g.connected = false;
                    g.status_msg = "Disconnected from adm-daemon, reconnecting...".into();
                }
            }
            Err(_) => {
                if !launched_once {
                    launched_once = true;
                    spawn_sibling_daemon(port);
                }
                if let Ok(mut g) = state.lock() {
                    g.connected = false;
                    g.status_msg = format!("Starting / connecting adm-daemon on :{port}...");
                }
            }
        }

        sleep(Duration::from_millis(400)).await;
    }
}

fn apply_incoming(state: &Arc<Mutex<ClientSnapshot>>, env: Envelope) -> bool {
    let Ok(mut g) = state.lock() else {
        return false;
    };
    match env.body {
        MessageBody::TaskList { tasks } => {
            g.tasks = tasks;
            false
        }
        MessageBody::SettingsSnapshot {
            settings,
            resolved_proxy,
        }
        | MessageBody::SettingsUpdated {
            settings,
            resolved_proxy,
        } => {
            g.settings = settings;
            g.settings_version += 1;
            g.resolved_proxy = resolved_proxy;
            false
        }
        MessageBody::TaskProgress {
            task_id,
            downloaded_bytes,
            total_bytes,
            speed_bps,
            active_workers,
            total_splits,
            status,
            segments,
            ..
        } => {
            if let Some(t) = g.tasks.iter_mut().find(|t| t.task_id == task_id) {
                t.downloaded_bytes = downloaded_bytes;
                t.total_bytes = total_bytes;
                t.speed_bps = speed_bps;
                t.active_workers = active_workers;
                t.total_splits = total_splits;
                t.status = status;
                t.segments = segments;
                false
            } else {
                true
            }
        }
        MessageBody::DownloadDecision { accepted: true, .. } | MessageBody::Ack { ok: true, .. } => {
            true
        }
        _ => false,
    }
}

fn spawn_sibling_daemon(port: u16) {
    let bin = if cfg!(windows) {
        "adm-daemon.exe"
    } else {
        "adm-daemon"
    };
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let daemon = dir.join(bin);
            if daemon.exists() {
                let mut cmd = Command::new(daemon);
                cmd.args(["serve", "--port", &port.to_string()]);
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    cmd.creation_flags(0x0800_0000);
                }
                let _ = cmd.spawn();
            }
        }
    }
}
