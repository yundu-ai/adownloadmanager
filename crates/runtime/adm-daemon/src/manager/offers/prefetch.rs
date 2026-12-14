use adm_core::auth::HttpAuth;
use adm_core::{
    part_path_in_temp, save_checkpoint_atomic_for_part, send_with_auth, DownloadCheckpoint,
    ProbeInfo, RandomAccessFile, Segment, SegmentState,
};
use reqwest::header::{
    HeaderMap, HeaderValue, ACCEPT_ENCODING, ACCEPT_RANGES, CONTENT_LENGTH, CONTENT_RANGE, ETAG,
    LAST_MODIFIED, RANGE,
};
use reqwest::{Client, Method, Response, StatusCode};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Notify;
use tracing::{info, warn};

use crate::manager::relocate::move_file_best_effort;
use crate::manager::DownloadManager;

pub(crate) const DEFAULT_OFFER_TTL_SECS: i64 = 10 * 60;

#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct PrefetchOverrides {
    pub max_bytes: Option<u64>,
    pub offer_ttl_secs: Option<i64>,
}

#[derive(Debug, Clone)]
pub(crate) struct PrefetchState {
    pub status: String,
    pub bytes_written: u64,
    pub total_size: Option<u64>,
    pub supports_range: bool,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub final_url: String,
}

pub(crate) struct PrefetchResult {
    pub buffer_path: PathBuf,
    pub state: PrefetchState,
}

pub(crate) struct PrefetchHandoff {
    pub buffer_path: PathBuf,
    pub buffered_bytes: u64,
    pub total_size: u64,
    pub final_url: String,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

pub(crate) struct PrefetchHandle {
    pub buffer_path: PathBuf,
    state: Arc<std::sync::Mutex<PrefetchState>>,
    cancel: Arc<AtomicBool>,
    cancel_notify: Arc<Notify>,
    join_handle: Option<tokio::task::JoinHandle<()>>,
    disarmed: bool,
}

impl PrefetchHandle {
    pub(crate) fn live_snapshot(&self) -> (u64, String) {
        let g = self.state.lock().unwrap();
        (g.bytes_written, g.status.clone())
    }

    async fn stop_worker(&mut self, wait: Duration) {
        self.disarmed = true;
        self.cancel.store(true, Ordering::SeqCst);
        self.cancel_notify.notify_waiters();
        if let Some(mut jh) = self.join_handle.take() {
            if tokio::time::timeout(wait, &mut jh).await.is_err() {
                jh.abort();
                let _ = jh.await;
            }
        }
    }

    /// Gracefully stop background streaming (flushing & closing the temp file) and return its result.
    pub(crate) async fn stop_and_take_result(mut self) -> PrefetchResult {
        self.stop_worker(Duration::from_secs(2)).await;
        let state = self.state.lock().unwrap().clone();
        PrefetchResult {
            buffer_path: self.buffer_path.clone(),
            state,
        }
    }

    /// Immediately abort background prefetch and delete its temporary buffer file.
    pub(crate) async fn abort_and_cleanup(mut self) {
        self.stop_worker(Duration::from_millis(500)).await;
        let _ = std::fs::remove_file(&self.buffer_path);
    }
}

impl Drop for PrefetchHandle {
    fn drop(&mut self) {
        if !self.disarmed {
            self.cancel.store(true, Ordering::SeqCst);
            self.cancel_notify.notify_waiters();
            if let Some(jh) = self.join_handle.take() {
                jh.abort();
            }
            let _ = std::fs::remove_file(&self.buffer_path);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_offer_prefetch(
    offer_id: String,
    client: Client,
    url: String,
    headers: HeaderMap,
    auth: Option<HttpAuth>,
    probe_info: Option<ProbeInfo>,
    existing_stream: Option<Response>,
    buffer_dir: PathBuf,
    max_bytes: u64,
) -> PrefetchHandle {
    let buffer_path = buffer_dir.join(format!("adm-offer-prefetch-{offer_id}.tmp"));
    let initial_final_url = probe_info
        .as_ref()
        .map(|p| p.final_url.clone())
        .unwrap_or_else(|| url.clone());
    let initial_state = PrefetchState {
        status: "prefetching".into(),
        bytes_written: 0,
        total_size: probe_info.as_ref().and_then(|p| p.total_size),
        supports_range: probe_info.as_ref().is_some_and(|p| p.supports_range),
        etag: probe_info.as_ref().and_then(|p| p.etag.clone()),
        last_modified: probe_info.as_ref().and_then(|p| p.last_modified.clone()),
        final_url: initial_final_url.clone(),
    };
    let state = Arc::new(std::sync::Mutex::new(initial_state));
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_notify = Arc::new(Notify::new());

    let state_bg = state.clone();
    let cancel_bg = cancel.clone();
    let notify_bg = cancel_notify.clone();
    let path_bg = buffer_path.clone();

    let join_handle = tokio::spawn(async move {
        run_prefetch_loop(
            client,
            initial_final_url,
            headers,
            auth,
            existing_stream,
            buffer_dir,
            path_bg,
            max_bytes,
            state_bg,
            cancel_bg,
            notify_bg,
        )
        .await;
    });

    PrefetchHandle {
        buffer_path,
        state,
        cancel,
        cancel_notify,
        join_handle: Some(join_handle),
        disarmed: false,
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_prefetch_loop(
    client: Client,
    url: String,
    base_headers: HeaderMap,
    auth: Option<HttpAuth>,
    existing_stream: Option<Response>,
    buffer_dir: PathBuf,
    buffer_path: PathBuf,
    max_bytes: u64,
    state: Arc<std::sync::Mutex<PrefetchState>>,
    cancel: Arc<AtomicBool>,
    cancel_notify: Arc<Notify>,
) {
    if max_bytes == 0 || std::fs::create_dir_all(&buffer_dir).is_err() {
        mark_prefetch_failed(&state, &buffer_path);
        return;
    }

    let mut resp = if let Some(r) = existing_stream {
        r
    } else {
        let (supports_range, total_size) = {
            let g = state.lock().unwrap();
            (g.supports_range, g.total_size)
        };
        let mut req_headers = base_headers;
        req_headers.insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));
        if supports_range && total_size.is_some_and(|t| t > max_bytes) {
            if let Ok(val) = HeaderValue::from_str(&format!("bytes=0-{}", max_bytes - 1)) {
                req_headers.insert(RANGE, val);
            }
        }
        let fut = send_with_auth(
            &client,
            &Method::GET,
            &url,
            &req_headers,
            None,
            auth.as_ref(),
            Some(Duration::from_secs(15)),
        );
        let res = tokio::select! {
            _ = cancel_notify.notified() => return,
            r = fut => r,
        };
        match res {
            Ok(r) if r.status() == StatusCode::OK || r.status() == StatusCode::PARTIAL_CONTENT => r,
            _ => {
                mark_prefetch_failed(&state, &buffer_path);
                return;
            }
        }
    };

    update_state_from_response(&state, &resp);

    let mut file = match std::fs::File::create(&buffer_path) {
        Ok(f) => f,
        Err(e) => {
            warn!(error = %e, "failed to create offer prefetch temp file");
            mark_prefetch_failed(&state, &buffer_path);
            return;
        }
    };

    let mut written: u64 = 0;
    let mut hit_eof = false;
    let mut io_or_net_err = false;

    loop {
        if cancel.load(Ordering::SeqCst) {
            break;
        }
        let next_chunk = tokio::select! {
            _ = cancel_notify.notified() => break,
            c = resp.chunk() => c,
        };
        match next_chunk {
            Ok(Some(chunk)) => {
                if chunk.is_empty() {
                    continue;
                }
                let remaining = max_bytes.saturating_sub(written);
                if remaining == 0 {
                    break;
                }
                let take = (chunk.len() as u64).min(remaining) as usize;
                if file.write_all(&chunk[..take]).is_err() {
                    io_or_net_err = true;
                    break;
                }
                written += take as u64;
                state.lock().unwrap().bytes_written = written;
                if written >= max_bytes {
                    break;
                }
            }
            Ok(None) => {
                hit_eof = true;
                break;
            }
            Err(_) => {
                io_or_net_err = true;
                break;
            }
        }
    }

    let _ = file.flush();
    drop(file);

    if io_or_net_err {
        mark_prefetch_failed(&state, &buffer_path);
        return;
    }

    let mut st = state.lock().unwrap();
    st.bytes_written = written;
    if let Some(total) = st.total_size {
        if written == total {
            st.status = "completed".into();
        } else if written > 0 {
            st.status = "buffered".into();
        } else {
            st.status = "failed".into();
            let _ = std::fs::remove_file(&buffer_path);
        }
    } else if hit_eof {
        st.total_size = Some(written);
        st.status = "completed".into();
    } else if written > 0 {
        st.status = "buffered".into();
    } else {
        st.status = "failed".into();
        let _ = std::fs::remove_file(&buffer_path);
    }
}

fn update_state_from_response(state: &Arc<std::sync::Mutex<PrefetchState>>, resp: &Response) {
    let mut st = state.lock().unwrap();
    st.final_url = resp.url().to_string();
    let hdrs = resp.headers();
    if st.etag.is_none() {
        st.etag = hdrs.get(ETAG).and_then(|v| v.to_str().ok()).map(str::to_string);
    }
    if st.last_modified.is_none() {
        st.last_modified = hdrs
            .get(LAST_MODIFIED)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
    }
    if hdrs
        .get(ACCEPT_RANGES)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.to_ascii_lowercase().contains("bytes"))
        || resp.status() == StatusCode::PARTIAL_CONTENT
    {
        st.supports_range = true;
    }
    if st.total_size.is_none() {
        if resp.status() == StatusCode::PARTIAL_CONTENT {
            st.total_size = hdrs
                .get(CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
                .and_then(|cr| cr.rsplit('/').next())
                .and_then(|s| s.trim().parse::<u64>().ok());
        } else if resp.status() == StatusCode::OK {
            st.total_size = hdrs
                .get(CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.trim().parse::<u64>().ok());
        }
    }
}

fn mark_prefetch_failed(state: &Arc<std::sync::Mutex<PrefetchState>>, buffer_path: &Path) {
    state.lock().unwrap().status = "failed".into();
    let _ = std::fs::remove_file(buffer_path);
}

/// Move a partial prefetch buffer `[0..N)` into the task's `.admpart` path, pre-allocate to
/// `total_size`, and write a valid `.admpart.adm.json` checkpoint so work-stealing fetches only `[N..total_size)`.
pub(crate) fn stage_prefetch_handoff(
    handoff: &PrefetchHandoff,
    url: &str,
    target_path: &Path,
    temp_dir: Option<&Path>,
) -> bool {
    if handoff.buffered_bytes == 0
        || handoff.total_size <= handoff.buffered_bytes
        || !handoff.buffer_path.is_file()
    {
        let _ = std::fs::remove_file(&handoff.buffer_path);
        return false;
    }
    let part_path = part_path_in_temp(target_path, temp_dir);
    if let Some(parent) = part_path.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(parent);
        }
    }
    if let Err(e) = move_file_best_effort(&handoff.buffer_path, &part_path) {
        warn!(error = %e, "failed to move prefetch buffer to .admpart; falling back to fresh download");
        let _ = std::fs::remove_file(&handoff.buffer_path);
        return false;
    }
    match RandomAccessFile::open_or_create(&part_path, Some(handoff.total_size), false) {
        Ok(file) => {
            let _ = file.sync_all();
        }
        Err(e) => {
            warn!(error = %e, "failed to pre-allocate prefetched .admpart");
            let _ = std::fs::remove_file(&part_path);
            return false;
        }
    }
    let cp = DownloadCheckpoint {
        version: 1,
        url: url.to_string(),
        final_url: handoff.final_url.clone(),
        total_size: handoff.total_size,
        etag: handoff.etag.clone(),
        last_modified: handoff.last_modified.clone(),
        segments: vec![
            Segment {
                id: 1,
                start: 0,
                current: handoff.buffered_bytes,
                end: handoff.buffered_bytes,
                state: SegmentState::Completed,
                stolen_from: None,
                worker_id: Some(1),
            },
            Segment {
                id: 2,
                start: handoff.buffered_bytes,
                current: handoff.buffered_bytes,
                end: handoff.total_size,
                state: SegmentState::Pending,
                stolen_from: None,
                worker_id: None,
            },
        ],
    };
    if let Err(e) = save_checkpoint_atomic_for_part(&part_path, &cp) {
        warn!(error = %e, "failed to save prefetch handoff checkpoint");
        let _ = std::fs::remove_file(&part_path);
        return false;
    }
    info!(
        part = %part_path.display(),
        buffered_bytes = handoff.buffered_bytes,
        total_size = handoff.total_size,
        "staged partial offer prefetch into .admpart checkpoint"
    );
    true
}

impl DownloadManager {
    /// Override Offer Prefetch max buffer bytes (for fast deterministic tests).
    pub fn set_offer_prefetch_max_bytes_override(&self, max_bytes: Option<u64>) {
        self.prefetch_overrides.lock().unwrap().max_bytes = max_bytes;
    }

    /// Override Offer expiry TTL in seconds (for fast deterministic tests).
    pub fn set_offer_ttl_secs_override(&self, ttl_secs: Option<i64>) {
        self.prefetch_overrides.lock().unwrap().offer_ttl_secs = ttl_secs;
    }

    pub(crate) fn effective_offer_prefetch_max_bytes(&self, settings_max_mb: u64) -> u64 {
        self.prefetch_overrides
            .lock()
            .unwrap()
            .max_bytes
            .unwrap_or_else(|| settings_max_mb.max(1).saturating_mul(1024 * 1024))
    }

    pub(crate) fn effective_offer_ttl_secs(&self) -> i64 {
        self.prefetch_overrides
            .lock()
            .unwrap()
            .offer_ttl_secs
            .unwrap_or(DEFAULT_OFFER_TTL_SECS)
    }

    pub(crate) async fn prefetch_buffer_dir(&self) -> PathBuf {
        self.temp_download_dir()
            .await
            .unwrap_or_else(|| std::env::temp_dir().join("adm-offer-prefetch"))
    }
}
