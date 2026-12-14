//! Pending offline mirror batch tracking and automatic post-download link finalization.

use adm_ipc::{GrabberLayoutMode, GrabberResourceDto, TaskStatusDto};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use tracing::{info, warn};
use url::Url;
use uuid::Uuid;

use super::mirror::{rewrite_css_links, rewrite_html_links};
use crate::manager::DownloadManager;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MirrorRewriteKind {
    Html,
    Css,
}

pub struct PendingMirrorBatch {
    pub batch_id: String,
    pub project_id: String,
    /// `task_id -> normalized resource URL`
    pub task_urls: HashMap<String, String>,
    /// `task_id -> Html | Css` for files requiring link rewriting
    pub html_css_tasks: HashMap<String, MirrorRewriteKind>,
    /// `normalized resource URL -> actual downloaded local path`
    pub completed_files: HashMap<String, PathBuf>,
    /// Tracked tasks that have reached a terminal state
    pub finished_task_ids: HashSet<String>,
}

pub fn classify_mirror_rewrite_kind(res: &GrabberResourceDto) -> Option<MirrorRewriteKind> {
    let lower_name = res.filename.to_ascii_lowercase();
    let mime = res.mime.as_deref().unwrap_or("").to_ascii_lowercase();
    if res.resource_kind == "page"
        || mime.contains("html")
        || mime.contains("xhtml")
        || lower_name.ends_with(".html")
        || lower_name.ends_with(".htm")
        || lower_name.ends_with(".xhtml")
    {
        Some(MirrorRewriteKind::Html)
    } else if res.resource_kind == "style" || mime.contains("css") || lower_name.ends_with(".css") {
        Some(MirrorRewriteKind::Css)
    } else {
        None
    }
}

pub fn rewrite_mirror_files_on_disk(
    targets: &[(String, MirrorRewriteKind, PathBuf)],
    downloaded_map: &HashMap<String, PathBuf>,
) -> usize {
    let mut rewritten_count = 0usize;
    for (url_str, kind, local_path) in targets {
        let Ok(page_url) = Url::parse(url_str) else {
            continue;
        };
        let Ok(raw_bytes) = std::fs::read(local_path) else {
            continue;
        };
        let text = String::from_utf8_lossy(&raw_bytes);
        let updated = match kind {
            MirrorRewriteKind::Html => {
                rewrite_html_links(&text, &page_url, local_path, downloaded_map)
            }
            MirrorRewriteKind::Css => {
                rewrite_css_links(&text, &page_url, local_path, downloaded_map)
            }
        };
        if let Err(e) = std::fs::write(local_path, updated.as_bytes()) {
            warn!(path = %local_path.display(), error = %e, "failed to write rewritten offline mirror file");
        } else {
            rewritten_count += 1;
        }
    }
    rewritten_count
}

impl DownloadManager {
    pub(super) async fn register_mirror_batch(
        &self,
        project_id: &str,
        items: Vec<(String, String, Option<MirrorRewriteKind>)>,
    ) {
        if items.is_empty() {
            return;
        }
        let batch_id = format!("mir_{}", &Uuid::new_v4().simple().to_string()[..10]);
        let mut task_urls = HashMap::with_capacity(items.len());
        let mut html_css_tasks = HashMap::new();
        for (tid, url, kind) in items {
            task_urls.insert(tid.clone(), url);
            if let Some(k) = kind {
                html_css_tasks.insert(tid, k);
            }
        }
        let mut batch = PendingMirrorBatch {
            batch_id: batch_id.clone(),
            project_id: project_id.to_string(),
            task_urls,
            html_css_tasks,
            completed_files: HashMap::new(),
            finished_task_ids: HashSet::new(),
        };

        {
            let tasks = self.tasks.read().await;
            let all_ids: Vec<String> = batch.task_urls.keys().cloned().collect();
            for tid in all_ids {
                record_task_state(&mut batch, &tid, tasks.get(&tid).map(|e| &e.status));
            }
        }

        if batch.finished_task_ids.len() >= batch.task_urls.len() {
            run_batch_rewrite(batch);
            return;
        }
        self.pending_mirrors.lock().await.insert(batch_id, batch);
    }

    /// Notify any pending offline-mirror batch that `task_id` reached a terminal state.
    pub(crate) async fn on_task_terminal_for_mirror(&self, task_id: &str) {
        let mut ready_batches = Vec::new();
        {
            let mut mirrors = self.pending_mirrors.lock().await;
            if mirrors.is_empty() || !mirrors.values().any(|b| b.task_urls.contains_key(task_id)) {
                return;
            }
            let status_snapshot = self
                .tasks
                .read()
                .await
                .get(task_id)
                .map(|e| e.status.clone());
            let mut done_keys = Vec::new();
            for (k, batch) in mirrors.iter_mut() {
                if batch.task_urls.contains_key(task_id) {
                    record_task_state(batch, task_id, status_snapshot.as_ref());
                    if batch.finished_task_ids.len() >= batch.task_urls.len() {
                        done_keys.push(k.clone());
                    }
                }
            }
            for k in done_keys {
                if let Some(b) = mirrors.remove(&k) {
                    ready_batches.push(b);
                }
            }
        }

        for batch in ready_batches {
            run_batch_rewrite(batch);
        }
    }

    /// Explicitly finalize offline link rewriting for a MirrorDirectory Grabber project.
    pub async fn finalize_grabber_mirror(&self, project_id: &str) -> Result<usize, String> {
        let mut matching_batches = Vec::new();
        {
            let mut mirrors = self.pending_mirrors.lock().await;
            let keys: Vec<String> = mirrors
                .iter()
                .filter(|(_, b)| b.project_id == project_id)
                .map(|(k, _)| k.clone())
                .collect();
            let tasks = self.tasks.read().await;
            for k in keys {
                if let Some(mut batch) = mirrors.remove(&k) {
                    let all_ids: Vec<String> = batch.task_urls.keys().cloned().collect();
                    for tid in all_ids {
                        record_task_state(&mut batch, &tid, tasks.get(&tid).map(|e| &e.status));
                    }
                    matching_batches.push(batch);
                }
            }
        }

        if !matching_batches.is_empty() {
            let mut total = 0usize;
            for batch in matching_batches {
                total += run_batch_rewrite(batch);
            }
            return Ok(total);
        }

        let (target_dir, layout, resources) = {
            let guard = self.grabber_projects.read().await;
            let entry = guard
                .get(project_id)
                .ok_or_else(|| format!("grabber project '{project_id}' not found"))?;
            (
                PathBuf::from(&entry.status.config.target_dir),
                entry.status.config.layout_mode,
                entry.status.resources.clone(),
            )
        };
        if layout != GrabberLayoutMode::MirrorDirectory {
            return Err("finalize mirror requires layout_mode == mirror_directory".into());
        }
        let mut downloaded_map = HashMap::new();
        let mut targets = Vec::new();
        for res in &resources {
            let local_path = target_dir.join(&res.relative_path);
            if local_path.exists() {
                downloaded_map.insert(res.url.clone(), local_path.clone());
                if let Some(kind) = classify_mirror_rewrite_kind(res) {
                    targets.push((res.url.clone(), kind, local_path));
                }
            }
        }
        Ok(rewrite_mirror_files_on_disk(&targets, &downloaded_map))
    }
}

fn record_task_state(
    batch: &mut PendingMirrorBatch,
    task_id: &str,
    status: Option<&TaskStatusDto>,
) {
    match status {
        Some(st) => {
            if st.status.starts_with("completed") {
                if let Some(url) = batch.task_urls.get(task_id) {
                    batch
                        .completed_files
                        .insert(url.clone(), PathBuf::from(&st.output_path));
                }
                batch.finished_task_ids.insert(task_id.to_string());
            } else if st.status == "skipped" || st.status.starts_with("failed") {
                batch.finished_task_ids.insert(task_id.to_string());
            }
        }
        None => {
            batch.finished_task_ids.insert(task_id.to_string());
        }
    }
}

fn run_batch_rewrite(batch: PendingMirrorBatch) -> usize {
    let mut targets = Vec::new();
    for (tid, kind) in &batch.html_css_tasks {
        if let Some(url) = batch.task_urls.get(tid) {
            if let Some(local_path) = batch.completed_files.get(url) {
                targets.push((url.clone(), *kind, local_path.clone()));
            }
        }
    }
    let count = rewrite_mirror_files_on_disk(&targets, &batch.completed_files);
    info!(
        project_id = %batch.project_id,
        batch_id = %batch.batch_id,
        rewritten_files = count,
        total_files = batch.completed_files.len(),
        "finalized offline mirror link rewriting"
    );
    count
}
