use adm_core::DownloadControl;
use adm_media::RemuxBackend;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use super::{is_media_manifest_url, DownloadManager};

impl DownloadManager {
    pub async fn pause_task(&self, task_id: &str) -> bool {
        let mut guard = self.tasks.write().await;
        let Some(entry) = guard.get_mut(task_id) else {
            return false;
        };
        let mut stopped = false;
        if let Some(ctrl) = entry.control.take() {
            ctrl.cancel();
            stopped = true;
        }
        if let Some(flag) = entry.media_cancel.take() {
            flag.store(true, Ordering::SeqCst);
            stopped = true;
        }
        for h in entry.abort_handles.drain(..) {
            h.abort();
            stopped = true;
        }
        if stopped
            || entry.status.status.starts_with("downloading")
            || entry.status.status == "remuxing"
            || entry.status.status == "fetching manifest"
        {
            entry.status.status = "paused".into();
            entry.status.speed_bps = 0;
            entry.status.active_workers = 0;
            let _ = self.store.update_progress(
                task_id,
                entry.status.downloaded_bytes,
                entry.status.total_bytes,
                entry.status.total_splits,
                "paused",
            );
            return true;
        }
        false
    }

    pub async fn stop_all_tasks(&self) {
        let ids: Vec<String> = self.tasks.read().await.keys().cloned().collect();
        for id in ids {
            self.pause_task(&id).await;
        }
    }

    pub async fn resume_task(&self, task_id: &str) -> bool {
        let default_policy = self.settings().await.conflict_policy;
        let mut guard = self.tasks.write().await;
        let Some(entry) = guard.get_mut(task_id) else {
            return false;
        };
        if entry.status.status == "downloading"
            || entry.status.status.starts_with("completed")
            || entry.status.status == "skipped"
        {
            return false;
        }

        if entry.status.task_kind == "media" || is_media_manifest_url(&entry.status.url) {
            let url = entry.status.url.clone();
            let output_path = PathBuf::from(&entry.status.output_path);
            let headers = entry.headers.clone();
            let cancel_flag = Arc::new(AtomicBool::new(false));
            entry.media_cancel = Some(cancel_flag.clone());
            entry.status.task_kind = "media".into();
            entry.status.status = "fetching manifest".into();
            let _ = self.store.update_progress(
                task_id,
                entry.status.downloaded_bytes,
                entry.status.total_bytes,
                0,
                "downloading",
            );
            drop(guard);
            self.launch_media_worker(
                task_id.to_string(),
                url,
                output_path,
                headers,
                RemuxBackend::Auto,
                cancel_flag,
            );
            return true;
        }

        let control = DownloadControl::new(entry.speed_limit_bps);
        entry.control = Some(control.clone());
        entry.status.status = "downloading".into();
        let url = entry.status.url.clone();
        let filename = entry.status.filename.clone();
        let output_path = PathBuf::from(&entry.status.output_path);
        let headers = entry.headers.clone();
        let max_conns = entry.max_connections;
        let speed_limit = entry.speed_limit_bps;
        let effective_policy = entry.conflict_policy.unwrap_or(default_policy);
        let _ = self.store.update_progress(
            task_id,
            entry.status.downloaded_bytes,
            entry.status.total_bytes,
            entry.status.total_splits,
            "downloading",
        );
        drop(guard);

        self.launch_file_worker(
            task_id.to_string(),
            url,
            filename,
            output_path,
            headers,
            max_conns,
            speed_limit,
            effective_policy,
            control,
        );
        true
    }

    pub async fn delete_task(&self, task_id: &str, delete_file: bool) -> bool {
        let removed = self.tasks.write().await.remove(task_id);
        let Some(entry) = removed else {
            return false;
        };
        if let Some(ctrl) = entry.control {
            ctrl.cancel();
        }
        if let Some(flag) = entry.media_cancel {
            flag.store(true, Ordering::SeqCst);
        }
        for h in entry.abort_handles {
            h.abort();
        }
        let _ = self.store.delete_task(task_id);
        let p = PathBuf::from(&entry.status.output_path);
        let _ = std::fs::remove_file(adm_core::checkpoint_path_for(&p));
        let _ = std::fs::remove_file(adm_core::part_path_for(&p));
        if delete_file {
            let _ = std::fs::remove_file(&p);
        }
        true
    }

    pub async fn delete_all_tasks(&self) {
        self.delete_all_tasks_with_files(false).await;
    }

    pub async fn delete_all_tasks_with_files(&self, delete_files: bool) {
        let ids: Vec<String> = self.tasks.read().await.keys().cloned().collect();
        for id in ids {
            self.delete_task(&id, delete_files).await;
        }
    }

    pub async fn set_global_speed_limit(&self, rate_bps: Option<u64>) {
        let controls: Vec<DownloadControl> = {
            let mut guard = self.tasks.write().await;
            let mut list = Vec::new();
            for entry in guard.values_mut() {
                entry.speed_limit_bps = rate_bps;
                if let Some(c) = &entry.control {
                    list.push(c.clone());
                }
            }
            list
        };
        for c in controls {
            c.set_speed_limit(rate_bps).await;
        }
    }
}
