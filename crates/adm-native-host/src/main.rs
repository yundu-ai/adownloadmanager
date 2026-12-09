//! Chrome / Edge / Brave / Firefox Native Messaging Host (`com.adm.downloader`).
//!
//! Cross-platform bridge:
//! 1. Launched by the browser via `chrome.runtime.connectNative("com.adm.downloader")`.
//! 2. Connects to `adm-daemon` over Windows Named Pipe or macOS/Linux Unix Domain Socket.
//! 3. If `adm-daemon` is not running yet, auto-spawns sibling `adm-daemon serve` in background.
//! 4. Transparently proxies 4-byte LE length-prefixed JSON envelopes bidirectionally between
//!    browser `stdin/stdout` and `adm-daemon`'s local IPC channel.

use adm_ipc::{
    read_frame_async, read_frame_sync, write_frame_async, write_frame_sync, Envelope, FrameError,
    MessageBody,
};
use adm_platform::local_socket_endpoint;
use std::process::Command;
use tokio::sync::mpsc;
use tokio::time::{sleep, Duration};

#[cfg(windows)]
type LocalStream = tokio::net::windows::named_pipe::NamedPipeClient;
#[cfg(unix)]
type LocalStream = tokio::net::UnixStream;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let stream = match connect_or_launch_daemon().await {
        Ok(s) => s,
        Err(err) => {
            let mut stdout = std::io::stdout().lock();
            let _ = write_frame_sync(
                &mut stdout,
                &Envelope::reply(
                    0,
                    0,
                    MessageBody::Error {
                        code: "daemon_unavailable".into(),
                        message: err,
                    },
                ),
            );
            std::process::exit(1);
        }
    };

    let (mut pipe_read, mut pipe_write) = tokio::io::split(stream);
    let (stdin_tx, mut stdin_rx) = mpsc::channel::<Envelope>(64);

    std::thread::spawn(move || {
        let mut stdin = std::io::stdin().lock();
        loop {
            match read_frame_sync::<_, Envelope>(&mut stdin) {
                Ok(env) => {
                    if stdin_tx.blocking_send(env).is_err() {
                        break;
                    }
                }
                Err(FrameError::Eof) => break,
                Err(_) => break,
            }
        }
    });

    let to_daemon = tokio::spawn(async move {
        while let Some(env) = stdin_rx.recv().await {
            if write_frame_async(&mut pipe_write, &env).await.is_err() {
                break;
            }
        }
    });

    let from_daemon = tokio::spawn(async move {
        loop {
            match read_frame_async::<_, Envelope>(&mut pipe_read).await {
                Ok(env) => {
                    let mut stdout = std::io::stdout().lock();
                    if write_frame_sync(&mut stdout, &env).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });

    tokio::select! {
        _ = to_daemon => {}
        _ = from_daemon => {}
    }
}

async fn connect_or_launch_daemon() -> Result<LocalStream, String> {
    let endpoint = local_socket_endpoint();
    if let Ok(client) = connect_local(&endpoint).await {
        return Ok(client);
    }

    spawn_sibling_daemon();

    for _ in 0..25 {
        sleep(Duration::from_millis(120)).await;
        if let Ok(client) = connect_local(&endpoint).await {
            return Ok(client);
        }
    }

    Err(format!("could not connect to adm-daemon at {endpoint}"))
}

fn spawn_sibling_daemon() {
    let bin_name = if cfg!(windows) {
        "adm-daemon.exe"
    } else {
        "adm-daemon"
    };
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let daemon = dir.join(bin_name);
            if daemon.exists() {
                let mut cmd = Command::new(daemon);
                cmd.arg("serve");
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

#[cfg(windows)]
async fn connect_local(endpoint: &str) -> std::io::Result<LocalStream> {
    use tokio::net::windows::named_pipe::ClientOptions;
    ClientOptions::new().open(endpoint)
}

#[cfg(unix)]
async fn connect_local(endpoint: &str) -> std::io::Result<LocalStream> {
    tokio::net::UnixStream::connect(endpoint).await
}
