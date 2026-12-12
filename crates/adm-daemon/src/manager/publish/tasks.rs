use adm_ipc::{
    Envelope, MessageBody, PublishAdapterKind, PublishContentKind, PublishDraftPromptEvent,
    PublishPlatform, PublishTaskDto, PublishTaskStatus, SubmitPublishDraftRequest,
};
use adm_store::unix_now;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use uuid::Uuid;

use crate::manager::task_ops::entry_to_stored_task;
use crate::manager::DownloadManager;

const SUBTITLE_LOSSLESS_NOTICE: &str =
    "检测到该视频附带外挂或软封装字幕：B 站与抖音在投稿转码时会剥离 MP4 软字幕，如需在画面内显示翻译字幕，建议先用剪辑软件压制后再选择成品视频发布。";

impl DownloadManager {
    pub fn list_publish_tasks(&self) -> Vec<PublishTaskDto> {
        self.store.list_publish_tasks().unwrap_or_default()
    }

    pub(crate) fn broadcast_publish_task(&self, task: &PublishTaskDto) {
        let _ = self.events_tx.send(Envelope::request(
            self.next_seq(),
            MessageBody::PublishTaskUpdate { task: task.clone() },
        ));
    }

    pub(crate) async fn handle_submit_publish_draft(
        &self,
        req: SubmitPublishDraftRequest,
    ) -> MessageBody {
        if req.targets.is_empty() {
            return MessageBody::Error {
                code: "empty_publish_targets".into(),
                message: "at least one target platform and Publish Account is required".into(),
            };
        }

        // Prefill missing video path, title, source URL, and subtitle notice from source Download Task.
        let mut media_files = req.media_files.clone();
        let mut title = req.title.trim().to_string();
        let mut prefilled_source_url: Option<String> = None;
        let mut detected_subtitles = req.default_metadata.has_subtitle_notice;

        if let Some(ref src_id) = req.source_task_id {
            let guard = self.tasks.read().await;
            if let Some(entry) = guard.get(src_id) {
                if media_files.is_empty() && !entry.status.output_path.trim().is_empty() {
                    media_files.push(entry.status.output_path.clone());
                }
                if title.is_empty() {
                    title = Path::new(&entry.status.filename)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&entry.status.filename)
                        .to_string();
                }
                prefilled_source_url = entry
                    .status
                    .referer
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| Some(entry.status.url.clone()));
                if entry.subtitle_attachments.is_some()
                    || has_sidecar_subtitles(Path::new(&entry.status.output_path))
                {
                    detected_subtitles = true;
                }
            }
        }
        if !detected_subtitles {
            detected_subtitles = media_files
                .iter()
                .any(|p| has_sidecar_subtitles(Path::new(p)));
        }

        if req.content_kind == PublishContentKind::Video && media_files.is_empty() {
            return MessageBody::Error {
                code: "missing_media_files".into(),
                message: "video Publish Task requires at least one local media file".into(),
            };
        }

        // Validate all targets upfront before persisting anything.
        let mut resolved_targets = Vec::with_capacity(req.targets.len());
        for target in &req.targets {
            let Ok(Some(acc)) = self.store.get_publish_account(&target.account_id) else {
                return MessageBody::Error {
                    code: "account_not_found".into(),
                    message: format!("unknown Publish Account '{}'", target.account_id),
                };
            };
            if acc.platform != target.platform {
                return MessageBody::Error {
                    code: "adapter_platform_mismatch".into(),
                    message: format!(
                        "account '{}' belongs to '{}' instead of '{}'",
                        acc.id,
                        acc.platform.as_str(),
                        target.platform.as_str()
                    ),
                };
            }
            resolved_targets.push((target.clone(), acc));
        }

        let now = unix_now();
        let total_bytes: Option<u64> = if req.content_kind == PublishContentKind::Video {
            let sum: u64 = media_files
                .iter()
                .filter_map(|p| std::fs::metadata(p).ok().map(|m| m.len()))
                .sum();
            (sum > 0).then_some(sum)
        } else {
            None
        };

        let mut created_tasks = Vec::with_capacity(resolved_targets.len());
        for (target, acc) in resolved_targets {
            let mut meta = target
                .metadata
                .unwrap_or_else(|| req.default_metadata.clone());
            meta.has_subtitle_notice = meta.has_subtitle_notice || detected_subtitles;
            if target.platform == PublishPlatform::Bilibili {
                if let Some(ref mut bili) = meta.bilibili {
                    if bili.copyright == 2 && bili.source_url.as_deref().unwrap_or("").trim().is_empty() {
                        bili.source_url = prefilled_source_url.clone();
                    }
                }
            }

            let adapter_kind = self
                .resolve_publish_adapter_kind(
                    target.platform,
                    req.content_kind,
                    target.adapter_override,
                )
                .await;
            let initial_status = if !req.confirm_start {
                PublishTaskStatus::Draft
            } else if adapter_kind == PublishAdapterKind::DouyinManualHandoff {
                PublishTaskStatus::PendingManual
            } else {
                PublishTaskStatus::Queued
            };

            let task = PublishTaskDto {
                id: format!("pub_{}", Uuid::new_v4().simple()),
                platform: target.platform,
                account_id: acc.id.clone(),
                account_alias: acc.alias.clone(),
                adapter_kind,
                content_kind: req.content_kind,
                source_task_id: req.source_task_id.clone(),
                media_files: media_files.clone(),
                cover_path: req.cover_path.clone(),
                title: if title.is_empty() {
                    "未命名稿件".into()
                } else {
                    title.clone()
                },
                metadata: meta,
                status: initial_status,
                progress_percent: 0,
                uploaded_bytes: 0,
                total_bytes,
                remote_id: None,
                remote_url: None,
                error_message: None,
                logs_tail: String::new(),
                created_at: now,
                updated_at: now,
                published_at: None,
            };

            if let Err(e) = self.store.upsert_publish_task(&task) {
                return MessageBody::Error {
                    code: "publish_task_save_failed".into(),
                    message: e.to_string(),
                };
            }
            self.broadcast_publish_task(&task);
            created_tasks.push(task);
        }

        if req.confirm_start {
            for task in &created_tasks {
                self.dispatch_publish_task_execution(task.clone()).await;
            }
        }

        MessageBody::PublishTasksList {
            tasks: created_tasks,
        }
    }

    pub(crate) async fn dispatch_publish_task_execution(&self, task: PublishTaskDto) {
        match task.adapter_kind {
            PublishAdapterKind::Biliup | PublishAdapterKind::BilibiliCli => {
                let cancel = Arc::new(AtomicBool::new(false));
                self.publish_state
                    .active_task_cancels
                    .lock()
                    .unwrap()
                    .insert(task.id.clone(), cancel.clone());
                let mgr = self.clone();
                tokio::spawn(async move {
                    mgr.run_bilibili_publish_task(task, cancel).await;
                });
            }
            PublishAdapterKind::DouyinManualHandoff => {
                self.execute_douyin_manual_handoff(task).await;
            }
            PublishAdapterKind::DouyinOpenCli => {
                let cancel = Arc::new(AtomicBool::new(false));
                self.publish_state
                    .active_task_cancels
                    .lock()
                    .unwrap()
                    .insert(task.id.clone(), cancel.clone());
                let mgr = self.clone();
                tokio::spawn(async move {
                    mgr.run_douyin_direct_upload_task(task, cancel).await;
                });
            }
        }
    }

    pub(crate) async fn handle_cancel_publish_task(&self, publish_task_id: &str) -> MessageBody {
        if let Some(flag) = self
            .publish_state
            .active_task_cancels
            .lock()
            .unwrap()
            .get(publish_task_id)
        {
            flag.store(true, Ordering::SeqCst);
        }
        let Ok(Some(mut task)) = self.store.get_publish_task(publish_task_id) else {
            return MessageBody::Error {
                code: "publish_task_not_found".into(),
                message: format!("unknown Publish Task '{publish_task_id}'"),
            };
        };
        if matches!(
            task.status,
            PublishTaskStatus::Draft
                | PublishTaskStatus::Queued
                | PublishTaskStatus::Uploading
                | PublishTaskStatus::PendingManual
        ) {
            task.status = PublishTaskStatus::Failed;
            task.error_message = Some("cancelled by user".into());
            task.updated_at = unix_now();
            let _ = self.store.upsert_publish_task(&task);
            self.broadcast_publish_task(&task);
        }
        MessageBody::PublishTaskUpdate { task }
    }

    pub(crate) async fn handle_retry_publish_task(&self, publish_task_id: &str) -> MessageBody {
        let Ok(Some(mut task)) = self.store.get_publish_task(publish_task_id) else {
            return MessageBody::Error {
                code: "publish_task_not_found".into(),
                message: format!("unknown Publish Task '{publish_task_id}'"),
            };
        };
        let adapter_kind = self
            .resolve_publish_adapter_kind(task.platform, task.content_kind, None)
            .await;
        task.adapter_kind = adapter_kind;
        task.status = if adapter_kind == PublishAdapterKind::DouyinManualHandoff {
            PublishTaskStatus::PendingManual
        } else {
            PublishTaskStatus::Queued
        };
        task.progress_percent = 0;
        task.error_message = None;
        task.updated_at = unix_now();
        let _ = self.store.upsert_publish_task(&task);
        self.broadcast_publish_task(&task);
        self.dispatch_publish_task_execution(task.clone()).await;
        MessageBody::PublishTaskUpdate { task }
    }

    pub(crate) fn handle_delete_publish_task(&self, publish_task_id: &str) -> MessageBody {
        if let Some(flag) = self
            .publish_state
            .active_task_cancels
            .lock()
            .unwrap()
            .remove(publish_task_id)
        {
            flag.store(true, Ordering::SeqCst);
        }
        let ok = self
            .store
            .delete_publish_task(publish_task_id)
            .unwrap_or(false);
        MessageBody::Ack {
            ok,
            message: Some(if ok {
                "publish task deleted".into()
            } else {
                "publish task not found".into()
            }),
        }
    }

    pub(crate) async fn handle_set_task_publish_draft_on_complete(
        &self,
        task_id: &str,
        enabled: bool,
    ) -> MessageBody {
        let updated = {
            let mut guard = self.tasks.write().await;
            guard.get_mut(task_id).map(|entry| {
                entry.open_publish_draft_on_complete = enabled;
                entry_to_stored_task(entry)
            })
        };
        if let Some(stored) = updated {
            let _ = self.store.upsert_task(&stored);
            MessageBody::Ack {
                ok: true,
                message: Some("publish draft prompt preference updated".into()),
            }
        } else {
            MessageBody::Error {
                code: "task_not_found".into(),
                message: format!("task '{task_id}' not found"),
            }
        }
    }

    pub(crate) async fn maybe_broadcast_publish_draft_prompt(
        &self,
        task_id: &str,
        output_path: &Path,
    ) {
        let info = {
            let guard = self.tasks.read().await;
            guard.get(task_id).and_then(|entry| {
                if !entry.open_publish_draft_on_complete {
                    return None;
                }
                let has_sub = entry.subtitle_attachments.is_some()
                    || has_sidecar_subtitles(output_path);
                let suggested_title = output_path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&entry.status.filename)
                    .to_string();
                let source_url = entry
                    .status
                    .referer
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| Some(entry.status.url.clone()));
                Some(PublishDraftPromptEvent {
                    source_task_id: task_id.to_string(),
                    video_path: output_path.display().to_string(),
                    suggested_title,
                    source_url,
                    has_companion_subtitles: has_sub,
                    subtitle_lossless_notice: has_sub
                        .then(|| SUBTITLE_LOSSLESS_NOTICE.to_string()),
                })
            })
        };

        if let Some(ev) = info {
            let _ = self.events_tx.send(Envelope::request(
                self.next_seq(),
                MessageBody::PublishDraftPrompt(ev),
            ));
        }
    }

    pub(crate) async fn resolve_publish_adapter_kind(
        &self,
        platform: PublishPlatform,
        content_kind: PublishContentKind,
        override_kind: Option<PublishAdapterKind>,
    ) -> PublishAdapterKind {
        if let Some(ov) = override_kind {
            return ov;
        }
        match (platform, content_kind) {
            (PublishPlatform::Bilibili, PublishContentKind::TextDynamic) => {
                PublishAdapterKind::BilibiliCli
            }
            (PublishPlatform::Bilibili, PublishContentKind::Video) => PublishAdapterKind::Biliup,
            (PublishPlatform::Douyin, _) => {
                if self.is_douyin_direct_upload_available().await {
                    PublishAdapterKind::DouyinOpenCli
                } else {
                    PublishAdapterKind::DouyinManualHandoff
                }
            }
        }
    }
}

pub(crate) fn has_sidecar_subtitles(video_path: &Path) -> bool {
    let Some(parent) = video_path.parent() else {
        return false;
    };
    let Some(stem) = video_path.file_stem().and_then(|s| s.to_str()) else {
        return false;
    };
    let prefix = format!("{stem}.");
    let Ok(entries) = std::fs::read_dir(parent) else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with(&prefix) {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".srt")
            || lower.ends_with(".vtt")
            || lower.ends_with(".ass")
            || lower.ends_with(".ssa")
        {
            return true;
        }
    }
    false
}
