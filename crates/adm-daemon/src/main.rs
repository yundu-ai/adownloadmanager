use adm_daemon::{
    connect_or_launch_local_ipc, run_local_ipc_server, run_ws_server, DownloadManager,
};
use adm_ipc::{
    load_or_create_token, read_frame_async, write_frame_async, Envelope, MessageBody,
    RemuxBackendPreference, DEFAULT_WS_PORT, NATIVE_HOST_NAME,
};
use adm_platform::{
    daemon_lock_path, data_dir, default_download_dir, exe_name, SingleInstanceLock,
};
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
        detach: bool,
    },
    /// Query current Download Tasks from `adm-daemon` over local IPC.
    List,
    /// Write browser Native Messaging host manifest (`com.adm.downloader.json`).
    InstallNativeHost {
        #[arg(long)]
        extension_id: String,
        #[arg(long)]
        host_binary: Option<PathBuf>,
        #[arg(long)]
        manifest_out: Option<PathBuf>,
    },
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info".into()),
        )
        .init();

    let cli = Cli::parse();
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
            let ws_mgr = mgr.clone();
            let local_mgr = mgr.clone();
            tokio::select! {
                res = run_ws_server(port, ws_mgr) => {
                    if let Err(e) = res { error!(error = %e, "WS server exited"); }
                }
                res = run_local_ipc_server(local_mgr) => {
                    if let Err(e) = res { error!(error = %e, "local IPC server exited"); }
                }
            }
        }
        Commands::Download {
            url,
            filename,
            connections,
            limit_kbps,
            detach,
        } => {
            submit_and_optionally_wait(
                MessageBody::DownloadFile {
                    url,
                    filename,
                    headers: HashMap::new(),
                    max_connections: Some(connections),
                    speed_limit_bps: limit_kbps.map(|k| k * 1024),
                    conflict_policy: None,
                    method: None,
                    post_body_b64: None,
                    expected_checksum: None,
                },
                detach,
            )
            .await;
        }
        Commands::Media {
            manifest_url,
            filename,
            backend,
            detach,
        } => {
            submit_and_optionally_wait(
                MessageBody::DownloadMedia {
                    manifest_url,
                    filename,
                    headers: HashMap::new(),
                    remux_backend: backend.into(),
                },
                detach,
            )
            .await;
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
            extension_id,
            host_binary,
            manifest_out,
        } => {
            let native_bin = exe_name("adm-native-host");
            let host_path = host_binary.unwrap_or_else(|| {
                std::env::current_exe()
                    .ok()
                    .and_then(|p| p.parent().map(|d| d.join(&native_bin)))
                    .unwrap_or_else(|| PathBuf::from(&native_bin))
            });
            let manifest_path = manifest_out
                .unwrap_or_else(|| data_dir().join(format!("{NATIVE_HOST_NAME}.json")));
            if let Some(parent) = manifest_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let manifest = serde_json::json!({
                "name": NATIVE_HOST_NAME,
                "description": "ADM Native Messaging Host (fallback & auto-launch bridge)",
                "path": host_path.display().to_string(),
                "type": "stdio",
                "allowed_origins": [format!("chrome-extension://{extension_id}/")]
            });
            std::fs::write(
                &manifest_path,
                serde_json::to_string_pretty(&manifest).unwrap(),
            )
            .expect("failed to write manifest");

            println!("Manifest written to: {}", manifest_path.display());
        }
    }
}

async fn submit_and_optionally_wait(body: MessageBody, detach: bool) {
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

    if detach {
        println!("{{\"task_id\":\"{task_id}\",\"status\":\"submitted\"}}");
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
