use adm_core::{DownloadControl, DownloadEngine, DownloadRequest};
use adm_daemon::{run_pipe_server, run_ws_server, DownloadManager};
use adm_ipc::{load_or_create_token, DEFAULT_WS_PORT, NATIVE_HOST_NAME};
use adm_media::{MediaDownloadOptions, MediaDownloader, RemuxBackend};
use adm_platform::{daemon_lock_path, data_dir, default_download_dir, SingleInstanceLock};
use adm_store::TaskStore;
use clap::{Parser, Subcommand, ValueEnum};
use std::path::PathBuf;
use tokio::sync::broadcast;
use tracing::{error, info};

#[derive(Parser)]
#[command(name = "adm-daemon", about = "ADM - High-Performance Download Manager Daemon & CLI")]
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

impl From<BackendArg> for RemuxBackend {
    fn from(value: BackendArg) -> Self {
        match value {
            BackendArg::Auto => RemuxBackend::Auto,
            BackendArg::Native => RemuxBackend::NativePureRust,
            BackendArg::Ffmpeg => RemuxBackend::FfmpegCopy,
        }
    }
}

#[derive(Subcommand)]
enum Commands {
    /// Run background daemon serving WebSocket (127.0.0.1) + Windows Named Pipe for Chrome MV3 extension.
    Serve {
        #[arg(long, default_value_t = DEFAULT_WS_PORT)]
        port: u16,
        #[arg(long)]
        download_dir: Option<PathBuf>,
    },
    /// Download a file directly using the Dynamic Segmentation Work-Stealing Engine.
    Download {
        url: String,
        #[arg(short, long)]
        output: PathBuf,
        #[arg(short = 'c', long, default_value_t = 8)]
        connections: usize,
        #[arg(long, default_value_t = 512)]
        min_split_kib: u64,
        #[arg(long)]
        limit_kbps: Option<u64>,
    },
    /// Download and losslessly remux an HLS (.m3u8) or DASH (.mpd) media stream.
    Media {
        manifest_url: String,
        #[arg(short, long)]
        output: PathBuf,
        #[arg(short = 'c', long, default_value_t = 8)]
        concurrency: usize,
        #[arg(long, value_enum, default_value_t = BackendArg::Auto)]
        backend: BackendArg,
    },
    /// Write Chrome/Edge Native Messaging host manifest (`com.adm.downloader.json`) and print registry command.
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
            let pipe_mgr = mgr.clone();
            tokio::select! {
                res = run_ws_server(port, ws_mgr) => {
                    if let Err(e) = res { error!(error = %e, "WS server exited"); }
                }
                res = run_pipe_server(pipe_mgr) => {
                    if let Err(e) = res { error!(error = %e, "local IPC server exited"); }
                }
            }
        }
        Commands::Download {
            url,
            output,
            connections,
            min_split_kib,
            limit_kbps,
        } => {
            let engine = DownloadEngine::new().expect("failed to build HTTP client");
            let mut req = DownloadRequest::new(url, output);
            req.max_connections = connections;
            req.min_split_size = min_split_kib * 1024;
            req.speed_limit_bps = limit_kbps.map(|k| k * 1024);

            let (tx, mut rx) = broadcast::channel::<adm_core::ProgressEvent>(32);
            tokio::spawn(async move {
                while let Ok(ev) = rx.recv().await {
                    let pct = ev
                        .total_bytes
                        .map(|t| format!("{:.1}%", ev.downloaded_bytes as f64 * 100.0 / t.max(1) as f64))
                        .unwrap_or_else(|| "?".into());
                    info!(
                        downloaded = ev.downloaded_bytes,
                        total = ?ev.total_bytes,
                        pct = %pct,
                        speed_kbps = ev.speed_bps / 1024,
                        workers = ev.active_workers,
                        splits = ev.total_splits,
                        "progress"
                    );
                }
            });

            match engine
                .download(req, DownloadControl::new(limit_kbps.map(|k| k * 1024)), Some(tx))
                .await
            {
                Ok(summary) => {
                    println!("{}", serde_json::to_string_pretty(&summary).unwrap());
                }
                Err(e) => {
                    error!(error = %e, "download failed");
                    std::process::exit(1);
                }
            }
        }
        Commands::Media {
            manifest_url,
            output,
            concurrency,
            backend,
        } => {
            let engine = DownloadEngine::new().expect("failed to build HTTP client");
            let dl = MediaDownloader::new(engine.client().clone());
            let opts = MediaDownloadOptions {
                manifest_url,
                output_path: output,
                concurrency,
                remux_backend: backend.into(),
                headers: Default::default(),
                max_segment_retries: 4,
            };
            match dl.download(opts).await {
                Ok(summary) => println!("{}", serde_json::to_string_pretty(&summary).unwrap()),
                Err(e) => {
                    error!(error = %e, "media download failed");
                    std::process::exit(1);
                }
            }
        }
        Commands::InstallNativeHost {
            extension_id,
            host_binary,
            manifest_out,
        } => {
            let host_path = host_binary.unwrap_or_else(|| {
                std::env::current_exe()
                    .ok()
                    .and_then(|p| p.parent().map(|d| d.join("adm-native-host.exe")))
                    .unwrap_or_else(|| PathBuf::from("adm-native-host.exe"))
            });
            let manifest_path = manifest_out.unwrap_or_else(|| {
                data_dir().join(format!("{NATIVE_HOST_NAME}.json"))
            });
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
            println!(
                "Register in Chrome (HKCU):\n  reg add \"HKCU\\Software\\Google\\Chrome\\NativeMessagingHosts\\{NATIVE_HOST_NAME}\" /ve /t REG_SZ /d \"{}\" /f",
                manifest_path.display()
            );
            println!(
                "Register in Edge (HKCU):\n  reg add \"HKCU\\Software\\Microsoft\\Edge\\NativeMessagingHosts\\{NATIVE_HOST_NAME}\" /ve /t REG_SZ /d \"{}\" /f",
                manifest_path.display()
            );
        }
    }
}
