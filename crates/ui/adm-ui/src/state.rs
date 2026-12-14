//! Platform-agnostic Workbench application state for Mobile (iOS/Android) & HarmonyOS NEXT shells.

use std::collections::HashMap;

use adm_ipc::{
    is_active_task_status, AppSettings, MessageBody, TaskStatusDto, MAIN_QUEUE_ID,
};

/// Active bottom-bar destination on mobile screens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MobileTab {
    #[default]
    Queue,
    Add,
    Settings,
}

/// Shared reactive state container powering `MobileShellRoot` and cross-platform Workbench previews.
#[derive(Debug, Clone)]
pub struct WorkbenchAppState {
    pub app_label: String,
    pub endpoint_label: String,
    pub platform_tag: String,
    pub wasm_runtime_enabled: bool,
    pub dark_theme: bool,
    pub zh_cn: bool,
    pub tasks: HashMap<String, TaskStatusDto>,
    pub task_order: Vec<String>,
    pub selected_task_id: Option<String>,
    pub mobile_detail_open: bool,
    pub search_query: String,
    pub active_tab: MobileTab,
    pub settings: AppSettings,
    pub plugin_count: usize,
    pub notice: Option<String>,
}

impl Default for WorkbenchAppState {
    fn default() -> Self {
        Self::new("adm-mobile", "in-process", "mobile", false)
    }
}

impl WorkbenchAppState {
    pub fn new(
        app_label: impl Into<String>,
        endpoint_label: impl Into<String>,
        platform_tag: impl Into<String>,
        wasm_runtime_enabled: bool,
    ) -> Self {
        Self {
            app_label: app_label.into(),
            endpoint_label: endpoint_label.into(),
            platform_tag: platform_tag.into(),
            wasm_runtime_enabled,
            dark_theme: true,
            zh_cn: true,
            tasks: HashMap::new(),
            task_order: Vec::new(),
            selected_task_id: None,
            mobile_detail_open: false,
            search_query: String::new(),
            active_tab: MobileTab::Queue,
            settings: AppSettings::default(),
            plugin_count: 0,
            notice: None,
        }
    }

    /// Apply any incoming `adm-ipc` `MessageBody` from WebSocket or in-process `DownloadManager`.
    pub fn apply_message(&mut self, msg: MessageBody) {
        match msg {
            MessageBody::Welcome { ws_url, .. } => {
                if !ws_url.is_empty() && !ws_url.ends_with(":0") {
                    self.endpoint_label = ws_url;
                }
            }
            MessageBody::TaskList { tasks } => {
                self.task_order.clear();
                self.tasks.clear();
                for t in tasks {
                    let id = t.task_id.clone();
                    self.task_order.push(id.clone());
                    self.tasks.insert(id, t);
                }
                if self
                    .selected_task_id
                    .as_deref()
                    .is_none_or(|id| !self.tasks.contains_key(id))
                {
                    self.selected_task_id = self.task_order.first().cloned();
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
                    self.task_order.insert(0, task_id.clone());
                    self.tasks.insert(
                        task_id.clone(),
                        TaskStatusDto {
                            task_id: task_id.clone(),
                            url,
                            filename,
                            output_path,
                            category: String::new(),
                            queue_id: MAIN_QUEUE_ID.to_string(),
                            queue_order: 0,
                            task_kind: "file".into(),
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
                    if self.selected_task_id.is_none() {
                        self.selected_task_id = Some(task_id);
                    }
                }
            }
            MessageBody::TaskTrace(payload) => {
                if let Some(existing) = self.tasks.get_mut(&payload.task_id) {
                    if let Some(proto) = payload.protocol_label {
                        existing.protocol_label = Some(proto);
                    }
                    if let Some(probe) = payload.probe_summary {
                        existing.probe_summary = Some(probe);
                    }
                    if !payload.entries.is_empty() {
                        existing.trace_logs.extend(payload.entries);
                        if existing.trace_logs.len() > 64 {
                            let drain = existing.trace_logs.len() - 64;
                            existing.trace_logs.drain(0..drain);
                        }
                    }
                }
            }
            MessageBody::SettingsSnapshot { settings, .. }
            | MessageBody::SettingsUpdated { settings, .. } => {
                self.zh_cn = settings.language.to_ascii_lowercase().starts_with("zh");
                self.dark_theme = !settings.ui_preferences.theme.eq_ignore_ascii_case("light");
                self.settings = settings;
            }
            MessageBody::PluginsList(payload) => {
                self.plugin_count = payload.plugins.len();
            }
            MessageBody::Error { message, .. } => {
                self.notice = Some(message);
            }
            _ => {}
        }
    }

    pub fn visible_tasks(&self) -> Vec<TaskStatusDto> {
        let q = self.search_query.trim().to_ascii_lowercase();
        let mut active = Vec::new();
        let mut rest = Vec::new();
        for id in &self.task_order {
            if let Some(task) = self.tasks.get(id) {
                if !q.is_empty()
                    && !task.filename.to_ascii_lowercase().contains(&q)
                    && !task.url.to_ascii_lowercase().contains(&q)
                {
                    continue;
                }
                if is_active_task_status(&task.status) {
                    active.push(task.clone());
                } else {
                    rest.push(task.clone());
                }
            }
        }
        active.extend(rest);
        active
    }

    pub fn total_speed_bps(&self) -> u64 {
        self.tasks
            .values()
            .filter(|t| is_active_task_status(&t.status))
            .map(|t| t.speed_bps)
            .sum()
    }

    pub fn total_active_connections(&self) -> usize {
        self.tasks
            .values()
            .filter(|t| is_active_task_status(&t.status))
            .map(|t| t.active_workers)
            .sum()
    }
}
