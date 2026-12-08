use adm_ipc::{read_frame_async, write_frame_async, Envelope, FrameError, WINDOWS_PIPE_NAME};
use tracing::{info, warn};

use crate::manager::DownloadManager;

#[cfg(windows)]
pub async fn run_pipe_server(manager: DownloadManager) -> std::io::Result<()> {
    use tokio::net::windows::named_pipe::ServerOptions;

    info!(pipe = WINDOWS_PIPE_NAME, "ADM Named Pipe IPC server listening");

    let mut server = ServerOptions::new()
        .first_pipe_instance(true)
        .create(WINDOWS_PIPE_NAME)?;

    loop {
        server.connect().await?;
        let connected = server;
        // Immediately create next listening instance so concurrent Native Hosts never block.
        server = ServerOptions::new().create(WINDOWS_PIPE_NAME)?;

        let mgr = manager.clone();
        tokio::spawn(async move {
            let (mut reader, mut writer) = tokio::io::split(connected);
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
                                warn!(error = %e, "Named Pipe read error");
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
        });
    }
}

#[cfg(not(windows))]
pub async fn run_pipe_server(_manager: DownloadManager) -> std::io::Result<()> {
    futures_util::future::pending::<()>().await;
    Ok(())
}
