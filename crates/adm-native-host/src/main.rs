//! Chrome / Edge / Firefox Native Messaging Host (`com.adm.downloader`).
//!
//! Mirrors IDM's `IDMMsgHost.exe`:
//! 1. Launched by the browser via `chrome.runtime.connectNative("com.adm.downloader")`.
//! 2. Connects to `adm-daemon` over Windows Named Pipe (`\\.\pipe\adm-ipc-v1`).
//! 3. If `adm-daemon` is not running yet, auto-spawns sibling `adm-daemon.exe serve` in background!
//! 4. Transparently proxies 4-byte LE length-prefixed JSON envelopes bidirectionally between
//!    browser `stdin/stdout` and `adm-daemon`'s Named Pipe.

use adm_ipc::{
    read_frame_async, read_frame_sync, write_frame_async, write_frame_sync, Envelope, FrameError,
    MessageBody, WINDOWS_PIPE_NAME,
};
use std::process::Command;
use tokio::sync::mpsc;
use tokio::time::{sleep, Duration};

#[cfg(windows)]
use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient};

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let pipe = match connect_or_launch_daemon().await {
        Ok(p) => p,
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

    let (mut pipe_read, mut pipe_write) = tokio::io::split(pipe);
    let (stdin_tx, mut stdin_rx) = mpsc::channel::<Envelope>(64);

    // Blocking thread for browser stdin -> async channel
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

    // Forward stdin -> daemon pipe
    let to_daemon = tokio::spawn(async move {
        while let Some(env) = stdin_rx.recv().await {
            if write_frame_async(&mut pipe_write, &env).await.is_err() {
                break;
            }
        }
    });

    // Forward daemon pipe -> browser stdout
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

#[cfg(windows)]
async fn connect_or_launch_daemon() -> Result<NamedPipeClient, String> {
    if let Ok(client) = ClientOptions::new().open(WINDOWS_PIPE_NAME) {
        return Ok(client);
    }

    // Auto-launch sibling `adm-daemon.exe serve` when browser invokes Native Messaging!
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let daemon = dir.join("adm-daemon.exe");
            if daemon.exists() {
                let _ = Command::new(daemon).arg("serve").spawn();
            }
        }
    }

    for _ in 0..25 {
        sleep(Duration::from_millis(120)).await;
        if let Ok(client) = ClientOptions::new().open(WINDOWS_PIPE_NAME) {
            return Ok(client);
        }
    }

    Err(format!(
        "could not connect to adm-daemon at {WINDOWS_PIPE_NAME}"
    ))
}

#[cfg(not(windows))]
async fn connect_or_launch_daemon() -> Result<tokio::net::TcpStream, String> {
    Err("Named pipe bridge is implemented for Windows".into())
}
