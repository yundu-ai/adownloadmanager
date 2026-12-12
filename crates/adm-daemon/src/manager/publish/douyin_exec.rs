use adm_ipc::{
    CompleteManualPublishRequest, ExternalToolKindDto, MessageBody, PublishTaskDto,
    PublishTaskStatus,
};
use adm_platform::tools::{platform_tool_limitation, ToolInvocation};
use adm_store::unix_now;
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use tracing::warn;

use super::auth_douyin::douyin_cli_isolated_env;
use super::{ensure_account_dir, redact_cli_output};
use crate::manager::DownloadManager;

pub const DOUYIN_CREATOR_CENTER_URL: &str = "https://creator.douyin.com/";

pub fn format_douyin_handoff_caption(task: &PublishTaskDto) -> String {
    let mut parts = Vec::new();
    let title = task.title.trim();
    if !title.is_empty() {
        parts.push(title.to_string());
    }
    if let Some(ref dy) = task.metadata.douyin {
        let desc = dy.description.trim();
        if !desc.is_empty() {
            parts.push(desc.to_string());
        }
        let tags: Vec<String> = dy
            .hashtags
            .iter()
            .map(|t| t.trim())
            .filter(|t| !t.is_empty())
            .map(|t| {
                if t.starts_with('#') {
                    t.to_string()
                } else {
                    format!("#{t}")
                }
            })
            .collect();
        if !tags.is_empty() {
            parts.push(tags.join(" "));
        }
    }
    parts.join("\n")
}

impl DownloadManager {
    /// Detect whether the installed `douyin-open-cli` binary supports an official `video upload` /
    /// `video publish` command and runs on a supported OS/arch.
    pub(crate) async fn is_douyin_direct_upload_available(&self) -> bool {
        let (os, arch) = self.current_os_arch();
        if platform_tool_limitation("douyin_open_cli", &os, &arch).is_some() {
            return false;
        }
        let Some((bin, _)) = self
            .resolve_external_tool(ExternalToolKindDto::DouyinOpenCli)
            .await
        else {
            return false;
        };
        let inv = ToolInvocation {
            program: bin,
            args: vec!["video".into(), "--help".into()],
            env: HashMap::new(),
            working_dir: None,
            timeout_ms: 5_000,
        };
        let runner = self.current_tool_runner();
        match tokio::task::spawn_blocking(move || runner.run(&inv, None, None)).await {
            Ok(Ok(out)) if out.exit_code == 0 => {
                let help = format!("{}\n{}", out.stdout, out.stderr).to_ascii_lowercase();
                help.lines().any(|line| {
                    let trimmed = line.trim_start();
                    trimmed.starts_with("upload") || trimmed.starts_with("publish")
                })
            }
            _ => false,
        }
    }

    pub(crate) async fn execute_douyin_manual_handoff(&self, mut task: PublishTaskDto) {
        let caption = format_douyin_handoff_caption(&task);
        if !caption.is_empty() {
            if let Err(e) = self.platform.copy_to_clipboard(&caption) {
                warn!(task_id = %task.id, error = %e, "failed to copy Douyin caption to clipboard");
            }
        }
        if let Some(first_file) = task.media_files.first() {
            if let Err(e) = self.platform.reveal_in_folder(Path::new(first_file)) {
                warn!(task_id = %task.id, error = %e, "failed to reveal Douyin video in folder");
            }
        }
        if let Err(e) = self.platform.open_url(DOUYIN_CREATOR_CENTER_URL) {
            warn!(task_id = %task.id, error = %e, "failed to open Douyin creator center");
        }
        task.status = PublishTaskStatus::PendingManual;
        task.logs_tail = caption;
        task.updated_at = unix_now();
        let _ = self.store.upsert_publish_task(&task);
        self.broadcast_publish_task(&task);
    }

    pub(crate) async fn handle_trigger_manual_publish_handoff(
        &self,
        publish_task_id: &str,
    ) -> MessageBody {
        let Ok(Some(task)) = self.store.get_publish_task(publish_task_id) else {
            return MessageBody::Error {
                code: "publish_task_not_found".into(),
                message: format!("unknown Publish Task '{publish_task_id}'"),
            };
        };
        self.execute_douyin_manual_handoff(task.clone()).await;
        let updated = self
            .store
            .get_publish_task(publish_task_id)
            .ok()
            .flatten()
            .unwrap_or(task);
        MessageBody::PublishTaskUpdate { task: updated }
    }

    pub(crate) async fn handle_complete_manual_publish_task(
        &self,
        req: CompleteManualPublishRequest,
    ) -> MessageBody {
        let Ok(Some(mut task)) = self.store.get_publish_task(&req.publish_task_id) else {
            return MessageBody::Error {
                code: "publish_task_not_found".into(),
                message: format!("unknown Publish Task '{}'", req.publish_task_id),
            };
        };
        if task.status != PublishTaskStatus::PendingManual {
            return MessageBody::Error {
                code: "invalid_publish_task_state".into(),
                message: format!(
                    "Publish Task '{}' is in '{}' state; only pending_manual tasks can be marked published manually",
                    task.id,
                    task.status.as_str()
                ),
            };
        }
        let mut remote_id = req
            .remote_id
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let mut remote_url = req
            .remote_url
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        if req.match_latest_via_cli && remote_id.is_none() {
            if let Some((latest_id, latest_url)) =
                self.fetch_latest_douyin_item(&task.account_id).await
            {
                remote_id = latest_id;
                if remote_url.is_none() {
                    remote_url = latest_url;
                }
            }
        }

        task.status = PublishTaskStatus::Published;
        task.progress_percent = 100;
        task.remote_id = remote_id;
        task.remote_url = remote_url;
        task.error_message = None;
        let now = unix_now();
        task.published_at = Some(now);
        task.updated_at = now;
        let _ = self.store.upsert_publish_task(&task);
        self.broadcast_publish_task(&task);
        MessageBody::PublishTaskUpdate { task }
    }

    /// Official `douyin-open-cli` direct video upload adapter slot (active once upstream CLI exposes
    /// a `video upload` subcommand).
    pub(crate) async fn run_douyin_direct_upload_task(
        &self,
        mut task: PublishTaskDto,
        cancel: Arc<AtomicBool>,
    ) {
        let task_id_key = task.id.clone();
        let finish_cleanup = || {
            self.publish_state
                .active_task_cancels
                .lock()
                .unwrap()
                .remove(&task_id_key);
        };

        let Ok(Some(acc)) = self.store.get_publish_account(&task.account_id) else {
            task.status = PublishTaskStatus::Failed;
            task.error_message = Some(format!("Publish Account '{}' not found", task.account_id));
            task.updated_at = unix_now();
            let _ = self.store.upsert_publish_task(&task);
            self.broadcast_publish_task(&task);
            finish_cleanup();
            return;
        };
        let Some((bin, _)) = self
            .resolve_external_tool(ExternalToolKindDto::DouyinOpenCli)
            .await
        else {
            task.status = PublishTaskStatus::Failed;
            task.error_message = Some("douyin-open-cli is not installed".into());
            task.updated_at = unix_now();
            let _ = self.store.upsert_publish_task(&task);
            self.broadcast_publish_task(&task);
            finish_cleanup();
            return;
        };
        let data_dir = self.current_data_dir();
        let Ok(acc_dir) = ensure_account_dir(&data_dir, &acc) else {
            task.status = PublishTaskStatus::Failed;
            task.error_message = Some("failed to access account credential dir".into());
            task.updated_at = unix_now();
            let _ = self.store.upsert_publish_task(&task);
            self.broadcast_publish_task(&task);
            finish_cleanup();
            return;
        };

        task.status = PublishTaskStatus::Uploading;
        task.updated_at = unix_now();
        let _ = self.store.upsert_publish_task(&task);
        self.broadcast_publish_task(&task);

        let mut args = vec![
            "video".into(),
            "upload".into(),
            "--title".into(),
            task.title.clone(),
            "--output".into(),
            "json".into(),
            "--yes".into(),
        ];
        if let Some(first_file) = task.media_files.first() {
            args.push("--file".into());
            args.push(first_file.clone());
        }
        if let Some(ref cover) = task.cover_path.as_deref().filter(|s| !s.trim().is_empty()) {
            args.push("--cover".into());
            args.push((*cover).to_string());
        }
        if let Some(ref dy) = task.metadata.douyin {
            if !dy.hashtags.is_empty() {
                args.push("--tags".into());
                args.push(dy.hashtags.join(","));
            }
        }

        let inv = ToolInvocation {
            program: bin,
            args,
            env: douyin_cli_isolated_env(&acc_dir),
            working_dir: None,
            timeout_ms: 0,
        };
        let logs = Arc::new(Mutex::new(Vec::<String>::new()));
        let logs_cb = logs.clone();
        let runner = self.current_tool_runner();
        let res = tokio::task::spawn_blocking(move || {
            let cb = move |line: &str| {
                let mut g = logs_cb.lock().unwrap();
                g.push(redact_cli_output(line));
                if g.len() > 40 {
                    g.remove(0);
                }
            };
            runner.run(&inv, Some(&cancel), Some(&cb))
        })
        .await;

        task.logs_tail = logs.lock().unwrap().join("\n");
        match res {
            Ok(Ok(out)) if out.cancelled => {
                task.status = PublishTaskStatus::Failed;
                task.error_message = Some("upload cancelled".into());
            }
            Ok(Ok(out)) if out.exit_code == 0 => {
                task.status = PublishTaskStatus::Published;
                task.progress_percent = 100;
                task.uploaded_bytes = task.total_bytes.unwrap_or(0);
                task.published_at = Some(unix_now());
                if let Some(v) = parse_last_json_object(&out.stdout) {
                    task.remote_id = v
                        .pointer("/data/item_id")
                        .or_else(|| v.get("item_id"))
                        .and_then(Value::as_str)
                        .map(String::from);
                    task.remote_url = v
                        .pointer("/data/share_url")
                        .or_else(|| v.get("share_url"))
                        .and_then(Value::as_str)
                        .map(String::from);
                }
            }
            Ok(Ok(out)) => {
                task.status = PublishTaskStatus::Failed;
                task.error_message = Some(format!(
                    "douyin-open-cli video upload failed ({}): {}",
                    out.exit_code,
                    redact_cli_output(out.stderr.trim())
                ));
            }
            Ok(Err(e)) => {
                task.status = PublishTaskStatus::Failed;
                task.error_message = Some(e.to_string());
            }
            Err(e) => {
                task.status = PublishTaskStatus::Failed;
                task.error_message = Some(e.to_string());
            }
        }
        task.updated_at = unix_now();
        let _ = self.store.upsert_publish_task(&task);
        self.broadcast_publish_task(&task);
        finish_cleanup();
    }

    async fn fetch_latest_douyin_item(
        &self,
        account_id: &str,
    ) -> Option<(Option<String>, Option<String>)> {
        let MessageBody::DouyinPublishedVideosResult(res) = self
            .handle_list_douyin_videos(adm_ipc::ListDouyinVideosRequest {
                account_id: account_id.to_string(),
                count: Some(1),
            })
            .await
        else {
            return None;
        };
        let first = res.items.first()?;
        let id = first
            .get("item_id")
            .and_then(Value::as_str)
            .map(String::from);
        let url = first
            .get("share_url")
            .and_then(Value::as_str)
            .map(String::from);
        Some((id, url))
    }
}

fn parse_last_json_object(stdout: &str) -> Option<Value> {
    if let Ok(v) = serde_json::from_str::<Value>(stdout.trim()) {
        return Some(v);
    }
    for line in stdout.lines().rev() {
        if let Ok(v) = serde_json::from_str::<Value>(line.trim()) {
            if v.is_object() {
                return Some(v);
            }
        }
    }
    None
}
