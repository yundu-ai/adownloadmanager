//! Grabber template CRUD, browser cookie sync, scheduled runs, and IPC dispatch.

use adm_ipc::{
    Envelope, GrabberProjectConfigDto, GrabberTemplateDto, MessageBody, QueueScheduleDto,
};
use tracing::info;
use url::Url;
use uuid::Uuid;

use crate::manager::clock::{compute_next_wake_unix_secs, schedule_matches_edge, ClockTime};
use crate::manager::DownloadManager;

pub(crate) fn sanitize_grabber_template(mut template: GrabberTemplateDto) -> GrabberTemplateDto {
    let raw = template.config_json.trim();
    if raw.is_empty() {
        return template;
    }
    if let Ok(mut parsed) = serde_json::from_str::<GrabberProjectConfigDto>(raw) {
        if parsed.cookie_header.is_some() {
            parsed.cookie_header = None;
            if let Ok(cleaned) = serde_json::to_string(&parsed) {
                template.config_json = cleaned;
            }
        }
    }
    template
}

impl DownloadManager {
    pub fn list_grabber_templates(&self) -> Vec<GrabberTemplateDto> {
        self.store
            .list_grabber_templates()
            .unwrap_or_else(|_| adm_store::default_grabber_templates())
            .into_iter()
            .map(sanitize_grabber_template)
            .collect()
    }

    pub fn save_grabber_template(
        &self,
        mut template: GrabberTemplateDto,
    ) -> Result<Vec<GrabberTemplateDto>, String> {
        template.name = template.name.trim().to_string();
        if template.name.is_empty() {
            return Err("grabber template name cannot be empty".into());
        }
        template.template_id = template.template_id.trim().to_string();
        if template.template_id.is_empty() {
            template.template_id =
                format!("tpl_{}", &Uuid::new_v4().simple().to_string()[..10]);
        }

        // Prevent modifying built-in preset templates.
        let existing = self.list_grabber_templates();
        if existing
            .iter()
            .any(|t| t.template_id == template.template_id && t.is_builtin)
        {
            return Err(format!(
                "cannot modify built-in grabber template '{}'",
                template.template_id
            ));
        }

        // Validate config_json deserializes into GrabberProjectConfigDto and strip cookie_header (ADR-0005).
        let cfg_raw = template.config_json.trim();
        let cfg_json = if cfg_raw.is_empty() { "{}" } else { cfg_raw };
        let mut parsed: GrabberProjectConfigDto = serde_json::from_str(cfg_json)
            .map_err(|e| format!("invalid grabber template config_json: {e}"))?;
        parsed.cookie_header = None;
        template.config_json = serde_json::to_string(&parsed).map_err(|e| e.to_string())?;
        template.is_builtin = false;
        template.updated_at = adm_store::unix_now();

        self.store
            .upsert_grabber_template(&template)
            .map_err(|e| e.to_string())?;
        let updated = self.list_grabber_templates();
        self.broadcast_grabber_templates(&updated);
        Ok(updated)
    }

    pub fn delete_grabber_template(
        &self,
        template_id: &str,
    ) -> Result<Vec<GrabberTemplateDto>, String> {
        let trimmed = template_id.trim();
        if trimmed.is_empty() {
            return Err("template_id cannot be empty".into());
        }
        let existing = self.list_grabber_templates();
        let Some(found) = existing.iter().find(|t| t.template_id == trimmed) else {
            return Err(format!("grabber template '{trimmed}' not found"));
        };
        if found.is_builtin {
            return Err(format!(
                "cannot delete built-in grabber template '{trimmed}'"
            ));
        }
        let deleted = self
            .store
            .delete_grabber_template(trimmed)
            .map_err(|e| e.to_string())?;
        if !deleted {
            return Err(format!(
                "cannot delete built-in or missing grabber template '{trimmed}'"
            ));
        }
        let updated = self.list_grabber_templates();
        self.broadcast_grabber_templates(&updated);
        Ok(updated)
    }

    fn broadcast_grabber_templates(&self, templates: &[GrabberTemplateDto]) {
        let sanitized: Vec<GrabberTemplateDto> = templates
            .iter()
            .cloned()
            .map(sanitize_grabber_template)
            .collect();
        let _ = self.events_tx.send(Envelope::request(
            self.next_seq(),
            MessageBody::GrabberTemplatesList {
                templates: sanitized,
            },
        ));
    }

    /// Sync browser cookies for `site_url` into either a specific Grabber project or all
    /// projects matching `site_url`'s host, and cache the host cookie for new projects.
    pub async fn sync_grabber_cookie(
        &self,
        project_id: Option<String>,
        site_url: String,
        cookie_header: String,
    ) -> Result<usize, String> {
        let parsed = Url::parse(site_url.trim())
            .ok()
            .filter(|u| matches!(u.scheme(), "http" | "https"))
            .ok_or_else(|| "site_url must be a valid http(s):// URL".to_string())?;
        let host = parsed
            .host_str()
            .map(|h| h.to_ascii_lowercase())
            .ok_or_else(|| "site_url must contain a valid host".to_string())?;

        let trimmed_cookie = cookie_header.trim().to_string();
        let next_cookie = (!trimmed_cookie.is_empty()).then_some(trimmed_cookie);

        {
            let mut host_map = self.grabber_host_cookies.write().await;
            match &next_cookie {
                Some(c) => {
                    host_map.insert(host.clone(), c.clone());
                }
                None => {
                    host_map.remove(&host);
                }
            }
        }

        let target_pid = project_id
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let updated_snapshots = {
            let mut guard = self.grabber_projects.write().await;
            if let Some(pid) = target_pid {
                let entry = guard
                    .get_mut(&pid)
                    .ok_or_else(|| format!("grabber project '{pid}' not found"))?;
                entry.status.config.cookie_header = next_cookie;
                vec![entry.status.clone()]
            } else {
                let mut snapshots = Vec::new();
                for entry in guard.values_mut() {
                    let matches_host = Url::parse(&entry.status.config.start_url)
                        .ok()
                        .and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase()))
                        .is_some_and(|h| h == host);
                    if matches_host {
                        entry.status.config.cookie_header = next_cookie.clone();
                        snapshots.push(entry.status.clone());
                    }
                }
                snapshots
            }
        };

        for snap in &updated_snapshots {
            let _ = self.store.upsert_grabber_project(snap);
            self.broadcast_grabber_update(&snap.redacted());
        }
        Ok(updated_snapshots.len())
    }

    /// Evaluate all scheduled Grabber Projects against `self.clock` (`SystemClock` or `FakeClock`).
    pub async fn tick_grabber_schedules(&self) {
        let now = self.clock.read().unwrap().now();
        let scheduled: Vec<(String, String, QueueScheduleDto)> = {
            let guard = self.grabber_projects.read().await;
            guard
                .values()
                .filter_map(|e| {
                    e.status.config.schedule.clone().map(|sched| {
                        (
                            e.status.config.project_id.clone(),
                            e.status.state.clone(),
                            sched,
                        )
                    })
                })
                .collect()
        };

        for (project_id, state, sched) in scheduled {
            if sched.start_enabled
                && self.try_fire_grabber_schedule_edge(
                    &project_id,
                    "grabber_start",
                    &sched,
                    &sched.start_time,
                    now,
                )
            {
                info!(project_id = %project_id, "scheduled Grabber Project start triggered");
                if !sched.recurring {
                    self.disable_oneshot_grabber_schedule(&project_id, true)
                        .await;
                }
                if state != "crawling" {
                    let _ = self.start_grabber_project(&project_id).await;
                }
            }
            if sched.stop_enabled
                && self.try_fire_grabber_schedule_edge(
                    &project_id,
                    "grabber_stop",
                    &sched,
                    &sched.stop_time,
                    now,
                )
            {
                info!(project_id = %project_id, "scheduled Grabber Project stop triggered");
                if !sched.recurring {
                    self.disable_oneshot_grabber_schedule(&project_id, false)
                        .await;
                }
                if state == "crawling" {
                    let _ = self.stop_grabber_project(&project_id).await;
                }
            }
        }
    }

    pub(crate) async fn run_startup_grabbers(&self) -> Vec<String> {
        let ids: Vec<String> = {
            let guard = self.grabber_projects.read().await;
            guard
                .values()
                .filter(|e| {
                    e.status
                        .config
                        .schedule
                        .as_ref()
                        .is_some_and(|s| s.start_on_startup)
                })
                .map(|e| e.status.config.project_id.clone())
                .collect()
        };
        let mut started = Vec::new();
        for pid in ids {
            if self.start_grabber_project(&pid).await.is_ok() {
                started.push(pid);
            }
        }
        started
    }

    pub(crate) async fn earliest_grabber_wake_unix_secs(&self, now: ClockTime) -> Option<i64> {
        let guard = self.grabber_projects.read().await;
        guard
            .values()
            .filter_map(|e| {
                e.status
                    .config
                    .schedule
                    .as_ref()
                    .and_then(|s| compute_next_wake_unix_secs(s, now))
            })
            .min()
    }

    fn try_fire_grabber_schedule_edge(
        &self,
        project_id: &str,
        kind: &str,
        schedule: &QueueScheduleDto,
        time_str: &str,
        now: ClockTime,
    ) -> bool {
        if !schedule_matches_edge(schedule, time_str, now) {
            return false;
        }
        let key = format!("{kind}:{project_id}");
        let mut guard = self.schedule_last_fired.lock().unwrap();
        if guard.get(&key).copied() == Some(now.minute_epoch) {
            return false;
        }
        guard.insert(key, now.minute_epoch);
        true
    }

    async fn disable_oneshot_grabber_schedule(&self, project_id: &str, is_start: bool) {
        let updated = {
            let mut guard = self.grabber_projects.write().await;
            guard.get_mut(project_id).map(|entry| {
                if let Some(sched) = entry.status.config.schedule.as_mut() {
                    if is_start {
                        sched.start_enabled = false;
                    } else {
                        sched.stop_enabled = false;
                    }
                }
                entry.status.clone()
            })
        };
        if let Some(snap) = updated {
            let _ = self.store.upsert_grabber_project(&snap);
            self.broadcast_grabber_update(&snap.redacted());
        }
    }

    pub(crate) async fn handle_grabber_message(&self, body: MessageBody) -> MessageBody {
        match body {
            MessageBody::ListGrabberProjects => MessageBody::GrabberProjectsList {
                projects: self.list_grabber_projects().await,
            },
            MessageBody::SaveGrabberProject { config } => {
                match self.save_grabber_project(config).await {
                    Ok(project) => MessageBody::GrabberProjectUpdate { project },
                    Err(message) => MessageBody::Error {
                        code: "grabber_save_failed".into(),
                        message,
                    },
                }
            }
            MessageBody::DeleteGrabberProject { project_id } => {
                match self.delete_grabber_project(&project_id).await {
                    Ok(projects) => MessageBody::GrabberProjectsList { projects },
                    Err(message) => MessageBody::Error {
                        code: "grabber_delete_failed".into(),
                        message,
                    },
                }
            }
            MessageBody::StartGrabberProject { project_id } => {
                match self.start_grabber_project(&project_id).await {
                    Ok(()) => MessageBody::Ack {
                        ok: true,
                        message: Some("grabber started".into()),
                    },
                    Err(message) => MessageBody::Error {
                        code: "grabber_start_failed".into(),
                        message,
                    },
                }
            }
            MessageBody::StopGrabberProject { project_id } => {
                let ok = self.stop_grabber_project(&project_id).await;
                MessageBody::Ack {
                    ok,
                    message: Some(if ok {
                        "grabber stopped".into()
                    } else {
                        "grabber not found".into()
                    }),
                }
            }
            MessageBody::EnqueueGrabberResources {
                project_id,
                resource_urls,
                target_dir,
                layout_mode,
                queue_id,
            } => match self
                .enqueue_grabber_resources(
                    &project_id,
                    &resource_urls,
                    target_dir,
                    layout_mode,
                    queue_id,
                )
                .await
            {
                Ok(task_ids) => MessageBody::BatchDownloadResult {
                    accepted_count: task_ids.len(),
                    task_ids,
                },
                Err(message) => MessageBody::Error {
                    code: "grabber_enqueue_failed".into(),
                    message,
                },
            },
            MessageBody::ListGrabberTemplates => MessageBody::GrabberTemplatesList {
                templates: self.list_grabber_templates(),
            },
            MessageBody::SaveGrabberTemplate { template } => {
                match self.save_grabber_template(template) {
                    Ok(templates) => MessageBody::GrabberTemplatesList { templates },
                    Err(message) => MessageBody::Error {
                        code: "grabber_template_save_failed".into(),
                        message,
                    },
                }
            }
            MessageBody::DeleteGrabberTemplate { template_id } => {
                match self.delete_grabber_template(&template_id) {
                    Ok(templates) => MessageBody::GrabberTemplatesList { templates },
                    Err(message) => MessageBody::Error {
                        code: "grabber_template_delete_failed".into(),
                        message,
                    },
                }
            }
            MessageBody::SyncGrabberCookie {
                project_id,
                site_url,
                cookie_header,
            } => match self
                .sync_grabber_cookie(project_id, site_url, cookie_header)
                .await
            {
                Ok(updated) => MessageBody::Ack {
                    ok: true,
                    message: Some(format!(
                        "synced grabber cookie (updated {updated} project(s))"
                    )),
                },
                Err(message) => MessageBody::Error {
                    code: "grabber_cookie_sync_failed".into(),
                    message,
                },
            },
            MessageBody::FinalizeGrabberMirror { project_id } => {
                match self.finalize_grabber_mirror(&project_id).await {
                    Ok(rewritten) => MessageBody::Ack {
                        ok: true,
                        message: Some(format!("rewrote {rewritten} offline mirror file(s)")),
                    },
                    Err(message) => MessageBody::Error {
                        code: "grabber_mirror_finalize_failed".into(),
                        message,
                    },
                }
            }
            _ => MessageBody::Error {
                code: "unexpected_message".into(),
                message: "unexpected grabber message type".into(),
            },
        }
    }
}
