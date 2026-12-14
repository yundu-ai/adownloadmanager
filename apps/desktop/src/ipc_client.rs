use adm_ipc::{load_or_create_token, Envelope, MessageBody, DEFAULT_WS_PORT};
use adm_platform::{ipc_token_path, spawn_sibling_daemon};
use futures_util::{SinkExt, StreamExt};
use std::collections::HashMap;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};
use tokio::time::{sleep, timeout};
use tokio_tungstenite::tungstenite::Message;
use tracing::{debug, info, warn};

use crate::state::ConnectionStatus;

const INITIAL_BACKOFF_MS: u64 = 250;
const MAX_BACKOFF_MS: u64 = 5_000;
const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone)]
pub struct WsClientConfig {
    pub port: u16,
    /// Optional explicit token (used in tests); when `None`, reads `<data_dir>/ipc_token`.
    pub explicit_token: Option<String>,
    /// Auto-launch sibling `adm-daemon` when initial connection fails.
    pub auto_launch_daemon: bool,
    pub client_name: String,
    pub sync_interval: Duration,
}

impl Default for WsClientConfig {
    fn default() -> Self {
        Self {
            port: DEFAULT_WS_PORT,
            explicit_token: None,
            auto_launch_daemon: true,
            client_name: "adm-desktop".to_string(),
            sync_interval: Duration::from_secs(2),
        }
    }
}

impl WsClientConfig {
    pub fn with_token(port: u16, token: impl Into<String>) -> Self {
        Self {
            port,
            explicit_token: Some(token.into()),
            auto_launch_daemon: false,
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone)]
pub enum WsEvent {
    StatusChanged(ConnectionStatus),
    Message(MessageBody),
}

enum OutboundCommand {
    Send(MessageBody),
    Request {
        body: MessageBody,
        reply_tx: oneshot::Sender<Result<MessageBody, String>>,
    },
    Shutdown,
}

/// Pure exponential backoff curve (250ms -> 500ms -> 1s -> 2s -> 4s -> 5s cap).
pub fn reconnect_backoff_delay(attempt: u32) -> Duration {
    let shift = attempt.min(5);
    let ms = INITIAL_BACKOFF_MS.saturating_mul(1u64 << shift);
    Duration::from_millis(ms.min(MAX_BACKOFF_MS))
}

/// Resilient pure-Rust WebSocket IPC client sharing `adm-ipc` envelopes directly with `adm-daemon`.
#[derive(Clone)]
pub struct AdmWsClient {
    cmd_tx: mpsc::UnboundedSender<OutboundCommand>,
}

impl AdmWsClient {
    /// Start the background WebSocket loop on the current Tokio runtime and return
    /// `(client_handle, event_receiver)`.
    pub fn start(config: WsClientConfig) -> (Self, mpsc::UnboundedReceiver<WsEvent>) {
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let (event_tx, event_rx) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            run_ws_loop(config, cmd_rx, event_tx).await;
        });
        (Self { cmd_tx }, event_rx)
    }

    /// Fire-and-forget IPC command (buffered until connected if socket is reconnecting).
    pub fn send(&self, body: MessageBody) {
        let _ = self.cmd_tx.send(OutboundCommand::Send(body));
    }

    /// Correlated `seq`/`reply_to` request against `adm-daemon`.
    pub async fn request(&self, body: MessageBody) -> Result<MessageBody, String> {
        self.request_with_timeout(body, DEFAULT_REQUEST_TIMEOUT)
            .await
    }

    pub async fn request_with_timeout(
        &self,
        body: MessageBody,
        max_wait: Duration,
    ) -> Result<MessageBody, String> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.cmd_tx
            .send(OutboundCommand::Request { body, reply_tx })
            .map_err(|_| "IPC client loop is stopped".to_string())?;
        match timeout(max_wait, reply_rx).await {
            Ok(Ok(res)) => res,
            Ok(Err(_)) => Err("IPC request cancelled before reply".to_string()),
            Err(_) => Err("IPC request timed out".to_string()),
        }
    }

    pub fn shutdown(&self) {
        let _ = self.cmd_tx.send(OutboundCommand::Shutdown);
    }
}

/// Initial snapshot hydration sequence sent right after WebSocket authentication succeeds.
pub fn hydration_requests() -> Vec<MessageBody> {
    vec![
        MessageBody::ListTasks,
        MessageBody::ListQueues,
        MessageBody::ListCategories,
        MessageBody::GetSettings,
        MessageBody::ListSiteRules,
        MessageBody::ListPlugins,
        MessageBody::GetQuotaStatus,
        MessageBody::ListGrabberProjects,
        MessageBody::ListGrabberTemplates,
        MessageBody::ListPendingOffers,
        MessageBody::GetDiagnostics,
        MessageBody::ListExternalTools,
        MessageBody::ListPublishAccounts,
        MessageBody::ListPublishTasks,
    ]
}

/// Read existing IPC token from disk (or create if missing) for authenticating with `adm-daemon`.
fn resolve_token(config: &WsClientConfig) -> Result<String, String> {
    if let Some(ref explicit) = config.explicit_token {
        return Ok(explicit.clone());
    }
    let path = ipc_token_path();
    if let Ok(raw) = std::fs::read_to_string(&path) {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return Ok(trimmed.to_string());
        }
    }
    load_or_create_token().map_err(|e| format!("failed to load IPC token: {e}"))
}

async fn write_envelope<S>(ws_write: &mut S, seq: u64, body: MessageBody) -> Result<(), String>
where
    S: SinkExt<Message> + Unpin,
    S::Error: std::fmt::Display,
{
    let env = Envelope::request(seq, body);
    let json = serde_json::to_string(&env).map_err(|e| format!("serialize envelope failed: {e}"))?;
    ws_write
        .send(Message::Text(json.into()))
        .await
        .map_err(|e| format!("WS send failed: {e}"))
}

fn fail_all_pending(
    pending: &mut HashMap<u64, oneshot::Sender<Result<MessageBody, String>>>,
    reason: &str,
) {
    for (_, tx) in pending.drain() {
        let _ = tx.send(Err(reason.to_string()));
    }
}

async fn run_ws_loop(
    config: WsClientConfig,
    mut cmd_rx: mpsc::UnboundedReceiver<OutboundCommand>,
    event_tx: mpsc::UnboundedSender<WsEvent>,
) {
    let mut seq: u64 = 1;
    let mut attempt: u32 = 0;
    let mut ever_connected = false;
    let mut queued_sends: Vec<MessageBody> = Vec::new();
    let mut queued_requests: Vec<(MessageBody, oneshot::Sender<Result<MessageBody, String>>)> =
        Vec::new();

    loop {
        // Drain any commands accumulated while disconnected (respecting Shutdown).
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                OutboundCommand::Send(body) => queued_sends.push(body),
                OutboundCommand::Request { body, reply_tx } => {
                    queued_requests.push((body, reply_tx))
                }
                OutboundCommand::Shutdown => {
                    for (_, tx) in queued_requests.drain(..) {
                        let _ = tx.send(Err("IPC client shut down".to_string()));
                    }
                    return;
                }
            }
        }

        let status_before = if ever_connected {
            ConnectionStatus::Reconnecting
        } else {
            ConnectionStatus::Connecting
        };
        if event_tx.send(WsEvent::StatusChanged(status_before)).is_err() {
            return;
        }

        let token = match resolve_token(&config) {
            Ok(tok) => tok,
            Err(err) => {
                warn!(error = %err, "cannot resolve IPC bearer token");
                let _ = event_tx.send(WsEvent::StatusChanged(ConnectionStatus::Error(err)));
                if wait_or_shutdown(&mut cmd_rx, reconnect_backoff_delay(attempt), &mut queued_sends, &mut queued_requests).await {
                    return;
                }
                attempt = attempt.saturating_add(1);
                continue;
            }
        };

        let url = format!("ws://127.0.0.1:{}/?token={token}", config.port);
        match tokio_tungstenite::connect_async(&url).await {
            Ok((ws, _)) => {
                info!(port = config.port, "adm-desktop connected to adm-daemon WS");
                ever_connected = true;
                let mut received_valid_message = false;
                if event_tx
                    .send(WsEvent::StatusChanged(ConnectionStatus::Connected))
                    .is_err()
                {
                    return;
                }

                let (mut ws_write, mut ws_read) = ws.split();
                let mut pending: HashMap<u64, oneshot::Sender<Result<MessageBody, String>>> =
                    HashMap::new();

                let mut init_ok = write_envelope(
                    &mut ws_write,
                    next_seq(&mut seq),
                    MessageBody::Hello {
                        client_version: env!("CARGO_PKG_VERSION").to_string(),
                        browser: config.client_name.clone(),
                        auth_token: Some(token),
                    },
                )
                .await
                .is_ok();

                if init_ok {
                    for req in hydration_requests() {
                        if write_envelope(&mut ws_write, next_seq(&mut seq), req)
                            .await
                            .is_err()
                        {
                            init_ok = false;
                            break;
                        }
                    }
                }

                // Flush any commands queued while connecting
                if init_ok {
                    for body in queued_sends.drain(..) {
                        if write_envelope(&mut ws_write, next_seq(&mut seq), body)
                            .await
                            .is_err()
                        {
                            init_ok = false;
                            break;
                        }
                    }
                }
                if init_ok {
                    for (body, reply_tx) in queued_requests.drain(..) {
                        let req_seq = next_seq(&mut seq);
                        pending.insert(req_seq, reply_tx);
                        if write_envelope(&mut ws_write, req_seq, body).await.is_err() {
                            init_ok = false;
                            break;
                        }
                    }
                }

                if init_ok {
                    let mut sync_tick = tokio::time::interval(config.sync_interval);
                    sync_tick.tick().await; // consume immediate first tick

                    loop {
                        tokio::select! {
                            maybe_cmd = cmd_rx.recv() => {
                                match maybe_cmd {
                                    Some(OutboundCommand::Send(body)) => {
                                        if write_envelope(&mut ws_write, next_seq(&mut seq), body).await.is_err() {
                                            break;
                                        }
                                    }
                                    Some(OutboundCommand::Request { body, reply_tx }) => {
                                        let req_seq = next_seq(&mut seq);
                                        pending.insert(req_seq, reply_tx);
                                        if write_envelope(&mut ws_write, req_seq, body).await.is_err() {
                                            break;
                                        }
                                    }
                                    Some(OutboundCommand::Shutdown) | None => {
                                        let _ = ws_write.close().await;
                                        fail_all_pending(&mut pending, "IPC client shut down");
                                        return;
                                    }
                                }
                            }
                            _ = sync_tick.tick() => {
                                if write_envelope(&mut ws_write, next_seq(&mut seq), MessageBody::GetQuotaStatus).await.is_err()
                                    || write_envelope(&mut ws_write, next_seq(&mut seq), MessageBody::ListQueues).await.is_err()
                                {
                                    break;
                                }
                            }
                            incoming = ws_read.next() => {
                                match incoming {
                                    Some(Ok(Message::Text(txt))) => {
                                        match serde_json::from_str::<Envelope>(&txt) {
                                            Ok(env) => {
                                                if !received_valid_message {
                                                    received_valid_message = true;
                                                    attempt = 0;
                                                }
                                                if let Some(reply_to) = env.reply_to {
                                                    if let Some(tx) = pending.remove(&reply_to) {
                                                        let _ = tx.send(Ok(env.body.clone()));
                                                    }
                                                }
                                                if event_tx.send(WsEvent::Message(env.body)).is_err() {
                                                    fail_all_pending(&mut pending, "event receiver dropped");
                                                    return;
                                                }
                                            }
                                            Err(e) => {
                                                debug!(error = %e, "ignored unrecognized WS envelope");
                                            }
                                        }
                                    }
                                    Some(Ok(Message::Ping(payload))) => {
                                        let _ = ws_write.send(Message::Pong(payload)).await;
                                    }
                                    Some(Ok(Message::Close(_))) | None => break,
                                    Some(Err(e)) => {
                                        warn!(error = %e, "WS read error in adm-desktop");
                                        break;
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                }

                fail_all_pending(&mut pending, "WebSocket disconnected");
                let _ = event_tx.send(WsEvent::StatusChanged(ConnectionStatus::Reconnecting));
            }
            Err(err) => {
                if config.auto_launch_daemon && (attempt == 0 || attempt % 6 == 0) {
                    let spawned = spawn_sibling_daemon(Some(config.port));
                    debug!(port = config.port, spawned, "attempted auto-launch of sibling adm-daemon");
                }
                let next_status = if ever_connected {
                    ConnectionStatus::Reconnecting
                } else {
                    ConnectionStatus::Error(err.to_string())
                };
                if event_tx.send(WsEvent::StatusChanged(next_status)).is_err() {
                    return;
                }
            }
        }

        let delay = reconnect_backoff_delay(attempt);
        attempt = attempt.saturating_add(1);
        if wait_or_shutdown(&mut cmd_rx, delay, &mut queued_sends, &mut queued_requests).await {
            return;
        }
    }
}

async fn wait_or_shutdown(
    cmd_rx: &mut mpsc::UnboundedReceiver<OutboundCommand>,
    delay: Duration,
    queued_sends: &mut Vec<MessageBody>,
    queued_requests: &mut Vec<(MessageBody, oneshot::Sender<Result<MessageBody, String>>)>,
) -> bool {
    let sleeper = sleep(delay);
    tokio::pin!(sleeper);
    loop {
        tokio::select! {
            _ = &mut sleeper => return false,
            maybe_cmd = cmd_rx.recv() => {
                match maybe_cmd {
                    Some(OutboundCommand::Send(body)) => queued_sends.push(body),
                    Some(OutboundCommand::Request { body, reply_tx }) => queued_requests.push((body, reply_tx)),
                    Some(OutboundCommand::Shutdown) | None => {
                        for (_, tx) in queued_requests.drain(..) {
                            let _ = tx.send(Err("IPC client shut down".to_string()));
                        }
                        return true;
                    }
                }
            }
        }
    }
}

fn next_seq(seq: &mut u64) -> u64 {
    let cur = *seq;
    *seq = seq.saturating_add(1);
    cur
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exponential_backoff_grows_and_caps_at_five_seconds() {
        assert_eq!(reconnect_backoff_delay(0), Duration::from_millis(250));
        assert_eq!(reconnect_backoff_delay(1), Duration::from_millis(500));
        assert_eq!(reconnect_backoff_delay(2), Duration::from_millis(1000));
        assert_eq!(reconnect_backoff_delay(3), Duration::from_millis(2000));
        assert_eq!(reconnect_backoff_delay(4), Duration::from_millis(4000));
        assert_eq!(reconnect_backoff_delay(5), Duration::from_millis(5000));
        assert_eq!(reconnect_backoff_delay(20), Duration::from_millis(5000));
    }

    #[test]
    fn hydration_plan_includes_all_required_snapshots() {
        let reqs = hydration_requests();
        assert!(reqs.iter().any(|m| matches!(m, MessageBody::ListTasks)));
        assert!(reqs.iter().any(|m| matches!(m, MessageBody::ListQueues)));
        assert!(reqs.iter().any(|m| matches!(m, MessageBody::ListCategories)));
        assert!(reqs.iter().any(|m| matches!(m, MessageBody::GetSettings)));
        assert!(reqs.iter().any(|m| matches!(m, MessageBody::ListSiteRules)));
        assert!(reqs.iter().any(|m| matches!(m, MessageBody::ListPlugins)));
        assert!(reqs.iter().any(|m| matches!(m, MessageBody::GetQuotaStatus)));
        assert!(reqs.iter().any(|m| matches!(m, MessageBody::ListGrabberProjects)));
        assert!(reqs.iter().any(|m| matches!(m, MessageBody::ListGrabberTemplates)));
        assert!(reqs.iter().any(|m| matches!(m, MessageBody::ListPendingOffers)));
        assert!(reqs.iter().any(|m| matches!(m, MessageBody::GetDiagnostics)));
    }

    #[tokio::test]
    async fn immediate_drop_without_server_message_backs_off_instead_of_looping_at_250ms() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let accepts = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let accepts_srv = accepts.clone();
        let srv = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                accepts_srv.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let _ = tokio_tungstenite::accept_async(stream).await;
                // Immediately drop ws_stream without sending any envelope.
            }
        });

        let (client, _rx) = AdmWsClient::start(WsClientConfig::with_token(port, "test-tok"));
        // Over ~950ms: attempt 0 (0ms) -> 250ms (attempt 1) -> +500ms = 750ms (attempt 2) -> +1000ms (>950ms).
        // With the old bug (attempt reset on handshake), 950ms would see 4-5 connections; with backoff, at most 3.
        tokio::time::sleep(Duration::from_millis(950)).await;
        client.shutdown();
        srv.abort();
        let count = accepts.load(std::sync::atomic::Ordering::SeqCst);
        assert!(
            (2..=3).contains(&count),
            "expected exponential backoff (2-3 attempts in 950ms), got {count}"
        );
    }
}
