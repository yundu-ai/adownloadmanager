use adm_core::DownloadControl;
use adm_ipc::{
    Envelope, MediaSelectionDto, MessageBody, SegmentDto, TaskCompletionAction, TaskTraceEventDto,
    TaskTracePayload,
};
use adm_media::{MediaDownloadOptions, MediaProgressEvent, RemuxBackend};
use adm_store::unix_now;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::broadcast;
use tracing::info;

use crate::manager::post_process::CompletedTaskHook;
use crate::manager::queue::is_active_status;
use crate::manager::retry::is_retryable_media_error;
use crate::manager::task_ops::entry_to_stored_task;
use crate::manager::temp_paths::configured_temp_dir;
use crate::manager::workers::to_core_conflict_policy;
use crate::manager::execution::ytdlp_worker::run_ytdlp_media_download;
use crate::manager::DownloadManager;

#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct LiveRecordingOverrides {
    pub max_duration_secs: Option<u64>,
    pub max_bytes: Option<u64>,
    pub poll_interval_ms: Option<u64>,
}

impl DownloadManager {
    /// Override Live Recording safety caps and/or poll interval (primarily for deterministic tests).
    pub fn set_live_recording_overrides(
        &self,
        max_duration_secs: Option<u64>,
        max_bytes: Option<u64>,
        poll_interval_ms: Option<u64>,
    ) {
        let mut guard = self.live_overrides.lock().unwrap();
        guard.max_duration_secs = max_duration_secs;
        guard.max_bytes = max_bytes;
        guard.poll_interval_ms = poll_interval_ms;
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn launch_media_worker(
        &self,
        task_id: String,
        manifest_url: String,
        output_path: PathBuf,
        headers: HashMap<String, String>,
        proxy_override: Option<String>,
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
        let ctrl_p = control.clone();
        let prog_handle = tokio::spawn(async move {
            let mut last_stage = String::new();
            while let Ok(ev) = prog_rx.recv().await {
                if cancel_p.load(Ordering::SeqCst) || ctrl_p.is_cancelled() {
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
                            stolen_from: None,
                            worker_id: None,
                        }
                    })
                    .collect();

                let mut trace_payload: Option<TaskTracePayload> = None;
                let snapshot = {
                    let mut guard = mgr_p.tasks.write().await;
                    let Some(entry) = guard.get_mut(&tid_p) else {
                        break;
                    };
                    if entry.launch_id != launch_id || !is_active_status(&entry.status.status) {
                        break;
                    }
                    entry.status.downloaded_bytes = ev.downloaded_bytes;
                    entry.status.speed_bps = ev.speed_bps;
                    entry.status.active_workers = ev.active_workers;
                    entry.status.total_splits = ev.downloaded_segments as u64;
                    entry.status.status = ev.stage.clone();
                    entry.status.is_live_recording = ev.is_live_recording;
                    entry.status.recorded_duration_secs = ev.recorded_duration_secs;
                    entry.status.segments = segs.clone();

                    if entry.status.protocol_label.is_none() {
                        let lower_url = entry.status.url.to_ascii_lowercase();
                        let proto = if lower_url.contains(".mpd") {
                            "DASH fMP4"
                        } else if lower_url.contains(".m3u8") {
                            "HLS · ts_to_mp4"
                        } else {
                            "Media Stream"
                        };
                        entry.status.protocol_label = Some(proto.to_string());
                    }
                    // Segment counts change on every tick. Log only phase transitions so the
                    // activity feed stays readable instead of filling with duplicate progress.
                    let trace_phase = if ev.stage.starts_with("downloading (") {
                        "downloading"
                    } else {
                        ev.stage.as_str()
                    };
                    if trace_phase != last_stage {
                        last_stage = trace_phase.to_string();
                        let line = format!(
                            "media  stage={} ({}/{} segments)",
                            trace_phase, ev.downloaded_segments, ev.total_segments
                        );
                        let event = TaskTraceEventDto {
                            ts_unix_ms: unix_now().saturating_mul(1000),
                            line,
                        };
                        entry.status.trace_logs.push(event.clone());
                        if entry.status.trace_logs.len() > 64 {
                            let drain = entry.status.trace_logs.len() - 64;
                            entry.status.trace_logs.drain(0..drain);
                        }
                        trace_payload = Some(TaskTracePayload {
                            task_id: tid_p.clone(),
                            protocol_label: entry.status.protocol_label.clone(),
                            probe_summary: entry.status.probe_summary.clone(),
                            entries: vec![event],
                        });
                    }
                    if let Some(hint) = ev.total_bytes_hint {
                        entry.status.total_bytes = Some(hint.max(ev.downloaded_bytes));
                    } else if !ev.is_live_recording
                        && ev.total_segments > 0
                        && ev.downloaded_segments >= 8
                        && ev.completed_segment_bytes > 0
                    {
                        let avg_per_seg =
                            ev.completed_segment_bytes as f64 / ev.downloaded_segments as f64;
                        let est = (avg_per_seg * ev.total_segments as f64) as u64;
                        entry.status.total_bytes = Some(est.max(ev.downloaded_bytes));
                    } else {
                        entry.status.total_bytes = None;
                    }
                    entry.status.clone()
                };

                if snapshot.is_live_recording {
                    let _ = mgr_p.store.update_live_recording_progress(
                        &tid_p,
                        snapshot.downloaded_bytes,
                        snapshot.total_splits,
                        &snapshot.status,
                        snapshot.is_live_recording,
                        snapshot.recorded_duration_secs,
                    );
                }
                if let Some(payload) = trace_payload {
                    let _ = mgr_p.events_tx.send(Envelope::request(
                        mgr_p.next_seq(),
                        MessageBody::TaskTrace(payload),
                    ));
                }
                let _ = mgr_p.events_tx.send(Envelope::request(
                    mgr_p.next_seq(),
                    MessageBody::TaskProgress {
                        task_id: snapshot.task_id,
                        url: snapshot.url,
                        filename: snapshot.filename,
                        output_path: snapshot.output_path,
                        downloaded_bytes: snapshot.downloaded_bytes,
                        total_bytes: snapshot.total_bytes,
                        speed_bps: snapshot.speed_bps,
                        active_workers: snapshot.active_workers,
                        total_splits: snapshot.total_splits,
                        status: snapshot.status,
                        is_live_recording: snapshot.is_live_recording,
                        recorded_duration_secs: snapshot.recorded_duration_secs,
                        segments: segs,
                    },
                ));
            }
        });

        let mgr = self.clone();
        let tid_main = task_id.clone();
        let main_handle = tokio::spawn(async move {
            let media = mgr
                .media_downloader_for_override(proxy_override.as_deref())
                .await;
            let cfg = mgr.settings().await;
            let conflict_policy = to_core_conflict_policy(cfg.conflict_policy);
            let ffmpeg_path = {
                let p = cfg.ffmpeg_path.trim();
                (!p.is_empty()).then(|| PathBuf::from(p))
            };
            let plugin_executor = mgr.probe_transfer_executor(&manifest_url, &headers);
            let res = if let Some((plugin_id, probe)) = plugin_executor {
                let audio_only = selection.as_ref().is_some_and(|s| s.audio_only);
                if probe.mode.as_deref() == Some("ytdlp") {
                    run_ytdlp_media_download(
                        &mgr,
                        manifest_url,
                        output_path,
                        headers,
                        proxy_override,
                        ffmpeg_path,
                        audio_only,
                        cancel_flag.clone(),
                        prog_tx,
                    )
                    .await
                } else {
                    mgr.run_sidecar_media_download(
                        plugin_id,
                        tid_main.clone(),
                        manifest_url,
                        output_path,
                        headers,
                        proxy_override,
                        audio_only,
                        cancel_flag.clone(),
                        prog_tx,
                    )
                    .await
                }
            } else {
                let concurrency = mgr
                    .resolve_effective_connections(&manifest_url, None)
                    .await
                    .clamp(1, 32);
                let ov = *mgr.live_overrides.lock().unwrap();
                let mut opts = MediaDownloadOptions::simple(manifest_url, output_path);
                opts.concurrency = concurrency;
                opts.remux_backend = backend;
                opts.headers = headers;
                opts.conflict_policy = conflict_policy;
                opts.ffmpeg_path = ffmpeg_path;
                opts.temp_dir = configured_temp_dir(&cfg.temp_download_dir);
                opts.live_max_duration_secs = ov
                    .max_duration_secs
                    .unwrap_or_else(|| cfg.live_recording_max_hours.saturating_mul(3600));
                opts.live_max_bytes = ov
                    .max_bytes
                    .unwrap_or_else(|| cfg.live_recording_max_gb.saturating_mul(1024 * 1024 * 1024));
                opts.live_poll_interval_override_ms = ov.poll_interval_ms;
                if let Some(sel) = selection {
                    opts.selected_video_id = sel.video_id;
                    opts.selected_audio_id = sel.audio_id;
                    opts.selected_subtitle_id = sel.subtitle_id;
                    opts.audio_only = sel.audio_only;
                    opts.paired_audio_url = sel.audio_url;
                    opts.paired_audio_headers = sel.audio_headers;
                }
                opts.global_limiter = control.global_limiter().cloned();
                opts.task_limiter = Some(control.task_limiter().clone());
                media
                    .download_with_control(opts, Some(control.clone()), Some(prog_tx))
                    .await
            };
            let (status, bytes, resolved_path, live_meta) = match res {
                Ok(s) => {
                    info!(
                        task_id = %tid_main,
                        protocol = %s.protocol,
                        backend = %s.remux_backend,
                        bytes = s.output_bytes,
                        is_live = s.is_live_recording,
                        duration_secs = s.recorded_duration_secs,
                        "media download completed"
                    );
                    let st = if s.skipped {
                        "skipped".to_string()
                    } else {
                        format!("completed ({}/{})", s.protocol, s.remux_backend)
                    };
                    (
                        st,
                        Some(s.output_bytes),
                        Some(s.output_path),
                        Some((s.is_live_recording, s.recorded_duration_secs)),
                    )
                }
                Err(_) if cancel_flag.load(Ordering::SeqCst) || control.is_cancelled() => {
                    let st = if control.is_quota_cancelled() {
                        "quota_paused".to_string()
                    } else {
                        "paused".to_string()
                    };
                    (st, None, None, None)
                }
                Err(e) => {
                    let retryable = is_retryable_media_error(&e);
                    mgr.handle_download_failure(&tid_main, launch_id, e.to_string(), retryable)
                        .await;
                    return;
                }
            };
            let mut bytes = bytes;
            let mut sub_note: Option<String> = None;
            if status.starts_with("completed") {
                if let Some(ref final_path) = resolved_path {
                    let outcome = mgr
                        .maybe_apply_companion_subtitles(&tid_main, launch_id, final_path)
                        .await;
                    if let Some(updated_bytes) = outcome.updated_video_bytes {
                        bytes = Some(updated_bytes);
                    }
                    sub_note = outcome.note;
                }
            }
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
                        if let Some(note) = sub_note {
                            entry.status.post_process_result = Some(note);
                        }
                        if let Some((is_live, rec_secs)) = live_meta {
                            entry.status.is_live_recording = is_live;
                            entry.status.recorded_duration_secs = rec_secs;
                        }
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
