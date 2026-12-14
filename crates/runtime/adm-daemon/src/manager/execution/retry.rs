use adm_core::AdmError;
use adm_ipc::QueueType;
use adm_media::pipeline::MediaPipelineError;
use adm_store::unix_now;
use std::io::ErrorKind;
use tokio::time::{Duration, Instant};
use tracing::{error, info};

use crate::manager::task_ops::entry_to_stored_task;
use crate::manager::DownloadManager;

/// Classify an HTTP status code into retryable (5xx, 429, 408) vs permanent (401/403/404/410/etc.).
pub fn is_retryable_http_status(status: u16) -> bool {
    status == 429 || status == 408 || (500..=599).contains(&status)
}

fn is_retryable_io_kind(kind: ErrorKind) -> bool {
    matches!(
        kind,
        ErrorKind::ConnectionReset
            | ErrorKind::ConnectionAborted
            | ErrorKind::ConnectionRefused
            | ErrorKind::UnexpectedEof
            | ErrorKind::TimedOut
            | ErrorKind::BrokenPipe
            | ErrorKind::Interrupted
            | ErrorKind::WouldBlock
    )
}

fn is_retryable_reqwest_error(err: &reqwest::Error) -> bool {
    if let Some(status) = err.status() {
        return is_retryable_http_status(status.as_u16());
    }
    if err.is_builder() || err.is_redirect() {
        return false;
    }
    err.is_timeout() || err.is_connect() || err.is_body() || err.is_request()
}

fn reason_indicates_permanent_error(reason: &str) -> bool {
    let lower = reason.to_ascii_lowercase();
    if lower.contains("invalid url")
        || lower.contains("drm protected")
        || lower.contains("file conflict")
        || lower.contains("cancelled")
    {
        return true;
    }
    for code in [400u16, 401, 403, 404, 405, 410, 451] {
        if lower.contains(&format!("http status {code}"))
            || lower.contains(&format!("status {code}"))
            || lower.contains(&format!("status code {code}"))
        {
            return true;
        }
    }
    false
}

/// Classify a core `AdmError` as retryable (network/timeout/5xx/429/EOF) vs permanent.
pub fn is_retryable_adm_error(err: &AdmError) -> bool {
    match err {
        AdmError::HttpStatus { status, .. } => is_retryable_http_status(*status),
        AdmError::Http(e) => is_retryable_reqwest_error(e),
        AdmError::Stalled { .. } => true,
        AdmError::Io(e) => is_retryable_io_kind(e.kind()),
        AdmError::RetriesExhausted { reason, .. } => !reason_indicates_permanent_error(reason),
        AdmError::Protocol(msg) => {
            let lower = msg.to_ascii_lowercase();
            lower.contains("timed out")
                || lower.contains("connection reset")
                || lower.contains("unexpected eof")
                || lower.contains("broken pipe")
        }
        AdmError::InvalidUrl(_)
        | AdmError::Cancelled
        | AdmError::FileConflict { .. }
        | AdmError::Serde(_)
        | AdmError::ResourceModified { .. } => false,
    }
}

/// Classify a `MediaPipelineError` as retryable vs permanent (`DrmProtected`, 404/410/401/403, etc.).
pub fn is_retryable_media_error(err: &MediaPipelineError) -> bool {
    match err {
        MediaPipelineError::DrmProtected(_)
        | MediaPipelineError::Unsupported(_)
        | MediaPipelineError::Cancelled
        | MediaPipelineError::Remux(_)
        | MediaPipelineError::Hls(_)
        | MediaPipelineError::Dash(_) => false,
        MediaPipelineError::Http(e) => is_retryable_reqwest_error(e),
        MediaPipelineError::Core(e) => is_retryable_adm_error(e),
        MediaPipelineError::Io(e) => is_retryable_io_kind(e.kind()),
    }
}

impl DownloadManager {
    /// Handle a worker failure: for retryable errors in a `Download` queue within `max_retries`,
    /// increment `retry_count`, move the task to the end of its queue, set `next_retry_at`, and
    /// immediately pump other ready queued tasks. Otherwise mark the task `failed: ...`.
    pub(crate) async fn handle_download_failure(
        &self,
        task_id: &str,
        launch_id: u64,
        err_msg: String,
        retryable: bool,
    ) {
        let now_unix = unix_now();
        let mut retry_wakeup: Option<(String, Instant)> = None;
        let (stored_to_persist, broadcast_dto, pump_queue_id) = {
            let queues_guard = self.queues.read().await;
            let mut tasks_guard = self.tasks.write().await;
            let Some(entry) = tasks_guard.get(task_id) else {
                return;
            };
            if entry.launch_id != launch_id {
                return;
            }
            let qid = entry.status.queue_id.clone();
            let queue_cfg = queues_guard.get(&qid).cloned();
            let can_retry = retryable
                && queue_cfg.as_ref().is_some_and(|q| {
                    q.queue_type == QueueType::Download
                        && q.max_retries > 0
                        && entry.status.retry_count < q.max_retries
                });

            let new_tail_order = if can_retry {
                let mem_max = tasks_guard
                    .values()
                    .filter(|e| e.status.queue_id == qid)
                    .map(|e| e.status.queue_order)
                    .max()
                    .unwrap_or(0);
                let db_next = self.store.next_queue_order(&qid).unwrap_or(1);
                Some((mem_max + 1).max(db_next))
            } else {
                None
            };

            let entry = tasks_guard.get_mut(task_id).unwrap();
            entry.launch_id = 0;
            entry.status.active_workers = 0;
            entry.status.speed_bps = 0;
            entry.control = None;
            entry.media_cancel = None;
            entry.abort_handles.clear();
            entry.status.last_attempt_at = Some(now_unix);

            if let (Some(tail_order), Some(q)) = (new_tail_order, queue_cfg) {
                entry.status.retry_count += 1;
                entry.status.queue_order = tail_order;
                entry.status.status = "queued".into();
                let wait = Duration::from_secs(q.retry_interval_secs);
                let retry_at = Instant::now() + wait;
                entry.next_retry_at = Some(retry_at);
                info!(
                    task_id,
                    queue_id = %qid,
                    retry_count = entry.status.retry_count,
                    max_retries = q.max_retries,
                    retry_interval_secs = q.retry_interval_secs,
                    queue_order = tail_order,
                    error = %err_msg,
                    "retryable download error; moved task to queue tail for delayed retry"
                );
                retry_wakeup = Some((qid.clone(), retry_at));
            } else {
                entry.next_retry_at = None;
                entry.status.status = format!("failed: {err_msg}");
                error!(
                    task_id,
                    queue_id = %qid,
                    retryable,
                    retry_count = entry.status.retry_count,
                    error = %err_msg,
                    "download failed permanently"
                );
            }

            (entry_to_stored_task(entry), entry.status.clone(), qid)
        };

        let _ = self.store.upsert_task(&stored_to_persist);
        if retry_wakeup.is_none() {
            self.on_task_terminal_for_mirror(task_id).await;
        }
        self.broadcast_task_progress(&broadcast_dto);
        self.pump_queue(&pump_queue_id).await;
        if let Some((qid, retry_at)) = retry_wakeup {
            let mgr = self.clone();
            tokio::spawn(async move {
                tokio::time::sleep_until(retry_at).await;
                mgr.pump_queue(&qid).await;
            });
        }
    }

    /// Pump any queue that has queued tasks whose retry backoff timestamp has elapsed.
    pub async fn tick_retry_timers(&self) {
        let now = Instant::now();
        let due_queues: Vec<String> = {
            let tasks = self.tasks.read().await;
            let mut qids: Vec<String> = tasks
                .values()
                .filter(|e| {
                    e.status.status == "queued"
                        && e.next_retry_at.is_some_and(|retry_at| retry_at <= now)
                })
                .map(|e| e.status.queue_id.clone())
                .collect();
            qids.sort();
            qids.dedup();
            qids
        };
        for qid in due_queues {
            self.pump_queue(&qid).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_retryable_vs_permanent_errors_cleanly() {
        assert!(is_retryable_adm_error(&AdmError::HttpStatus {
            status: 500,
            url: "https://e.com/a".into(),
        }));
        assert!(is_retryable_adm_error(&AdmError::HttpStatus {
            status: 503,
            url: "https://e.com/a".into(),
        }));
        assert!(is_retryable_adm_error(&AdmError::HttpStatus {
            status: 429,
            url: "https://e.com/a".into(),
        }));
        assert!(is_retryable_adm_error(&AdmError::Stalled {
            segment_id: 1,
            timeout_ms: 5000,
        }));
        assert!(is_retryable_adm_error(&AdmError::Io(std::io::Error::new(
            ErrorKind::ConnectionReset,
            "reset by peer",
        ))));
        assert!(is_retryable_adm_error(&AdmError::Io(std::io::Error::new(
            ErrorKind::UnexpectedEof,
            "eof",
        ))));

        assert!(!is_retryable_adm_error(&AdmError::HttpStatus {
            status: 404,
            url: "https://e.com/missing".into(),
        }));
        assert!(!is_retryable_adm_error(&AdmError::HttpStatus {
            status: 410,
            url: "https://e.com/gone".into(),
        }));
        assert!(!is_retryable_adm_error(&AdmError::HttpStatus {
            status: 401,
            url: "https://e.com/auth".into(),
        }));
        assert!(!is_retryable_adm_error(&AdmError::HttpStatus {
            status: 403,
            url: "https://e.com/forbidden".into(),
        }));
        assert!(!is_retryable_adm_error(&AdmError::InvalidUrl(
            url::Url::parse("not a url").unwrap_err(),
        )));
        assert!(!is_retryable_media_error(&MediaPipelineError::DrmProtected(
            "Widevine".into(),
        )));
        assert!(!is_retryable_adm_error(&AdmError::RetriesExhausted {
            attempts: 3,
            reason: "unexpected HTTP status 404 for https://e.com/x".into(),
        }));
        assert!(is_retryable_adm_error(&AdmError::RetriesExhausted {
            attempts: 3,
            reason: "connection reset by peer".into(),
        }));
    }
}
