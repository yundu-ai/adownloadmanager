use adm_core::{
    ConflictPolicy as CoreConflictPolicy, DownloadControl, DownloadRequest, ProgressEvent,
    SegmentState,
};
use adm_ipc::{ConflictPolicy, Envelope, MessageBody, SegmentDto, TaskTraceEventDto, TaskTracePayload};
use adm_store::unix_now;
use std::collections::HashMap;
use std::path::PathBuf;
use tokio::sync::broadcast;
use tracing::info;

use crate::manager::post_process::CompletedTaskHook;
use crate::manager::queue::is_active_status;
use crate::manager::retry::is_retryable_adm_error;
use crate::manager::task_ops::entry_to_stored_task;
use crate::manager::DownloadManager;

pub(crate) fn to_core_conflict_policy(policy: ConflictPolicy) -> CoreConflictPolicy {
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
        proxy_override: Option<String>,
        max_connections: usize,
        speed_limit_bps: Option<u64>,
        conflict_policy: ConflictPolicy,
        allow_probe_filename_override: bool,
        control: DownloadControl,
        launch_id: u64,
    ) {
        if self.is_plugin_managed_transfer(&url, &headers) {
            let cancel_flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            self.launch_media_worker(
                task_id,
                url,
                output_path,
                headers,
                proxy_override,
                adm_media::RemuxBackend::Auto,
                None,
                cancel_flag,
                control,
                launch_id,
            );
            return;
        }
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
        req.proxy_override = proxy_override;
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
                            stolen_from: s.stolen_from,
                            worker_id: s.worker_id,
                        }
                    })
                    .collect();

                let mut should_emit = false;
                let mut trace_payload: Option<TaskTracePayload> = None;
                let ts_unix_ms = unix_now().saturating_mul(1000);
                if let Some(entry) = mgr.tasks.write().await.get_mut(&tid_prog) {
                    if entry.launch_id == launch_id && is_active_status(&entry.status.status) {
                        entry.status.downloaded_bytes = ev.downloaded_bytes;
                        entry.status.total_bytes = ev.total_bytes;
                        entry.status.speed_bps = ev.speed_bps;
                        entry.status.active_workers = ev.active_workers;
                        entry.status.total_splits = ev.total_splits;
                        entry.status.segments = segs.clone();

                        let proto_changed = ev.protocol_label.is_some()
                            && entry.status.protocol_label != ev.protocol_label;
                        let probe_changed = ev.probe_summary.is_some()
                            && entry.status.probe_summary != ev.probe_summary;
                        if let Some(ref proto) = ev.protocol_label {
                            entry.status.protocol_label = Some(proto.clone());
                        }
                        if let Some(ref probe) = ev.probe_summary {
                            entry.status.probe_summary = Some(probe.clone());
                        }
                        let new_entries: Vec<TaskTraceEventDto> = ev
                            .trace_events
                            .iter()
                            .map(|line| TaskTraceEventDto {
                                ts_unix_ms,
                                line: line.clone(),
                            })
                            .collect();
                        if !new_entries.is_empty() {
                            entry.status.trace_logs.extend(new_entries.clone());
                            if entry.status.trace_logs.len() > 64 {
                                let drain = entry.status.trace_logs.len() - 64;
                                entry.status.trace_logs.drain(0..drain);
                            }
                        }
                        if proto_changed || probe_changed || !new_entries.is_empty() {
                            trace_payload = Some(TaskTracePayload {
                                task_id: tid_prog.clone(),
                                protocol_label: ev.protocol_label.clone(),
                                probe_summary: ev.probe_summary.clone(),
                                entries: new_entries,
                            });
                        }
                        should_emit = true;
                    }
                }
                if !should_emit {
                    break;
                }
                if let Some(payload) = trace_payload {
                    let _ = mgr.events_tx.send(Envelope::request(
                        mgr.next_seq(),
                        MessageBody::TaskTrace(payload),
                    ));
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
                        is_live_recording: false,
                        recorded_duration_secs: 0,
                        segments: segs,
                    },
                ));
            }
        });

        let mgr = self.clone();
        let tid = task_id;
        tokio::spawn(async move {
            let engine = mgr.current_engine().await;
            let cfg = mgr.settings().await;
            req.temp_dir = crate::manager::temp_paths::configured_temp_dir(&cfg.temp_download_dir);
            req.ftp_mode = adm_core::FtpDataMode::from_setting_str(&cfg.ftp_data_mode);
            req.ignore_server_mtime_on_resume = cfg.ignore_server_mtime_on_resume;
            req.set_file_mtime_from_server = cfg.set_file_mtime_from_server;
            if req.auth.is_none() && !skip_site_login {
                req.auth = mgr.resolve_site_auth(&req.url).await;
            }
            let res = engine.download(req, control.clone(), Some(prog_tx)).await;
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
                    let st = if control.is_quota_cancelled() {
                        "quota_paused".to_string()
                    } else {
                        "paused".to_string()
                    };
                    (st, None, false, None, None, None)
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
            let mut total = total;
            let mut sub_note: Option<String> = None;
            if final_status == "completed" {
                if let Some(ref final_path) = resolved_path {
                    let outcome = mgr
                        .maybe_apply_companion_subtitles(&tid, launch_id, final_path)
                        .await;
                    if let Some(updated_bytes) = outcome.updated_video_bytes {
                        total = Some(updated_bytes);
                    }
                    sub_note = outcome.note;
                }
            }
            let mut pump_queue_id: Option<String> = None;
            let mut broadcast_dto = None;
            let mut completed_hook: Option<CompletedTaskHook> = None;
            let mut stored_to_persist = None;
            {
                if let Some(entry) = mgr.tasks.write().await.get_mut(&tid) {
                    if entry.launch_id == launch_id {
                        entry.launch_id = 0;
                        if final_status == "quota_paused" {
                            let live = entry.live_bytes.load(std::sync::atomic::Ordering::Relaxed);
                            if live > entry.status.downloaded_bytes {
                                entry.status.downloaded_bytes = match entry.status.total_bytes {
                                    Some(tot) => live.min(tot),
                                    None => live,
                                };
                            }
                        }
                        entry.status.status = final_status.clone();
                        entry.status.active_workers = 0;
                        entry.status.speed_bps = 0;
                        entry.status.last_attempt_at = Some(unix_now());
                        entry.next_retry_at = None;
                        entry.control = None;
                        if let Some(note) = sub_note {
                            entry.status.post_process_result = Some(note);
                        }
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
            if final_status == "completed" || final_status == "skipped" {
                mgr.on_task_terminal_for_mirror(&tid).await;
            }
            if let Some(st) = broadcast_dto {
                mgr.broadcast_task_progress(&st);
                if st.status == "quota_paused" {
                    mgr.broadcast_quota_status().await;
                }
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
}
