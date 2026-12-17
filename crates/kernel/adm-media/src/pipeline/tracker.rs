use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::sync::broadcast;
use tokio::time::{Duration, Instant};

use super::MediaProgressEvent;

pub(crate) struct AbortOnDrop<T>(pub(crate) Vec<tokio::task::JoinHandle<T>>);

impl<T> Drop for AbortOnDrop<T> {
    fn drop(&mut self) {
        for h in &self.0 {
            h.abort();
        }
    }
}

pub struct ProgressTracker {
    pub(crate) total_segments: usize,
    pub(crate) done_segments: AtomicUsize,
    pub(crate) active_workers: AtomicUsize,
    pub(crate) live_bytes: Arc<AtomicU64>,
    pub(crate) completed_bytes: AtomicU64,
    pub(crate) states: Vec<AtomicU8>, // 0=pending, 1=active, 2=completed
    pub(crate) stop_flag: AtomicBool,
}

impl ProgressTracker {
    pub fn new(total_segments: usize) -> Arc<Self> {
        let states = (0..total_segments).map(|_| AtomicU8::new(0)).collect();
        Arc::new(Self {
            total_segments,
            done_segments: AtomicUsize::new(0),
            active_workers: AtomicUsize::new(0),
            live_bytes: Arc::new(AtomicU64::new(0)),
            completed_bytes: AtomicU64::new(0),
            states,
            stop_flag: AtomicBool::new(false),
        })
    }

    pub fn mark_active(&self, idx: usize) {
        self.active_workers.fetch_add(1, Ordering::Relaxed);
        if let Some(slot) = self.states.get(idx) {
            slot.store(1, Ordering::Relaxed);
        }
    }

    pub fn mark_done(&self, idx: usize, segment_bytes: u64) {
        self.active_workers.fetch_sub(1, Ordering::Relaxed);
        self.done_segments.fetch_add(1, Ordering::Relaxed);
        self.completed_bytes
            .fetch_add(segment_bytes, Ordering::Relaxed);
        if let Some(slot) = self.states.get(idx) {
            slot.store(2, Ordering::Relaxed);
        }
    }

    /// Record a Media Fragment that was already persisted on disk before this session (resume fast-path)
    /// without decrementing `active_workers`.
    pub fn mark_precompleted(&self, idx: usize, fragment_bytes: u64) {
        self.live_bytes.fetch_add(fragment_bytes, Ordering::Relaxed);
        self.done_segments.fetch_add(1, Ordering::Relaxed);
        self.completed_bytes
            .fetch_add(fragment_bytes, Ordering::Relaxed);
        if let Some(slot) = self.states.get(idx) {
            slot.store(2, Ordering::Relaxed);
        }
    }

    pub fn mark_failed(&self, idx: usize) {
        self.active_workers.fetch_sub(1, Ordering::Relaxed);
        if let Some(slot) = self.states.get(idx) {
            slot.store(0, Ordering::Relaxed);
        }
    }

    pub fn snapshot(&self, speed_bps: u64, stage: String) -> MediaProgressEvent {
        MediaProgressEvent {
            downloaded_segments: self.done_segments.load(Ordering::Relaxed),
            total_segments: self.total_segments,
            active_workers: self.active_workers.load(Ordering::Relaxed),
            downloaded_bytes: self.live_bytes.load(Ordering::Relaxed),
            completed_segment_bytes: self.completed_bytes.load(Ordering::Relaxed),
            total_bytes_hint: None,
            speed_bps,
            stage,
            segment_states: self.states.iter().map(|a| a.load(Ordering::Relaxed)).collect(),
            is_live_recording: false,
            recorded_duration_secs: 0,
        }
    }

    pub(crate) fn spawn_ticker(
        self: &Arc<Self>,
        progress_tx: Option<broadcast::Sender<MediaProgressEvent>>,
    ) -> tokio::task::JoinHandle<()> {
        let tracker = self.clone();
        tokio::spawn(async move {
            let mut last_bytes = 0u64;
            let mut last_tick = Instant::now();
            while !tracker.stop_flag.load(Ordering::Relaxed) {
                tokio::time::sleep(Duration::from_millis(250)).await;
                if let Some(tx) = &progress_tx {
                    let now = Instant::now();
                    let dt = now.duration_since(last_tick).as_secs_f64().max(0.05);
                    let cur = tracker.live_bytes.load(Ordering::Relaxed);
                    let speed = (cur.saturating_sub(last_bytes) as f64 / dt) as u64;
                    last_bytes = cur;
                    last_tick = now;
                    let done = tracker.done_segments.load(Ordering::Relaxed);
                    let total = tracker.total_segments;
                    let _ = tx.send(tracker.snapshot(
                        speed,
                        format!("downloading ({done}/{total} segs)"),
                    ));
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::Notify;

    #[tokio::test]
    async fn abort_on_drop_cancels_remaining_handles_on_early_exit() {
        let aborted = Arc::new(AtomicBool::new(false));
        let started = Arc::new(Notify::new());

        struct DropFlag(Arc<AtomicBool>);
        impl Drop for DropFlag {
            fn drop(&mut self) {
                self.0.store(true, Ordering::SeqCst);
            }
        }

        let res: Result<(), &'static str> = async {
            let mut tasks = AbortOnDrop(Vec::new());
            tasks.0.push(tokio::spawn(async { Err::<(), _>("boom") }));

            let flag = aborted.clone();
            let started_tx = started.clone();
            tasks.0.push(tokio::spawn(async move {
                let _guard = DropFlag(flag);
                started_tx.notify_one();
                tokio::time::sleep(Duration::from_secs(60)).await;
                Ok(())
            }));

            started.notified().await;
            tasks.0.reverse();
            while let Some(t) = tasks.0.pop() {
                t.await.unwrap()?;
            }
            Ok(())
        }
        .await;

        assert_eq!(res, Err("boom"));
        tokio::task::yield_now().await;
        assert!(
            aborted.load(Ordering::SeqCst),
            "remaining JoinHandle must be aborted when AbortOnDrop exits early"
        );
    }

    #[test]
    fn progress_tracker_active_workers_returns_to_zero_on_error() {
        let trk = ProgressTracker::new(2);
        trk.mark_active(0);
        assert_eq!(trk.active_workers.load(Ordering::Relaxed), 1);
        assert_eq!(trk.states[0].load(Ordering::Relaxed), 1);

        trk.mark_failed(0);
        assert_eq!(trk.active_workers.load(Ordering::Relaxed), 0);
        assert_eq!(trk.states[0].load(Ordering::Relaxed), 0);
    }
}
