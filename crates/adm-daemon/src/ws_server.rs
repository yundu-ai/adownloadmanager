use adm_ipc::{is_trusted_extension_origin, Envelope};
use futures_util::{SinkExt, StreamExt};
use std::net::SocketAddr;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::http::StatusCode;
use tokio_tungstenite::tungstenite::Message;
use tracing::{info, warn};

use crate::manager::DownloadManager;

/// Primary low-latency local WebSocket server (`ws://127.0.0.1:<port>`).
/// Validates Origin header to block drive-by web page CSRF attempts.
pub async fn run_ws_server(port: u16, manager: DownloadManager) -> std::io::Result<()> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = TcpListener::bind(addr).await?;
    info!(%addr, "ADM WebSocket IPC server listening");

    loop {
        let (stream, peer) = listener.accept().await?;
        let mgr = manager.clone();
        tokio::spawn(async move {
            if let Err(e) = handle_ws_connection(stream, peer, mgr).await {
                warn!(%peer, error = %e, "WebSocket session ended");
            }
        });
    }
}

async fn handle_ws_connection(
    stream: TcpStream,
    peer: SocketAddr,
    manager: DownloadManager,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let expected_token = manager.auth_token().to_string();

    let ws_stream = tokio_tungstenite::accept_hdr_async(
        stream,
        move |req: &Request, mut resp: Response| -> Result<Response, ErrorResponse> {
            let origin = req.headers().get("origin").and_then(|v| v.to_str().ok());
            let query_token = req
                .uri()
                .query()
                .and_then(|q| {
                    q.split('&')
                        .find_map(|kv| kv.strip_prefix("token="))
                });

            let trusted_origin = is_trusted_extension_origin(origin);
            let valid_token = query_token == Some(expected_token.as_str());

            if !trusted_origin && !valid_token {
                let err = ErrorResponse::new(Some("untrusted origin".into()));
                return Err(err);
            }

            if let Some(proto) = req.headers().get("sec-websocket-protocol") {
                if let Ok(p) = proto.to_str() {
                    if p.split(',').any(|s| s.trim() == "adm.v1") {
                        resp.headers_mut().insert(
                            "Sec-WebSocket-Protocol",
                            "adm.v1".parse().unwrap(),
                        );
                    }
                }
            }
            let _ = StatusCode::SWITCHING_PROTOCOLS;
            Ok(resp)
        },
    )
    .await?;

    info!(%peer, "WebSocket client connected");
    let (mut ws_write, mut ws_read) = ws_stream.split();
    let mut events_rx = manager.subscribe_events();

    loop {
        tokio::select! {
            incoming = ws_read.next() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        match serde_json::from_str::<Envelope>(&text) {
                            Ok(env) => {
                                let reply = manager.handle_envelope(env).await;
                                let json = serde_json::to_string(&reply)?;
                                ws_write.send(Message::Text(json.into())).await?;
                            }
                            Err(e) => {
                                warn!(error = %e, "invalid JSON envelope over WebSocket");
                            }
                        }
                    }
                    Some(Ok(Message::Ping(payload))) => {
                        ws_write.send(Message::Pong(payload)).await?;
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Err(e)) => return Err(e.into()),
                    _ => {}
                }
            }
            event = events_rx.recv() => {
                if let Ok(env) = event {
                    let json = serde_json::to_string(&env)?;
                    ws_write.send(Message::Text(json.into())).await?;
                }
            }
        }
    }
    Ok(())
}
