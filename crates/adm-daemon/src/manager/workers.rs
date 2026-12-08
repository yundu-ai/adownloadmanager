use adm_core::{DownloadControl, DownloadRequest, ProgressEvent, SegmentState};
use adm_ipc::{Envelope, MessageBody, SegmentDto};
use adm_media::{MediaDownloadOptions, MediaProgressEvent, RemuxBackend};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::broadcast;
use tracing::{error, info};

use super::DownloadManager;

impl DownloadManager {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn launch_file_worker(
        &self,
        task_id: String,
        url: String,
        filename: String,
        output_path: PathBuf,
        headers: HashMap<String, String>,
        max_connections: usize,
        speed_limit_bps: Option<u64>,
        control: DownloadControl,
    ) {
        let mut req = DownloadRequest::new(url.clone(), output_path);
        req.headers = headers;
        req.max_connections = max_connections;
        req.speed_limit_bps = speed_limit_bps;

        let (prog_tx, mut prog_rx) = broadcast::channel::<ProgressEvent>(64);
        let mgr = self.clone();
        let tid_prog = task_id.clone();
        let url_prog = url.clone();
        let fname_prog = filename.clone();
        tokio::spawn(async move {
            while let Ok(ev) = prog_rx.recv().await {
                let segs: Vec<SegmentDto> = ev
                    .segments
                    .iter()
                    .map(|s| SegmentDto {
                        id: s.id,
                        start: s.start,
                        current: s.current,
                        end: s.end,
                        state: match s.state {
                            SegmentState::Pending => "pending".into(),
                            SegmentState::Active => "active".into(),
                            SegmentState::Completed => "completed".into(),
                        },
                    })
                    .collect();

                if let Some(entry) = mgr.tasks.write().await.get_mut(&tid_prog) {
                    entry.status.downloaded_bytes = ev.downloaded_bytes;
                    entry.status.total_bytes = ev.total_bytes;
                    entry.status.speed_bps = ev.speed_bps;
                    entry.status.active_workers = ev.active_workers;
                    entry.status.total_splits = ev.total_splits;
                    entry.status.segments = segs.clone();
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
            let res = engine.download(req, control, Some(prog_tx)).await;
            let (final_status, total) = match res {
                Ok(summary) => {
                    info!(task_id = %tid, bytes = summary.total_bytes, splits = summary.total_splits, "download completed");
                    ("completed".to_string(), Some(summary.total_bytes))
                }
                Err(adm_core::AdmError::Cancelled) => ("paused".to_string(), None),
                Err(e) => {
                    error!(task_id = %tid, error = %e, "download failed");
                    (format!("failed: {e}"), None)
                }
            };
            if let Some(entry) = mgr.tasks.write().await.get_mut(&tid) {
                entry.status.status = final_status.clone();
                entry.status.active_workers = 0;
                entry.status.speed_bps = 0;
                entry.control = None;
                if let Some(t) = total {
                    entry.status.total_bytes = Some(t);
                    entry.status.downloaded_bytes = t;
                }
                let _ = mgr.store.update_progress(
                    &tid,
                    entry.status.downloaded_bytes,
                    entry.status.total_bytes,
                    entry.status.total_splits,
                    &final_status,
                );
                let st = entry.status.clone();
                let _ = mgr.events_tx.send(Envelope::request(
                    mgr.next_seq(),
                    MessageBody::TaskProgress {
                        task_id: st.task_id,
                        url: st.url,
                        filename: st.filename,
                        downloaded_bytes: st.downloaded_bytes,
                        total_bytes: st.total_bytes,
                        speed_bps: 0,
                        active_workers: 0,
                        total_splits: st.total_splits,
                        status: final_status,
                        segments: st.segments,
                    },
                ));
            }
        });
    }

    pub(crate) fn launch_media_worker(
        &self,
        task_id: String,
        manifest_url: String,
        output_path: PathBuf,
        headers: HashMap<String, String>,
        backend: RemuxBackend,
        cancel_flag: Arc<AtomicBool>,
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
                        let (cur, state_str) = match st {
                            2 => (s + 1, "completed"),
                            1 => (s + 1, "active"),
                            _ => (s, "pending"),
                        };
                        SegmentDto {
                            id: s + 1,
                            start: s,
                            current: cur,
                            end: s + 1,
                            state: state_str.into(),
                        }
                    })
                    .collect();

                if let Some(entry) = mgr_p.tasks.write().await.get_mut(&tid_p) {
                    if entry.status.status == "paused" {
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
            let concurrency = mgr.settings().await.default_max_connections.clamp(1, 32);
            let res = media
                .download_with_progress(
                    MediaDownloadOptions {
                        manifest_url,
                        output_path,
                        concurrency,
                        remux_backend: backend,
                        headers,
                        max_segment_retries: 4,
                    },
                    Some(cancel_flag.clone()),
                    Some(prog_tx),
                )
                .await;
            let (status, bytes) = match res {
                Ok(s) => {
                    info!(task_id = %tid_main, protocol = %s.protocol, backend = %s.remux_backend, bytes = s.output_bytes, "media download completed");
                    (
                        format!("completed ({}/{})", s.protocol, s.remux_backend),
                        Some(s.output_bytes),
                    )
                }
                Err(_) if cancel_flag.load(Ordering::SeqCst) => ("paused".to_string(), None),
                Err(e) => {
                    error!(task_id = %tid_main, error = %e, "media download failed");
                    (format!("failed: {e}"), None)
                }
            };
            if let Some(entry) = mgr.tasks.write().await.get_mut(&tid_main) {
                entry.status.status = status.clone();
                entry.status.active_workers = 0;
                entry.status.speed_bps = 0;
                entry.media_cancel = None;
                entry.abort_handles.clear();
                if let Some(b) = bytes {
                    entry.status.downloaded_bytes = b;
                    entry.status.total_bytes = Some(b);
                }
                let _ = mgr.store.update_progress(
                    &tid_main,
                    entry.status.downloaded_bytes,
                    entry.status.total_bytes,
                    entry.status.total_splits,
                    &status,
                );
            }
        });

        // Register AbortHandles so clicking Stop/Delete aborts both tasks immediately!
        let mgr_reg = self.clone();
        let h1 = prog_handle.abort_handle();
        let h2 = main_handle.abort_handle();
        tokio::spawn(async move {
            if let Some(entry) = mgr_reg.tasks.write().await.get_mut(&task_id) {
                if entry.status.status == "paused" {
                    h1.abort();
                    h2.abort();
                } else {
                    entry.abort_handles.push(h1);
                    entry.abort_handles.push(h2);
                }
            }
        });
    }
}
