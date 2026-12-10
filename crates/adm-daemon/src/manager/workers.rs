use adm_core::{
    ConflictPolicy as CoreConflictPolicy, DownloadControl, DownloadRequest, ProgressEvent,
    SegmentState,
};
use adm_ipc::{
    ConflictPolicy, Envelope, MediaSelectionDto, MessageBody, SegmentDto, TaskCompletionAction,
};
use adm_media::{MediaDownloadOptions, MediaProgressEvent, RemuxBackend};
use adm_store::unix_now;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::broadcast;
use tracing::info;

use super::post_process::CompletedTaskHook;
use super::queue::is_active_status;
use super::retry::{is_retryable_adm_error, is_retryable_media_error};
use super::task_ops::entry_to_stored_task;
use super::DownloadManager;

fn to_core_conflict_policy(policy: ConflictPolicy) -> CoreConflictPolicy {
    match policy {
        ConflictPolicy::AutoRename => CoreConflictPolicy::AutoRename,
        ConflictPolicy::Overwrite => CoreConflictPolicy::Overwrite,
        ConflictPolicy::Skip => CoreConflictPolicy::Skip,
        ConflictPolicy::Ask => CoreConflictPolicy::Ask,
    }
}

impl DownloadManager {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn launch_file_worker(
        &self,
        task_id: String,
        url: String,
        filename: String,
        output_path: PathBuf,
        headers: HashMap<String, String>,
        method: String,
        post_body_b64: Option<String>,
        max_connections: usize,
        speed_limit_bps: Option<u64>,
        conflict_policy: ConflictPolicy,
        allow_probe_filename_override: bool,
        control: DownloadControl,
        launch_id: u64,
    ) {
        let output_path_str = output_path.display().to_string();
        let mut req = DownloadRequest::new(url.clone(), output_path);
        let skip_site_login = headers
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("x-adm-skip-site-login"));
        req.headers = headers
            .into_iter()
            .filter(|(k, _)| !k.eq_ignore_ascii_case("x-adm-skip-site-login"))
            .collect();
        req.method = method;
        req.body = post_body_b64
            .as_deref()
            .and_then(adm_core::auth::crypto::base64_decode);
        req.max_connections = max_connections;
        req.speed_limit_bps = speed_limit_bps;
        req.conflict_policy = to_core_conflict_policy(conflict_policy);
        req.allow_probe_filename_override = allow_probe_filename_override;

        let (prog_tx, mut prog_rx) = broadcast::channel::<ProgressEvent>(64);
        let mgr = self.clone();
        let tid_prog = task_id.clone();
        let url_prog = url.clone();
        let fname_prog = filename.clone();
        let out_prog = output_path_str;
        tokio::spawn(async move {
            while let Ok(ev) = prog_rx.recv().await {
                let segs: Vec<SegmentDto> = ev
                    .segments
                    .iter()
                    .map(|s| {
                        let downloaded = s.downloaded();
                        let speed = ev.segment_speeds.get(&s.id).copied().unwrap_or(0);
                        let (state, detail_state) = match s.state {
                            SegmentState::Pending => ("pending", "pending"),
                            SegmentState::Active => {
                                if downloaded == 0 && speed == 0 {
                                    ("active", "connecting")
                                } else {
                                    ("active", "receiving")
                                }
                            }
                            SegmentState::Completed => ("completed", "completed"),
                        };
                        SegmentDto {
                            id: s.id,
                            start: s.start,
                            current: s.current,
                            end: s.end,
                            state: state.into(),
                            detail_state: detail_state.into(),
                            downloaded_bytes: downloaded,
                            speed_bps: speed,
                        }
                    })
                    .collect();

                let mut should_emit = false;
                if let Some(entry) = mgr.tasks.write().await.get_mut(&tid_prog) {
                    if entry.launch_id == launch_id && is_active_status(&entry.status.status) {
                        entry.status.downloaded_bytes = ev.downloaded_bytes;
                        entry.status.total_bytes = ev.total_bytes;
                        entry.status.speed_bps = ev.speed_bps;
                        entry.status.active_workers = ev.active_workers;
                        entry.status.total_splits = ev.total_splits;
                        entry.status.segments = segs.clone();
                        should_emit = true;
                    }
                }
                if !should_emit {
                    break;
                }
                let _ = mgr.store.update_progress(
                    &tid_prog,
                    ev.downloaded_bytes,
                    ev.total_bytes,
                    ev.total_splits,
                    "downloading",
                );
                let _ = mgr.events_tx.send(Envelope::request(
                    mgr.next_seq(),
                    MessageBody::TaskProgress {
                        task_id: tid_prog.clone(),
                        url: url_prog.clone(),
                        filename: fname_prog.clone(),
                        output_path: out_prog.clone(),
                        downloaded_bytes: ev.downloaded_bytes,
                        total_bytes: ev.total_bytes,
                        speed_bps: ev.speed_bps,
                        active_workers: ev.active_workers,
                        total_splits: ev.total_splits,
                        status: "downloading".into(),
                        segments: segs,
                    },
                ));
            }
        });

        let mgr = self.clone();
        let tid = task_id;
        tokio::spawn(async move {
            let engine = mgr.current_engine().await;
            if req.auth.is_none() && !skip_site_login {
                req.auth = mgr.resolve_site_auth(&req.url).await;
            }
            let res = engine.download(req, control, Some(prog_tx)).await;
            let (final_status, total, skipped, resolved_path, etag, last_mod) = match res {
                Ok(summary) => {
                    let st = if summary.skipped {
                        info!(task_id = %tid, path = %summary.output_path.display(), "download skipped due to existing target");
                        "skipped".to_string()
                    } else {
                        info!(task_id = %tid, path = %summary.output_path.display(), bytes = summary.total_bytes, splits = summary.total_splits, "download completed");
                        "completed".to_string()
                    };
                    (
                        st,
                        Some(summary.total_bytes),
                        summary.skipped,
                        Some(summary.output_path),
                        summary.etag,
                        summary.last_modified,
                    )
                }
                Err(adm_core::AdmError::Cancelled) => {
                    ("paused".to_string(), None, false, None, None, None)
                }
                Err(adm_core::AdmError::FileConflict { target, .. }) => {
                    info!(task_id = %tid, target = %target.display(), "download awaiting conflict resolution");
                    ("conflict".to_string(), None, false, Some(target), None, None)
                }
                Err(e) => {
                    let retryable = is_retryable_adm_error(&e);
                    mgr.handle_download_failure(&tid, launch_id, e.to_string(), retryable)
                        .await;
                    return;
                }
            };
            let mut pump_queue_id: Option<String> = None;
            let mut broadcast_dto = None;
            let mut completed_hook: Option<CompletedTaskHook> = None;
            let mut stored_to_persist = None;
            {
                if let Some(entry) = mgr.tasks.write().await.get_mut(&tid) {
                    if entry.launch_id == launch_id {
                        entry.launch_id = 0;
                        entry.status.status = final_status.clone();
                        entry.status.active_workers = 0;
                        entry.status.speed_bps = 0;
                        entry.status.last_attempt_at = Some(unix_now());
                        entry.next_retry_at = None;
                        entry.control = None;
                        if let Some(t) = total {
                            if skipped {
                                entry.status.downloaded_bytes = 0;
                            } else {
                                entry.status.total_bytes = Some(t);
                                entry.status.downloaded_bytes = t;
                            }
                        }
                        if etag.is_some() {
                            entry.server_etag = etag;
                        }
                        if last_mod.is_some() {
                            entry.server_last_modified = last_mod;
                        }
                        if let Some(final_path) = resolved_path {
                            entry.status.output_path = final_path.display().to_string();
                            if let Some(name) = final_path.file_name().and_then(|n| n.to_str()) {
                                entry.status.filename = name.to_string();
                                entry.explicit_filename = true;
                            }
                        }
                        if final_status == "completed" {
                            completed_hook = Some(CompletedTaskHook {
                                task_id: tid.clone(),
                                filename: entry.status.filename.clone(),
                                category: entry.status.category.clone(),
                                output_path: PathBuf::from(&entry.status.output_path),
                                completion_action: entry.status.completion_action,
                                expected_checksum: entry.status.expected_checksum.clone(),
                            });
                        }
                        stored_to_persist = Some(entry_to_stored_task(entry));
                        pump_queue_id = Some(entry.status.queue_id.clone());
                        broadcast_dto = Some(entry.status.clone());
                    }
                }
            }
            if let Some(stored) = stored_to_persist {
                let _ = mgr.store.upsert_task(&stored);
            }
            if let Some(st) = broadcast_dto {
                mgr.broadcast_task_progress(&st);
            }
            if let Some(qid) = pump_queue_id {
                mgr.pump_queue(&qid).await;
                if completed_hook.is_some() {
                    mgr.check_queue_completion_action(&qid).await;
                }
            }
            if let Some(hook) = completed_hook {
                let hook_mgr = mgr.clone();
                tokio::spawn(async move {
                    hook_mgr.handle_task_completed_hooks(hook).await;
                });
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn launch_media_worker(
        &self,
        task_id: String,
        manifest_url: String,
        output_path: PathBuf,
        headers: HashMap<String, String>,
        backend: RemuxBackend,
        selection: Option<MediaSelectionDto>,
        cancel_flag: Arc<AtomicBool>,
        control: DownloadControl,
        launch_id: u64,
    ) {
        let (prog_tx, mut prog_rx) = broadcast::channel::<MediaProgressEvent>(64);
        let mgr_p = self.clone();
        let tid_p = task_id.clone();
        let cancel_p = cancel_flag.clone();
        let prog_handle = tokio::spawn(async move {
            while let Ok(ev) = prog_rx.recv().await {
                if cancel_p.load(Ordering::SeqCst) {
                    break;
                }
                let segs: Vec<SegmentDto> = ev
                    .segment_states
                    .iter()
                    .enumerate()
                    .map(|(idx, &st)| {
                        let s = idx as u64;
                        let (cur, state_str, detail_str) = match st {
                            2 => (s + 1, "completed", "completed"),
                            1 => (s + 1, "active", "receiving"),
                            _ => (s, "pending", "pending"),
                        };
                        SegmentDto {
                            id: s + 1,
                            start: s,
                            current: cur,
                            end: s + 1,
                            state: state_str.into(),
                            detail_state: detail_str.into(),
                            downloaded_bytes: if st == 2 { 1 } else { 0 },
                            speed_bps: 0,
                        }
                    })
                    .collect();

                if let Some(entry) = mgr_p.tasks.write().await.get_mut(&tid_p) {
                    if entry.launch_id != launch_id || !is_active_status(&entry.status.status) {
                        break;
                    }
                    entry.status.downloaded_bytes = ev.downloaded_bytes;
                    entry.status.speed_bps = ev.speed_bps;
                    entry.status.active_workers = ev.active_workers;
                    entry.status.total_splits = ev.downloaded_segments as u64;
                    entry.status.status = ev.stage.clone();
                    entry.status.segments = segs.clone();
                    // Only estimate total bytes from *completed* segments (never inflight multi-worker bytes!),
                    // and wait until at least 8 segments finish so VBR variance stays smooth.
                    if ev.total_segments > 0 && ev.downloaded_segments >= 8 && ev.completed_segment_bytes > 0 {
                        let avg_per_seg = ev.completed_segment_bytes as f64 / ev.downloaded_segments as f64;
                        let est = (avg_per_seg * ev.total_segments as f64) as u64;
                        entry.status.total_bytes = Some(est.max(ev.downloaded_bytes));
                    } else {
                        entry.status.total_bytes = None;
                    }
                    let st = entry.status.clone();
                    let _ = mgr_p.events_tx.send(Envelope::request(
                        mgr_p.next_seq(),
                        MessageBody::TaskProgress {
                            task_id: st.task_id,
                            url: st.url,
                            filename: st.filename,
                            output_path: st.output_path,
                            downloaded_bytes: st.downloaded_bytes,
                            total_bytes: st.total_bytes,
                            speed_bps: st.speed_bps,
                            active_workers: st.active_workers,
                            total_splits: st.total_splits,
                            status: st.status,
                            segments: segs,
                        },
                    ));
                }
            }
        });

        let mgr = self.clone();
        let tid_main = task_id.clone();
        let main_handle = tokio::spawn(async move {
            let media = mgr.current_media().await;
            let cfg = mgr.settings().await;
            let conflict_policy = to_core_conflict_policy(cfg.conflict_policy);
            let ffmpeg_path = {
                let p = cfg.ffmpeg_path.trim();
                (!p.is_empty()).then(|| PathBuf::from(p))
            };
            let concurrency = mgr
                .resolve_effective_connections(&manifest_url, None)
                .await
                .clamp(1, 32);
            let mut opts = MediaDownloadOptions::simple(manifest_url, output_path);
            opts.concurrency = concurrency;
            opts.remux_backend = backend;
            opts.headers = headers;
            opts.conflict_policy = conflict_policy;
            opts.ffmpeg_path = ffmpeg_path;
            if let Some(sel) = selection {
                opts.selected_video_id = sel.video_id;
                opts.selected_audio_id = sel.audio_id;
                opts.selected_subtitle_id = sel.subtitle_id;
                opts.audio_only = sel.audio_only;
            }
            opts.global_limiter = control.global_limiter().cloned();
            opts.task_limiter = Some(control.task_limiter().clone());
            let res = media
                .download_with_progress(opts, Some(cancel_flag.clone()), Some(prog_tx))
                .await;
            let (status, bytes, resolved_path) = match res {
                Ok(s) => {
                    info!(task_id = %tid_main, protocol = %s.protocol, backend = %s.remux_backend, bytes = s.output_bytes, "media download completed");
                    let st = if s.skipped {
                        "skipped".to_string()
                    } else {
                        format!("completed ({}/{})", s.protocol, s.remux_backend)
                    };
                    (st, Some(s.output_bytes), Some(s.output_path))
                }
                Err(_) if cancel_flag.load(Ordering::SeqCst) => ("paused".to_string(), None, None),
                Err(e) => {
                    let retryable = is_retryable_media_error(&e);
                    mgr.handle_download_failure(&tid_main, launch_id, e.to_string(), retryable)
                        .await;
                    return;
                }
            };
            let mut pump_queue_id: Option<String> = None;
            let mut broadcast_dto = None;
            let mut completed_hook: Option<CompletedTaskHook> = None;
            let mut stored_to_persist = None;
            {
                if let Some(entry) = mgr.tasks.write().await.get_mut(&tid_main) {
                    if entry.launch_id == launch_id {
                        entry.launch_id = 0;
                        entry.status.status = status.clone();
                        entry.status.active_workers = 0;
                        entry.status.speed_bps = 0;
                        entry.status.last_attempt_at = Some(unix_now());
                        entry.next_retry_at = None;
                        entry.control = None;
                        entry.media_cancel = None;
                        entry.abort_handles.clear();
                        if let Some(b) = bytes {
                            entry.status.downloaded_bytes = b;
                            entry.status.total_bytes = Some(b);
                        }
                        if let Some(final_path) = resolved_path {
                            entry.status.output_path = final_path.display().to_string();
                            if let Some(name) = final_path.file_name().and_then(|n| n.to_str()) {
                                entry.status.filename = name.to_string();
                            }
                        }
                        if status.starts_with("completed") {
                            completed_hook = Some(CompletedTaskHook {
                                task_id: tid_main.clone(),
                                filename: entry.status.filename.clone(),
                                category: entry.status.category.clone(),
                                output_path: PathBuf::from(&entry.status.output_path),
                                completion_action: entry.status.completion_action,
                                expected_checksum: entry.status.expected_checksum.clone(),
                            });
                        }
                        stored_to_persist = Some(entry_to_stored_task(entry));
                        pump_queue_id = Some(entry.status.queue_id.clone());
                        broadcast_dto = Some(entry.status.clone());
                    }
                }
            }
            if let Some(stored) = stored_to_persist {
                let _ = mgr.store.upsert_task(&stored);
            }
            if let Some(st) = broadcast_dto {
                mgr.broadcast_task_progress(&st);
            }
            if let Some(qid) = pump_queue_id {
                mgr.pump_queue(&qid).await;
                if completed_hook.is_some() {
                    mgr.check_queue_completion_action(&qid).await;
                }
            }
            if let Some(hook) = completed_hook {
                let hook_mgr = mgr.clone();
                tokio::spawn(async move {
                    hook_mgr.handle_task_completed_hooks(hook).await;
                });
            }
        });

        // Register AbortHandles so clicking Stop/Delete aborts both tasks immediately!
        let mgr_reg = self.clone();
        let h1 = prog_handle.abort_handle();
        let h2 = main_handle.abort_handle();
        tokio::spawn(async move {
            if let Some(entry) = mgr_reg.tasks.write().await.get_mut(&task_id) {
                if entry.launch_id != launch_id || !is_active_status(&entry.status.status) {
                    h1.abort();
                    h2.abort();
                } else {
                    entry.abort_handles.push(h1);
                    entry.abort_handles.push(h2);
                }
            }
        });
    }

    pub(crate) async fn run_task_completion_action(
        &self,
        task_id: &str,
        action: TaskCompletionAction,
        output_path: &std::path::Path,
    ) {
        match action {
            TaskCompletionAction::None => {}
            TaskCompletionAction::OpenFile => {
                let _ = self.platform.open_file(output_path);
            }
            TaskCompletionAction::RevealInFolder => {
                let _ = self.platform.reveal_in_folder(output_path);
            }
            TaskCompletionAction::ExitApp => {
                self.trigger_power_action_countdown(
                    format!("task:{task_id}"),
                    adm_ipc::QueueCompletionAction::ExitApp,
                )
                .await;
            }
            TaskCompletionAction::Sleep => {
                self.trigger_power_action_countdown(
                    format!("task:{task_id}"),
                    adm_ipc::QueueCompletionAction::Sleep,
                )
                .await;
            }
            TaskCompletionAction::Shutdown => {
                self.trigger_power_action_countdown(
                    format!("task:{task_id}"),
                    adm_ipc::QueueCompletionAction::Shutdown,
                )
                .await;
            }
        }
    }
}
