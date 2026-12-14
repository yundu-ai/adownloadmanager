use adm_ipc::{
    AppSettings, MessageBody, QueueCompletionAction, TaskStatusDto, MAIN_QUEUE_ID,
};
use std::collections::HashMap;

use super::{
    is_completed_status, is_failed_status, ApplyOutcome, ConnectionStatus, DesktopState,
    DuplicateUrlPending, PowerCountdownState, QuotaStatusState,
};
use crate::i18n::Language;
use crate::prefs::{DensityMode, ThemeMode, VisualPreset};

fn is_progress_window_trigger_status(status: &str) -> bool {
    let lower = status.to_ascii_lowercase();
    lower.starts_with("downloading") || lower.starts_with("recording")
}

fn is_task_completed_transition(status: &str) -> bool {
    status.to_ascii_lowercase().starts_with("completed")
}

impl DesktopState {
    /// Pure domain reducer applying an incoming `adm-ipc` `MessageBody` into `DesktopState`.
    pub fn apply_message(&mut self, msg: MessageBody) -> ApplyOutcome {
        let mut outcome = ApplyOutcome::default();
        match msg {
            MessageBody::Welcome {
                daemon_version,
                ws_url,
                site_rules,
                ..
            } => {
                self.connection.status = ConnectionStatus::Connected;
                self.connection.daemon_version = daemon_version;
                self.connection.ws_url = ws_url;
                if !site_rules.is_empty() {
                    self.site_rules = site_rules;
                }
            }
            MessageBody::ConfigUpdated {
                capture_extensions,
                excluded_domains,
                site_rules,
                media_auto_best_quality,
                force_capture_hotkey,
                bypass_capture_hotkey,
                media_panel,
                subtitle_preferences,
                ..
            } => {
                self.settings.capture_extensions = capture_extensions;
                self.settings.excluded_domains = excluded_domains;
                self.settings.media_auto_best_quality = media_auto_best_quality;
                self.settings.force_capture_hotkey = force_capture_hotkey;
                self.settings.bypass_capture_hotkey = bypass_capture_hotkey;
                self.settings.media_panel = media_panel;
                self.settings.subtitle_preferences = subtitle_preferences;
                self.site_rules = site_rules;
            }
            MessageBody::SiteRulesList { version, rules } => {
                self.site_rules_version = version;
                self.site_rules = rules;
            }
            MessageBody::TaskList { tasks } => {
                let mut completed_queues = Vec::new();
                if self.tasks_hydrated {
                    for task in &tasks {
                        let prev_status = self.tasks.get(&task.task_id).map(|p| p.status.as_str());
                        if is_task_completed_transition(&task.status)
                            && !prev_status.is_some_and(is_task_completed_transition)
                        {
                            outcome.completed_task_ids.push(task.task_id.clone());
                            if !completed_queues.contains(&task.queue_id) {
                                completed_queues.push(task.queue_id.clone());
                            }
                        } else if is_failed_status(&task.status)
                            && !prev_status.is_some_and(is_failed_status)
                        {
                            outcome.failed_task_ids.push(task.task_id.clone());
                        }
                    }
                }
                self.replace_tasks(tasks);
                self.tasks_hydrated = true;
                for qid in completed_queues {
                    if self.is_queue_cleanly_completed(&qid) {
                        outcome.completed_queue_ids.push(qid);
                    }
                }
            }
            MessageBody::TaskProgress {
                task_id,
                url,
                filename,
                output_path,
                downloaded_bytes,
                total_bytes,
                speed_bps,
                active_workers,
                total_splits,
                status,
                is_live_recording,
                recorded_duration_secs,
                segments,
            } => {
                let prev_status = self.tasks.get(&task_id).map(|t| t.status.clone());
                let prev_queue_id = self.tasks.get(&task_id).map(|t| t.queue_id.clone());
                let entered_progress = is_progress_window_trigger_status(&status)
                    && !prev_status
                        .as_deref()
                        .is_some_and(is_progress_window_trigger_status);
                if entered_progress {
                    outcome.started_progress_task_ids.push(task_id.clone());
                }
                let became_completed = self.tasks_hydrated
                    && is_task_completed_transition(&status)
                    && !prev_status
                        .as_deref()
                        .is_some_and(is_task_completed_transition);
                if became_completed {
                    outcome.completed_task_ids.push(task_id.clone());
                }
                let became_failed = self.tasks_hydrated
                    && is_failed_status(&status)
                    && !prev_status.as_deref().is_some_and(is_failed_status);
                if became_failed {
                    outcome.failed_task_ids.push(task_id.clone());
                }

                if let Some(existing) = self.tasks.get_mut(&task_id) {
                    if !url.is_empty() {
                        existing.url = url;
                    }
                    if !filename.is_empty() {
                        existing.filename = filename;
                    }
                    if !output_path.is_empty() {
                        existing.output_path = output_path;
                    }
                    existing.downloaded_bytes = downloaded_bytes;
                    existing.total_bytes = total_bytes;
                    existing.speed_bps = speed_bps;
                    existing.active_workers = active_workers;
                    existing.total_splits = total_splits;
                    existing.status = status;
                    existing.is_live_recording = is_live_recording;
                    existing.recorded_duration_secs = recorded_duration_secs;
                    existing.segments = segments;
                } else {
                    self.task_order.push(task_id.clone());
                    self.tasks.insert(
                        task_id.clone(),
                        TaskStatusDto {
                            task_id,
                            url,
                            filename,
                            output_path,
                            category: String::new(),
                            queue_id: MAIN_QUEUE_ID.to_string(),
                            queue_order: 0,
                            task_kind: String::new(),
                            downloaded_bytes,
                            total_bytes,
                            speed_bps,
                            active_workers,
                            total_splits,
                            status,
                            speed_limit_bps: None,
                            completion_action: Default::default(),
                            created_at: 0,
                            last_attempt_at: None,
                            retry_count: 0,
                            ignore_quota: false,
                            force_sync_without_validator: false,
                            is_live_recording,
                            recorded_duration_secs,
                            server_last_modified: None,
                            referer: None,
                            description: None,
                            expected_checksum: None,
                            actual_checksum: None,
                            checksum_status: None,
                            post_process_result: None,
                            awaiting_address_refresh: false,
                            headers: HashMap::new(),
                            segments,
                            protocol_label: None,
                            probe_summary: None,
                            trace_logs: vec![],
                        },
                    );
                    outcome.needs_task_list_refresh = true;
                }
                if became_completed {
                    if let Some(qid) = prev_queue_id {
                        if self.is_queue_cleanly_completed(&qid) {
                            outcome.completed_queue_ids.push(qid);
                        }
                    }
                }
            }
            MessageBody::TaskTrace(payload) => self.apply_task_trace(payload),
            MessageBody::QueueList { queues } => {
                if let Some(ref sel) = self.ui.selected_scheduler_queue_id {
                    if !queues.iter().any(|q| &q.queue_id == sel) {
                        self.ui.selected_scheduler_queue_id =
                            queues.first().map(|q| q.queue_id.clone());
                    }
                }
                self.queues = queues;
            }
            MessageBody::CategoryList { categories } => {
                self.categories = categories;
            }
            MessageBody::SettingsSnapshot {
                settings,
                resolved_proxy,
            }
            | MessageBody::SettingsUpdated {
                settings,
                resolved_proxy,
            } => {
                self.apply_settings_update(settings, resolved_proxy);
            }
            MessageBody::QuotaStatus {
                enabled,
                used_bytes,
                limit_bytes,
                remaining_bytes,
                window_secs,
                reset_in_secs,
                quota_paused_task_ids,
            } => {
                self.quota = Some(QuotaStatusState {
                    enabled,
                    used_bytes,
                    limit_bytes,
                    remaining_bytes,
                    window_secs,
                    reset_in_secs,
                    quota_paused_task_ids,
                });
            }
            MessageBody::GrabberProjectsList { projects } => {
                if let Some(ref sel) = self.ui.grabber_project_id {
                    if !projects.iter().any(|p| &p.config.project_id == sel) {
                        self.ui.grabber_project_id = None;
                        self.ui.grabber_mode = super::GrabberMode::Wizard;
                    }
                }
                self.grabber_projects = projects;
            }
            MessageBody::GrabberProjectUpdate { project } => {
                if let Some(existing) = self
                    .grabber_projects
                    .iter_mut()
                    .find(|p| p.config.project_id == project.config.project_id)
                {
                    *existing = project;
                } else {
                    self.grabber_projects.push(project);
                    self.grabber_projects
                        .sort_by(|a, b| a.config.name.cmp(&b.config.name));
                }
            }
            MessageBody::GrabberTemplatesList { templates } => {
                self.grabber_templates = templates;
            }
            MessageBody::PendingOffersList { offers } => {
                let prev_ids: std::collections::HashSet<&str> = self
                    .pending_offers
                    .iter()
                    .map(|o| o.offer_id.as_str())
                    .collect();
                for o in &offers {
                    if !prev_ids.contains(o.offer_id.as_str()) {
                        outcome.opened_offer_ids.push(o.offer_id.clone());
                    }
                }
                self.pending_offers = offers;
            }
            MessageBody::DownloadOfferPending { offer } => {
                let offer_id = offer.offer_id.clone();
                if let Some(existing) = self
                    .pending_offers
                    .iter_mut()
                    .find(|o| o.offer_id == offer_id)
                {
                    *existing = offer;
                } else {
                    self.pending_offers.push(offer);
                    outcome.opened_offer_ids.push(offer_id);
                }
            }
            MessageBody::DownloadOfferResolved {
                offer_id, accepted, ..
            } => {
                self.pending_offers.retain(|o| o.offer_id != offer_id);
                outcome.resolved_offer_ids.push(offer_id);
                if accepted {
                    outcome.needs_task_list_refresh = true;
                }
            }
            MessageBody::DuplicateUrlDetected {
                pending_id,
                url,
                existing_task_id,
                existing_filename,
                existing_status,
                existing_output_path,
                suggested_filename,
                browser_download_id,
            } => {
                let item = DuplicateUrlPending {
                    pending_id: pending_id.clone(),
                    url,
                    existing_task_id,
                    existing_filename,
                    existing_status,
                    existing_output_path,
                    suggested_filename,
                    browser_download_id,
                };
                if let Some(slot) = self
                    .pending_duplicates
                    .iter_mut()
                    .find(|d| d.pending_id == pending_id)
                {
                    *slot = item;
                } else {
                    self.pending_duplicates.push(item);
                }
            }
            MessageBody::DuplicateUrlResolved {
                pending_id,
                task_id,
                ..
            } => {
                self.pending_duplicates
                    .retain(|d| d.pending_id != pending_id);
                if task_id.is_some() {
                    outcome.needs_task_list_refresh = true;
                }
            }
            MessageBody::PowerActionCountdown {
                countdown_id,
                source,
                action,
                remaining_secs,
            } => {
                if remaining_secs == 0 {
                    self.power_countdown = None;
                    if action == QueueCompletionAction::ExitApp {
                        self.ui.exit_requested = true;
                        outcome.exit_app = true;
                    }
                } else {
                    self.power_countdown = Some(PowerCountdownState {
                        countdown_id,
                        source,
                        action,
                        remaining_secs,
                    });
                }
            }
            MessageBody::PowerActionCancelled { countdown_id } => {
                if self
                    .power_countdown
                    .as_ref()
                    .is_some_and(|c| c.countdown_id == countdown_id)
                {
                    self.power_countdown = None;
                }
            }
            MessageBody::DiagnosticsReport { report } => {
                self.connection.daemon_version = report.daemon_version.clone();
                if self.connection.ws_url.is_empty() {
                    self.connection.ws_url = report.ws_url.clone();
                }
                self.diagnostics = Some(report);
            }
            MessageBody::ChecksumResult {
                task_id,
                algorithm,
                actual,
                expected,
                status,
            } => {
                if let Some(task) = self.tasks.get_mut(&task_id) {
                    task.actual_checksum = Some(format!("{algorithm}:{actual}"));
                    if expected.is_some() {
                        task.expected_checksum = expected;
                    }
                    task.checksum_status = Some(status);
                }
            }
            MessageBody::AddressRefreshStarted { task_id, .. } => {
                if let Some(task) = self.tasks.get_mut(&task_id) {
                    task.awaiting_address_refresh = true;
                }
            }
            MessageBody::AddressRefreshEnded { task_id, .. } => {
                if let Some(task) = self.tasks.get_mut(&task_id) {
                    task.awaiting_address_refresh = false;
                }
                outcome.needs_task_list_refresh = true;
            }
            MessageBody::FocusGui => {
                self.ui.focus_requested_seq = self.ui.focus_requested_seq.saturating_add(1);
                outcome.focus_window = true;
            }
            MessageBody::DownloadDecision { accepted: true, .. }
            | MessageBody::BatchDownloadResult { .. } => {
                outcome.needs_task_list_refresh = true;
            }
            MessageBody::SyncQueueEvent {
                queue_id,
                outcome: sync_outcome,
                message,
                ..
            } => {
                let qname = self.queue_name(&queue_id).to_string();
                let detail = if message.trim().is_empty() {
                    sync_outcome
                } else {
                    message
                };
                self.ui.transient_notice = Some(format!("[{qname}] {detail}"));
            }
            MessageBody::PublishDraftPrompt(prompt) => {
                let seed = crate::state::PublishDraftSeed::from_prompt(&prompt);
                self.creator.pending_publish_prompt = Some(prompt);
                self.ui.active_dialog = Some(crate::state::ActiveDialog::PublishDraft(seed));
                self.ui.focus_requested_seq = self.ui.focus_requested_seq.saturating_add(1);
                outcome.focus_window = true;
            }
            MessageBody::Error { message, .. } => {
                self.ui.transient_notice = Some(message);
            }
            other => {
                if !self.plugins.apply_message(&other) {
                    let lang = self.ui.language;
                    if let Some(notice) = self.creator.apply_message(&other, lang) {
                        self.ui.transient_notice = Some(notice);
                    }
                }
            }
        }
        outcome
    }

    fn is_queue_cleanly_completed(&self, queue_id: &str) -> bool {
        let mut completed_any = false;
        for task in self.tasks.values() {
            if task.queue_id != queue_id {
                continue;
            }
            if !is_completed_status(&task.status) {
                return false;
            }
            if task.status.to_ascii_lowercase().starts_with("completed") {
                completed_any = true;
            }
        }
        completed_any
    }

    fn apply_settings_update(&mut self, settings: AppSettings, resolved_proxy: String) {
        self.ui.language = Language::from_code(&settings.language);
        self.ui.theme = ThemeMode::from_str_lossy(&settings.ui_preferences.theme);
        self.ui.preset = VisualPreset::from_str_lossy(&settings.ui_preferences.preset);
        self.ui.accent_color = settings.ui_preferences.accent_color.clone();
        self.ui.density = DensityMode::from_str_lossy(&settings.ui_preferences.density);
        self.ui.font_family = settings.ui_preferences.font_family.clone();
        self.ui.font_size = settings.ui_preferences.font_size.clamp(11, 18);
        self.ui.reduced_motion = settings.ui_preferences.reduced_motion;
        self.sync_prefs_from_ui();
        self.settings = settings;
        self.resolved_proxy = resolved_proxy;
    }

    fn replace_tasks(&mut self, tasks: Vec<TaskStatusDto>) {
        self.task_order.clear();
        self.tasks.clear();
        for task in tasks {
            let id = task.task_id.clone();
            self.task_order.push(id.clone());
            self.tasks.insert(id, task);
        }
        self.selected_ids.retain(|id| self.tasks.contains_key(id));
        if let Some(ref active_id) = self.active_inspector_id {
            if !self.tasks.contains_key(active_id) {
                self.active_inspector_id = None;
            }
        }
    }
}
