//! In-process `DownloadManager` bridge for mobile (iOS / Android) and HarmonyOS NEXT shells.
//!
//! Mobile operating systems disallow persistent multi-process background daemons; this module
//! embeds the full `DownloadManager` directly inside the app process while preserving the exact
//! `adm-ipc` `Envelope` / `MessageBody` contract used over desktop WebSocket IPC.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use adm_ipc::{Envelope, MessageBody};
use adm_platform::OsPlatform;
use adm_store::TaskStore;
use tokio::sync::broadcast;

use crate::DownloadManager;

/// Configuration for booting an embedded single-process ADM engine on mobile or HarmonyOS NEXT.
#[derive(Debug, Clone)]
pub struct InProcessConfig {
    pub data_dir: PathBuf,
    pub download_dir: PathBuf,
    pub client_label: String,
}

/// Embedded single-process runtime wrapping `DownloadManager` with zero TCP socket overhead.
#[derive(Clone)]
pub struct InProcessRuntime {
    manager: DownloadManager,
    client_label: String,
    seq: Arc<AtomicU64>,
}

impl InProcessRuntime {
    /// Initialize SQLite WAL store, plugin registry, and `DownloadManager` inside `config.data_dir`.
    pub fn start(
        config: InProcessConfig,
        platform: Arc<dyn OsPlatform>,
    ) -> adm_core::Result<Self> {
        std::fs::create_dir_all(&config.data_dir)?;
        std::fs::create_dir_all(&config.download_dir)?;
        adm_platform::init_data_dir_override(Some(config.data_dir.clone()));

        let db_path = config.data_dir.join("adm.db");
        let store = TaskStore::open(&db_path).map_err(|e| {
            adm_core::AdmError::Io(std::io::Error::other(format!("store open failed: {e}")))
        })?;
        let manager = DownloadManager::with_platform(
            config.download_dir,
            "in-process".to_string(),
            0,
            store,
            platform,
        )?;
        manager.set_data_dir(config.data_dir);

        Ok(Self {
            manager,
            client_label: config.client_label,
            seq: Arc::new(AtomicU64::new(1)),
        })
    }

    pub fn manager(&self) -> &DownloadManager {
        &self.manager
    }

    pub fn subscribe_events(&self) -> broadcast::Receiver<Envelope> {
        self.manager.subscribe_events()
    }

    pub fn next_seq(&self) -> u64 {
        self.seq.fetch_add(1, Ordering::Relaxed)
    }

    /// Dispatch a typed `MessageBody` directly into `DownloadManager` and return its reply body.
    pub async fn dispatch_message(&self, body: MessageBody) -> MessageBody {
        let env = Envelope::request(self.next_seq(), body);
        self.manager.handle_envelope(env).await.body
    }

    /// Dispatch a full `Envelope` (preserving `seq` / `reply_to` correlation for JSON bridges).
    pub async fn dispatch_envelope(&self, env: Envelope) -> Envelope {
        self.manager.handle_envelope(env).await
    }

    /// Run initial UI hydration queries matching the desktop WebSocket connect handshake.
    pub async fn hydrate_initial_messages(&self) -> Vec<MessageBody> {
        let requests = [
            MessageBody::Hello {
                client_version: env!("CARGO_PKG_VERSION").to_string(),
                browser: self.client_label.clone(),
                auth_token: Some("in-process".to_string()),
            },
            MessageBody::GetSettings,
            MessageBody::ListQueues,
            MessageBody::ListCategories,
            MessageBody::ListTasks,
            MessageBody::GetQuotaStatus,
            MessageBody::ListPlugins,
        ];
        let mut replies = Vec::with_capacity(requests.len());
        for body in requests {
            replies.push(self.dispatch_message(body).await);
        }
        replies
    }

    pub fn request_shutdown(&self) {
        self.manager.shutdown_notify.notify_waiters();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use adm_platform::{MobileOsKind, MobilePlatform, RecordingMobileHostBridge};

    #[tokio::test]
    async fn in_process_runtime_hydrates_tasks_queues_and_plugins() {
        let root = std::env::temp_dir().join(format!("adm-inproc-{}", uuid::Uuid::new_v4()));
        let data_dir = root.join("data");
        let download_dir = root.join("downloads");
        let bridge = Arc::new(RecordingMobileHostBridge::new());
        let platform = Arc::new(MobilePlatform::new(
            MobileOsKind::Ios,
            data_dir.clone(),
            download_dir.clone(),
            bridge,
        ));

        let rt = InProcessRuntime::start(
            InProcessConfig {
                data_dir,
                download_dir,
                client_label: "adm-mobile-ios".into(),
            },
            platform,
        )
        .unwrap();

        let replies = rt.hydrate_initial_messages().await;
        assert!(replies
            .iter()
            .any(|m| matches!(m, MessageBody::Welcome { .. })));
        assert!(replies
            .iter()
            .any(|m| matches!(m, MessageBody::TaskList { .. })));
        assert!(replies
            .iter()
            .any(|m| matches!(m, MessageBody::QueueList { .. })));
        assert!(replies
            .iter()
            .any(|m| matches!(m, MessageBody::PluginsList(_))));

        rt.request_shutdown();
        let _ = std::fs::remove_dir_all(&root);
        adm_platform::init_data_dir_override(None);
    }
}
