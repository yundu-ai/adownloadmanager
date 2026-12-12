pub mod crawler;
pub mod filters;
pub mod finalize;
pub mod mirror;
pub mod parser;
pub mod probe;
pub mod templates;

use adm_ipc::{
    Envelope, GrabberLayoutMode, GrabberProjectConfigDto, GrabberProjectStatusDto,
    GrabberResourceDto, MessageBody, MAIN_QUEUE_ID, REDACTED_SECRET,
};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tracing::warn;
use url::Url;
use uuid::Uuid;

use super::spawn::FileDownloadParams;
use super::DownloadManager;
use finalize::classify_mirror_rewrite_kind;

pub struct GrabberEntry {
    pub status: GrabberProjectStatusDto,
    pub cancel: Option<Arc<AtomicBool>>,
    pub run_id: u64,
}

fn normalize_ext_list(items: Vec<String>) -> Vec<String> {
    items
        .into_iter()
        .map(|e| e.trim().trim_start_matches('.').to_ascii_lowercase())
        .filter(|e| !e.is_empty())
        .collect()
}

fn normalize_pattern_list(items: Vec<String>) -> Vec<String> {
    items
        .into_iter()
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect()
}

impl DownloadManager {
    pub async fn list_grabber_projects(&self) -> Vec<GrabberProjectStatusDto> {
        let guard = self.grabber_projects.read().await;
        let mut list: Vec<GrabberProjectStatusDto> =
            guard.values().map(|e| e.status.redacted()).collect();
        list.sort_by(|a, b| a.config.name.cmp(&b.config.name));
        list
    }

    pub async fn save_grabber_project(
        &self,
        mut config: GrabberProjectConfigDto,
    ) -> Result<GrabberProjectStatusDto, String> {
        config.start_url = config.start_url.trim().to_string();
        let parsed_start = Url::parse(&config.start_url)
            .ok()
            .filter(|u| matches!(u.scheme(), "http" | "https"))
            .ok_or_else(|| "start_url must be a valid http(s):// URL".to_string())?;
        config.name = config.name.trim().to_string();
        if config.name.is_empty() {
            config.name = config.start_url.clone();
        }
        if config.project_id.trim().is_empty() {
            config.project_id = format!("grab_{}", &Uuid::new_v4().simple().to_string()[..10]);
        }
        config.max_depth = config.max_depth.clamp(1, 5);
        config.external_max_depth = config.external_max_depth.min(3);
        config.max_concurrency = config.max_concurrency.clamp(1, 8);
        if config.queue_id.trim().is_empty() {
            config.queue_id = MAIN_QUEUE_ID.to_string();
        }
        if config.target_dir.trim().is_empty() {
            config.target_dir = self.settings().await.download_dir;
        }
        config.include_extensions = normalize_ext_list(config.include_extensions);
        config.exclude_extensions = normalize_ext_list(config.exclude_extensions);
        config.include_mime_prefixes = config
            .include_mime_prefixes
            .into_iter()
            .map(|m| m.trim().to_ascii_lowercase())
            .filter(|m| !m.is_empty())
            .collect();
        config.include_domain_patterns = normalize_pattern_list(config.include_domain_patterns);
        config.exclude_domain_patterns = normalize_pattern_list(config.exclude_domain_patterns);
        config.include_path_patterns = normalize_pattern_list(config.include_path_patterns);
        config.exclude_path_patterns = normalize_pattern_list(config.exclude_path_patterns);
        config.filename_patterns = normalize_pattern_list(config.filename_patterns);

        let synced_host_cookie = if config
            .cookie_header
            .as_deref()
            .is_none_or(|c| c.trim().is_empty())
        {
            if let Some(host) = parsed_start.host_str().map(|h| h.to_ascii_lowercase()) {
                self.grabber_host_cookies.read().await.get(&host).cloned()
            } else {
                None
            }
        } else {
            None
        };

        let status = {
            let mut guard = self.grabber_projects.write().await;
            let existed = guard.contains_key(&config.project_id);
            let prev_cookie = guard
                .get(&config.project_id)
                .and_then(|e| e.status.config.cookie_header.clone());
            if config.cookie_header.as_deref() == Some(REDACTED_SECRET) {
                config.cookie_header = prev_cookie;
            } else if !existed
                && config
                    .cookie_header
                    .as_deref()
                    .is_none_or(|c| c.trim().is_empty())
            {
                if let Some(hc) = synced_host_cookie {
                    config.cookie_header = Some(hc);
                }
            }
            let entry = guard
                .entry(config.project_id.clone())
                .or_insert_with(|| GrabberEntry {
                    status: GrabberProjectStatusDto {
                        config: config.clone(),
                        state: "idle".into(),
                        pages_crawled: 0,
                        resources: Vec::new(),
                    },
                    cancel: None,
                    run_id: 0,
                });
            entry.status.config = config;
            entry.status.clone()
        };
        if let Err(e) = self.store.upsert_grabber_project(&status) {
            warn!(error = %e, "failed to persist grabber project");
        }
        self.refresh_wake_timers().await;
        let redacted = status.redacted();
        self.broadcast_grabber_update(&redacted);
        Ok(redacted)
    }

    pub async fn delete_grabber_project(
        &self,
        project_id: &str,
    ) -> Result<Vec<GrabberProjectStatusDto>, String> {
        let removed = self.grabber_projects.write().await.remove(project_id);
        let Some(entry) = removed else {
            return Err(format!("grabber project '{project_id}' not found"));
        };
        if let Some(flag) = entry.cancel {
            flag.store(true, Ordering::SeqCst);
        }
        let _ = self.store.delete_grabber_project(project_id);
        self.refresh_wake_timers().await;
        Ok(self.list_grabber_projects().await)
    }

    pub async fn stop_grabber_project(&self, project_id: &str) -> bool {
        let updated = {
            let mut guard = self.grabber_projects.write().await;
            let Some(entry) = guard.get_mut(project_id) else {
                return false;
            };
            if let Some(flag) = entry.cancel.take() {
                flag.store(true, Ordering::SeqCst);
            }
            if entry.status.state == "crawling" {
                entry.status.state = "stopped".into();
            }
            entry.status.clone()
        };
        let _ = self.store.upsert_grabber_project(&updated);
        self.broadcast_grabber_update(&updated.redacted());
        true
    }

    pub async fn start_grabber_project(&self, project_id: &str) -> Result<(), String> {
        let (config, cancel_flag, run_id) = {
            let mut guard = self.grabber_projects.write().await;
            let entry = guard
                .get_mut(project_id)
                .ok_or_else(|| format!("grabber project '{project_id}' not found"))?;
            if let Some(old) = entry.cancel.take() {
                old.store(true, Ordering::SeqCst);
            }
            entry.run_id = entry.run_id.wrapping_add(1);
            let run_id = entry.run_id;
            let flag = Arc::new(AtomicBool::new(false));
            entry.cancel = Some(flag.clone());
            entry.status.state = "crawling".into();
            entry.status.pages_crawled = 0;
            entry.status.resources.clear();
            let snapshot = entry.status.redacted();
            self.broadcast_grabber_update(&snapshot);
            (entry.status.config.clone(), flag, run_id)
        };

        let mgr = self.clone();
        let pid = project_id.to_string();
        tokio::spawn(async move {
            mgr.run_grabber_crawl(pid, run_id, config, cancel_flag).await;
        });
        Ok(())
    }

    pub async fn enqueue_grabber_resources(
        &self,
        project_id: &str,
        resource_urls: &[String],
        target_dir_override: Option<String>,
        layout_override: Option<GrabberLayoutMode>,
        queue_override: Option<String>,
    ) -> Result<Vec<String>, String> {
        let (config, selected): (GrabberProjectConfigDto, Vec<GrabberResourceDto>) = {
            let guard = self.grabber_projects.read().await;
            let entry = guard
                .get(project_id)
                .ok_or_else(|| format!("grabber project '{project_id}' not found"))?;
            let wanted: HashSet<&str> = resource_urls.iter().map(String::as_str).collect();
            let matched = entry
                .status
                .resources
                .iter()
                .filter(|r| wanted.contains(r.url.as_str()))
                .cloned()
                .collect();
            (entry.status.config.clone(), matched)
        };

        let base_dir = PathBuf::from(
            target_dir_override
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or(config.target_dir),
        );
        let layout = layout_override.unwrap_or(config.layout_mode);
        let queue_id = queue_override
            .filter(|q| !q.trim().is_empty())
            .unwrap_or(config.queue_id);
        let should_rewrite_mirror =
            layout == GrabberLayoutMode::MirrorDirectory && config.rewrite_links_for_offline;

        let start_url_parsed = Url::parse(&config.start_url).ok();
        let mut task_ids = Vec::with_capacity(selected.len());
        let mut mirror_items = Vec::new();

        for res in selected {
            let save_dir_override = match layout {
                GrabberLayoutMode::FlatDirectory => Some(base_dir.clone()),
                GrabberLayoutMode::MirrorDirectory => {
                    let rel_path = PathBuf::from(&res.relative_path);
                    let dir = match rel_path.parent() {
                        Some(p) if !p.as_os_str().is_empty() => base_dir.join(p),
                        _ => base_dir.clone(),
                    };
                    Some(dir)
                }
                GrabberLayoutMode::ByCategory => None,
            };
            let mut headers = HashMap::new();
            headers.insert("Referer".into(), config.start_url.clone());
            // Never leak project Cookie to third-party external domains.
            if let (Some(c), Some(start_u), Ok(res_u)) = (
                config
                    .cookie_header
                    .as_deref()
                    .filter(|s| !s.trim().is_empty()),
                start_url_parsed.as_ref(),
                Url::parse(&res.url),
            ) {
                if probe::should_attach_cookie(&res_u, start_u, config.domain_scope) {
                    headers.insert("Cookie".into(), c.to_string());
                }
            }
            if !config.use_site_logins {
                headers.insert("X-ADM-Skip-Site-Login".into(), "1".into());
            }
            let rewrite_kind = if should_rewrite_mirror {
                classify_mirror_rewrite_kind(&res)
            } else {
                None
            };
            let res_url = res.url.clone();
            let tid = self
                .spawn_file_download_params(FileDownloadParams {
                    url: res.url,
                    filename: res.filename,
                    has_explicit_filename: true,
                    headers,
                    explicit_max_connections: None,
                    speed_limit_bps: None,
                    conflict_policy: None,
                    method: None,
                    post_body_b64: None,
                    category_override: None,
                    save_dir_override,
                    queue_id: Some(queue_id.clone()),
                    start_paused: false,
                    known_total_bytes: res.size_bytes,
                    expected_checksum: None,
                    description: Some(format!("Grabber: {}", config.name)),
                    proxy_override: None,
                    completion_action: None,
                    prefetch_handoff: None,
                    subtitle_attachments: None,
                })
                .await;
            if should_rewrite_mirror {
                mirror_items.push((tid.clone(), res_url, rewrite_kind));
            }
            task_ids.push(tid);
        }

        if should_rewrite_mirror && !mirror_items.is_empty() {
            self.register_mirror_batch(project_id, mirror_items).await;
        }
        Ok(task_ids)
    }

    pub(super) async fn update_grabber_progress(
        &self,
        project_id: &str,
        run_id: u64,
        pages_crawled: usize,
        resources: Vec<GrabberResourceDto>,
    ) {
        let snapshot = {
            let mut guard = self.grabber_projects.write().await;
            let Some(entry) = guard.get_mut(project_id) else {
                return;
            };
            if entry.run_id != run_id {
                return;
            }
            entry.status.pages_crawled = pages_crawled;
            entry.status.resources = resources;
            entry.status.redacted()
        };
        self.broadcast_grabber_update(&snapshot);
    }

    pub(super) async fn finish_grabber(
        &self,
        project_id: &str,
        run_id: u64,
        state: String,
        pages_crawled: usize,
        resources: Vec<GrabberResourceDto>,
    ) {
        let snapshot = {
            let mut guard = self.grabber_projects.write().await;
            let Some(entry) = guard.get_mut(project_id) else {
                return;
            };
            if entry.run_id != run_id {
                return;
            }
            entry.cancel = None;
            entry.status.state = state;
            entry.status.pages_crawled = pages_crawled;
            entry.status.resources = resources;
            entry.status.clone()
        };
        let _ = self.store.upsert_grabber_project(&snapshot);
        self.broadcast_grabber_update(&snapshot.redacted());
    }

    pub(super) fn broadcast_grabber_update(&self, project: &GrabberProjectStatusDto) {
        let _ = self.events_tx.send(Envelope::request(
            self.next_seq(),
            MessageBody::GrabberProjectUpdate {
                project: project.redacted(),
            },
        ));
    }
}
