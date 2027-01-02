use adm_ipc::{settings::remember_download_dir as push_history, Envelope, MessageBody};
use adm_store::AppSettings;
use tracing::warn;

use super::DownloadManager;

pub(super) fn seed_download_history(settings: &mut AppSettings) {
    if settings.download_dir_history.is_empty() {
        let current = settings.download_dir.clone();
        push_history(&mut settings.download_dir_history, &current);
    }
}

pub(super) fn initialize_download_history(
    store: &adm_store::TaskStore,
    settings: &mut AppSettings,
) {
    if !settings.download_dir_history.is_empty() {
        return;
    }
    seed_download_history(settings);
    if let Err(error) = store.save_settings(settings) {
        warn!(%error, "failed to persist initial download directory history");
    }
}

pub(super) fn merge_download_history(prev: &AppSettings, next: &mut AppSettings) {
    let mut history = prev.download_dir_history.clone();
    if history.is_empty() {
        push_history(&mut history, &prev.download_dir);
    }
    if next.download_dir != prev.download_dir {
        push_history(&mut history, &next.download_dir);
    }
    next.download_dir_history = history;
}

impl DownloadManager {
    /// Persists a recently selected download directory and notifies connected clients.
    pub async fn remember_download_dir(&self, dir: &str) {
        let snapshot = {
            let mut settings = self.settings.write().await;
            let before = settings.download_dir_history.clone();
            push_history(&mut settings.download_dir_history, dir);
            if settings.download_dir_history == before {
                return;
            }
            let snapshot = settings.clone();
            if let Err(error) = self.store.save_settings(&snapshot) {
                warn!(%error, "failed to persist download directory history");
            }
            snapshot.redacted()
        };
        let event = MessageBody::SettingsUpdated {
            settings: snapshot,
            resolved_proxy: self.resolved_proxy_label().await,
        };
        let _ = self
            .events_tx
            .send(Envelope::request(self.next_seq(), event));
    }
}

#[cfg(test)]
#[path = "settings_history_tests.rs"]
mod tests;
