use adm_ipc::{read_frame_async, write_frame_async, Envelope, FrameError};
use tokio::io::{AsyncRead, AsyncWrite};
use tracing::{info, warn};

use crate::manager::DownloadManager;

/// Run the default cross-platform local IPC server:
/// - Windows: Named Pipe (`\\.\pipe\adm-ipc-v1`)
/// - macOS / Linux: Unix Domain Socket (`adm-ipc-v1.sock`)
pub async fn run_pipe_server(manager: DownloadManager) -> std::io::Result<()> {
    let endpoint = adm_platform::local_socket_endpoint();
    run_local_ipc_server_at(&endpoint, manager).await
}

async fn serve_framed_stream<S>(stream: S, mgr: DownloadManager)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (mut reader, mut writer) = tokio::io::split(stream);
    let mut events_rx = mgr.subscribe_events();

    loop {
        tokio::select! {
            msg = read_frame_async::<_, Envelope>(&mut reader) => {
                match msg {
                    Ok(env) => {
                        let reply = mgr.handle_envelope(env).await;
                        if write_frame_async(&mut writer, &reply).await.is_err() {
                            break;
                        }
                    }
                    Err(FrameError::Eof) => break,
                    Err(e) => {
                        warn!(error = %e, "local IPC read error");
                        break;
                    }
                }
            }
            ev = events_rx.recv() => {
                if let Ok(env) = ev {
                    if write_frame_async(&mut writer, &env).await.is_err() {
                        break;
                    }
                }
            }
        }
    }
}

#[cfg(windows)]
pub async fn run_local_ipc_server_at(
    endpoint: &str,
    manager: DownloadManager,
) -> std::io::Result<()> {
    use tokio::net::windows::named_pipe::ServerOptions;

    info!(endpoint, "ADM Named Pipe IPC server listening");

    let mut server = ServerOptions::new()
        .first_pipe_instance(true)
        .create(endpoint)?;

    loop {
        server.connect().await?;
        let connected = server;
        // Immediately create next listening instance so concurrent Native Hosts never block.
        server = ServerOptions::new().create(endpoint)?;

        let mgr = manager.clone();
        tokio::spawn(serve_framed_stream(connected, mgr));
    }
}

#[cfg(unix)]
pub async fn run_local_ipc_server_at(
    endpoint: &str,
    manager: DownloadManager,
) -> std::io::Result<()> {
    use std::path::Path;
    use tokio::net::UnixListener;

    let path = Path::new(endpoint);
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    if path.exists() {
        let _ = std::fs::remove_file(path);
    }

    let listener = UnixListener::bind(path)?;
    info!(endpoint, "ADM Unix Domain Socket IPC server listening");

    loop {
        let (stream, _) = listener.accept().await?;
        let mgr = manager.clone();
        tokio::spawn(serve_framed_stream(stream, mgr));
    }
}
