use adm_daemon::{
    connect_or_launch_local_ipc, run_local_ipc_server, run_ws_server, DownloadManager,
};
use adm_ipc::{
    load_or_create_token, read_frame_async, write_frame_async, Envelope, MessageBody,
    RemuxBackendPreference, TaskCompletionAction, DEFAULT_WS_PORT,
};
use adm_platform::{daemon_lock_path, default_download_dir, exe_name, SingleInstanceLock};
use adm_store::TaskStore;
use clap::{Parser, Subcommand, ValueEnum};
use std::collections::HashMap;
use std::path::PathBuf;
use tracing::{error, info};

#[derive(Parser)]
#[command(
    name = "adm-daemon",
    about = "ADM - High-Performance Download Manager Daemon & Thin IPC CLI"
)]
struct Cli {
    /// Override ADM data directory (enables Portable Mode for DB, settings, token, locks, socket, and locales).
    #[arg(long, global = true)]
    data_dir: Option<PathBuf>,
    #[command(subcommand)]
    command: Commands,
}

#[derive(Clone, Copy, ValueEnum)]
enum BackendArg {
    Auto,
    Native,
    Ffmpeg,
}

impl From<BackendArg> for RemuxBackendPreference {
    fn from(value: BackendArg) -> Self {
        match value {
            BackendArg::Auto => RemuxBackendPreference::Auto,
            BackendArg::Native => RemuxBackendPreference::Native,
            BackendArg::Ffmpeg => RemuxBackendPreference::Ffmpeg,
        }
    }
}

#[derive(Subcommand)]
enum QueueCommands {
    /// List all configured download queues and their running status.
    List,
    /// Start a queue by queue ID or queue name.
    Start { queue: String },
    /// Stop a queue by queue ID or queue name.
    Stop { queue: String },
}

#[derive(Subcommand)]
enum Commands {
    /// Run single-instance background daemon serving WebSocket (127.0.0.1) + cross-platform Local Socket.
    Serve {
        #[arg(long, default_value_t = DEFAULT_WS_PORT)]
        port: u16,
        #[arg(long)]
        download_dir: Option<PathBuf>,
    },
    /// Submit a file download to the running `adm-daemon` (auto-launching it if needed).
    Download {
        url: String,
        #[arg(short, long)]
        filename: Option<String>,
        #[arg(short = 'c', long, default_value_t = 8)]
        connections: usize,
        #[arg(long)]
        limit_kbps: Option<u64>,
        #[arg(long)]
        dir: Option<PathBuf>,
        #[arg(long)]
        queue: Option<String>,
        #[arg(long)]
        queued_only: bool,
        #[arg(long = "header")]
        headers: Vec<String>,
        #[arg(long)]
        exit_on_complete: bool,
        #[arg(long)]
        detach: bool,
    },
    /// Submit an HLS (.m3u8) or DASH (.mpd) download to `adm-daemon` (auto-launching it if needed).
    Media {
        manifest_url: String,
        #[arg(short, long)]
        filename: Option<String>,
        #[arg(long, value_enum, default_value_t = BackendArg::Auto)]
        backend: BackendArg,
        #[arg(long)]
        dir: Option<PathBuf>,
        #[arg(long)]
        queue: Option<String>,
        #[arg(long)]
        queued_only: bool,
        #[arg(long = "header")]
        headers: Vec<String>,
        #[arg(long)]
        exit_on_complete: bool,
        #[arg(long)]
        detach: bool,
    },
    /// Inspect or control Download Queues (`list`, `start <queue>`, `stop <queue>`).
    Queue {
        #[command(subcommand)]
        action: QueueCommands,
    },
    /// Query current Download Tasks from `adm-daemon` over local IPC.
    List,
    /// Install browser Native Messaging host manifest (Chrome, Edge, Brave, Opera, Firefox, or all).
    InstallNativeHost {
        #[arg(long, default_value = "all")]
        browser: String,
        #[arg(long)]
        extension_id: Option<String>,
        #[arg(long)]
        host_binary: Option<PathBuf>,
        #[arg(long)]
        manifest_out: Option<PathBuf>,
    },
    /// Uninstall browser Native Messaging host manifest (Chrome, Edge, Brave, Opera, Firefox, or all).
    UninstallNativeHost {
        #[arg(long, default_value = "all")]
        browser: String,
    },
    /// Enable or disable OS login autostart for `adm-daemon`.
    Autostart {
        #[arg(long, conflicts_with = "disable", required_unless_present = "disable")]
        enable: bool,
        #[arg(long, conflicts_with = "enable", required_unless_present = "enable")]
        disable: bool,
    },
    /// Print daemon, WebSocket, Native Messaging Host, and FFmpeg health diagnostics.
    Diagnose,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .log_internal_errors(false)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info".into()),
        )
        .init();

    let cli = Cli::parse();
    if let Some(data_dir) = cli.data_dir {
        adm_platform::init_data_dir_override(Some(data_dir));
    }
    match cli.command {
        Commands::Serve { port, download_dir } => {
            let lock_path = daemon_lock_path();
            let _instance_lock = match SingleInstanceLock::try_acquire(&lock_path) {
                Ok(Some(lock)) => lock,
                Ok(None) => {
                    info!(lock = %lock_path.display(), "another adm-daemon instance is already running; exiting");
                    return;
                }
                Err(e) => {
                    error!(error = %e, "failed to acquire adm-daemon single-instance lock");
                    std::process::exit(1);
                }
            };

            let dir = download_dir.unwrap_or_else(default_download_dir);
            let token = load_or_create_token().expect("failed to initialize IPC token");
            let db_path = TaskStore::default_db_path();
            let store = TaskStore::open(&db_path).expect("failed to open SQLite task store");
            let mgr = DownloadManager::new(dir.clone(), token.clone(), port, store)
                .expect("failed to initialize download manager");

            info!(download_dir = %dir.display(), db = %db_path.display(), port, "starting ADM daemon");
            mgr.run_startup_queues().await;
            let ws_mgr = mgr.clone();
            let local_mgr = mgr.clone();
            let sched_mgr = mgr.clone();
            tokio::spawn(async move {
                let mut ticker = tokio::time::interval(std::time::Duration::from_secs(1));
                loop {
                    ticker.tick().await;
                    sched_mgr.tick_queue_schedules().await;
                }
            });
            let shutdown_notify = mgr.shutdown_notified();
            tokio::select! {
                res = run_ws_server(port, ws_mgr) => {
                    if let Err(e) = res { error!(error = %e, "WS server exited"); }
                }
                res = run_local_ipc_server(local_mgr) => {
                    if let Err(e) = res { error!(error = %e, "local IPC server exited"); }
                }
                _ = shutdown_notify.notified() => {
                    info!("post-completion ExitApp triggered; flushing IPC broadcasts and exiting adm-daemon");
                    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                }
            }
        }
        Commands::Download {
            url,
            filename,
            connections,
            limit_kbps,
            dir,
            queue,
            queued_only,
            headers,
            exit_on_complete,
            detach,
        } => {
            let parsed_headers =
                parse_cli_headers(&headers).unwrap_or_else(|e| exit_err("invalid --header", e));
            submit_and_optionally_wait(
                MessageBody::DownloadFile {
                    url,
                    filename,
                    headers: parsed_headers,
                    max_connections: Some(connections),
                    speed_limit_bps: limit_kbps.map(|k| k * 1024),
                    conflict_policy: None,
                    method: None,
                    post_body_b64: None,
                    expected_checksum: None,
                    proxy_override: None,
                    save_dir: dir.map(|p| p.display().to_string()),
                    queue_id: queue,
                    start_now: queued_only.then_some(false),
                    completion_action: exit_on_complete.then_some(TaskCompletionAction::ExitApp),
                },
                detach,
                queued_only,
            )
            .await;
        }
        Commands::Media {
            manifest_url,
            filename,
            backend,
            dir,
            queue,
            queued_only,
            headers,
            exit_on_complete,
            detach,
        } => {
            let parsed_headers =
                parse_cli_headers(&headers).unwrap_or_else(|e| exit_err("invalid --header", e));
            submit_and_optionally_wait(
                MessageBody::DownloadMedia {
                    manifest_url,
                    filename,
                    headers: parsed_headers,
                    remux_backend: backend.into(),
                    selection: None,
                    proxy_override: None,
                    save_dir: dir.map(|p| p.display().to_string()),
                    queue_id: queue,
                    start_now: queued_only.then_some(false),
                    completion_action: exit_on_complete.then_some(TaskCompletionAction::ExitApp),
                },
                detach,
                queued_only,
            )
            .await;
        }
        Commands::Queue { action } => {
            let msg = match action {
                QueueCommands::List => MessageBody::ListQueues,
                QueueCommands::Start { queue } => MessageBody::StartQueue { queue_id: queue },
                QueueCommands::Stop { queue } => MessageBody::StopQueue { queue_id: queue },
            };
            send_single_local_ipc(msg).await;
        }
        Commands::List => {
            let mut stream = connect_or_launch_local_ipc()
                .await
                .unwrap_or_else(|e| exit_err("local IPC connect failed", e));
            let env = Envelope::request(1, MessageBody::ListTasks);
            write_frame_async(&mut stream, &env)
                .await
                .unwrap_or_else(|e| exit_err("IPC send failed", e));
            let reply: Envelope = read_frame_async(&mut stream)
                .await
                .unwrap_or_else(|e| exit_err("IPC read failed", e));
            println!("{}", serde_json::to_string_pretty(&reply.body).unwrap());
        }
        Commands::InstallNativeHost {
            browser,
            extension_id,
            host_binary,
            manifest_out,
        } => {
            if let Some(out_path) = manifest_out {
                let native_bin = exe_name("adm-native-host");
                let host_path = host_binary.unwrap_or_else(|| {
                    std::env::current_exe()
                        .ok()
                        .and_then(|p| p.parent().map(|d| d.join(&native_bin)))
                        .unwrap_or_else(|| PathBuf::from(&native_bin))
                });
                let kind = adm_platform::parse_browser_kind(&browser)
                    .unwrap_or(adm_platform::BrowserKind::Chrome);
                let json = adm_platform::build_native_host_manifest_json(
                    kind,
                    &host_path,
                    extension_id.as_deref(),
                );
                if let Some(parent) = out_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                std::fs::write(&out_path, json).expect("failed to write manifest");
                println!("Manifest written to: {}", out_path.display());
            } else {
                send_single_local_ipc(MessageBody::InstallNativeHost {
                    browser,
                    extension_id,
                })
                .await;
            }
        }
        Commands::UninstallNativeHost { browser } => {
            send_single_local_ipc(MessageBody::UninstallNativeHost { browser }).await;
        }
        Commands::Autostart { enable, disable } => {
            let enabled = enable && !disable;
            send_single_local_ipc(MessageBody::SetAutostart { enabled }).await;
        }
        Commands::Diagnose => {
            send_single_local_ipc(MessageBody::GetDiagnostics).await;
        }
    }
}

async fn send_single_local_ipc(body: MessageBody) {
    let mut stream = connect_or_launch_local_ipc()
        .await
        .unwrap_or_else(|e| exit_err("local IPC connect failed", e));
    write_frame_async(&mut stream, &Envelope::request(1, body))
        .await
        .unwrap_or_else(|e| exit_err("IPC send failed", e));
    loop {
        let reply: Envelope = read_frame_async(&mut stream)
            .await
            .unwrap_or_else(|e| exit_err("IPC read failed", e));
        if reply.reply_to == Some(1) {
            println!("{}", serde_json::to_string_pretty(&reply.body).unwrap());
            return;
        }
    }
}

fn parse_cli_headers(raw_headers: &[String]) -> Result<HashMap<String, String>, String> {
    let mut map = HashMap::new();
    for raw in raw_headers {
        let Some((k, v)) = raw.split_once(':') else {
            return Err(format!("expected \"Key: Value\" format, got '{raw}'"));
        };
        let key = k.trim();
        let val = v.trim();
        if key.is_empty() {
            return Err(format!("header name cannot be empty in '{raw}'"));
        }
        map.insert(key.to_string(), val.to_string());
    }
    Ok(map)
}

async fn submit_and_optionally_wait(body: MessageBody, detach: bool, queued_only: bool) {
    let mut stream = connect_or_launch_local_ipc()
        .await
        .unwrap_or_else(|e| exit_err("local IPC connect failed", e));
    write_frame_async(&mut stream, &Envelope::request(1, body))
        .await
        .unwrap_or_else(|e| exit_err("IPC send failed", e));

    let task_id = loop {
        let env: Envelope = read_frame_async(&mut stream)
            .await
            .unwrap_or_else(|e| exit_err("IPC read failed", e));
        if env.reply_to == Some(1) {
            match env.body {
                MessageBody::DownloadDecision {
                    accepted: true,
                    task_id: Some(id),
                    ..
                } => break id,
                other => exit_err("download rejected", format!("{other:?}")),
            }
        }
    };

    if detach || queued_only {
        let status = if queued_only { "queued" } else { "submitted" };
        println!("{{\"task_id\":\"{task_id}\",\"status\":\"{status}\"}}");
        return;
    }

    loop {
        let env: Envelope = read_frame_async(&mut stream)
            .await
            .unwrap_or_else(|e| exit_err("IPC stream closed", e));
        if let MessageBody::TaskProgress {
            task_id: ref tid,
            downloaded_bytes,
            total_bytes,
            speed_bps,
            ref status,
            ..
        } = env.body
        {
            if tid != &task_id {
                continue;
            }
            info!(
                task_id = %tid,
                downloaded_bytes,
                total_bytes = ?total_bytes,
                speed_kbps = speed_bps / 1024,
                status = %status,
                "progress"
            );
            if status.starts_with("completed") || status == "skipped" {
                println!("{}", serde_json::to_string_pretty(&env.body).unwrap());
                return;
            }
            if status.starts_with("failed") || status == "paused" || status == "conflict" {
                exit_err("download did not complete", status);
            }
        }
    }
}

fn exit_err<E: std::fmt::Display>(ctx: &str, err: E) -> ! {
    error!("{ctx}: {err}");
    std::process::exit(1);
}

#[cfg(test)]
#[path = "main_tests.rs"]
mod tests;
