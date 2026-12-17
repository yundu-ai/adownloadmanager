use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::{Mutex, Notify};
use tokio::time::{Duration, Instant};

fn bucket_capacity(rate_bps: u64) -> f64 {
    let rate = rate_bps.max(1) as f64;
    (rate * 0.25).clamp(4_096.0, 262_144.0).min(rate)
}

/// Async Token-Bucket rate limiter shared across workers of a download task or globally across
/// all concurrent tasks in `adm-daemon`.
#[derive(Clone)]
pub struct TokenBucketLimiter {
    enabled: Arc<AtomicBool>,
    has_rate_limit: Arc<AtomicBool>,
    reset_on_enable: Arc<AtomicBool>,
    config_notify: Arc<Notify>,
    inner: Arc<Mutex<BucketState>>,
}

impl fmt::Debug for TokenBucketLimiter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TokenBucketLimiter")
            .field("enabled", &self.is_enabled())
            .field("has_rate_limit", &self.has_rate_limit.load(Ordering::Acquire))
            .finish()
    }
}

struct BucketState {
    /// Bytes per second; `None` or `Some(0)` means unlimited.
    rate_bps: Option<u64>,
    capacity: f64,
    tokens: f64,
    last_refill: Instant,
}

impl TokenBucketLimiter {
    pub fn new(rate_bps: Option<u64>) -> Self {
        Self::with_enabled(rate_bps, true)
    }

    pub fn with_enabled(rate_bps: Option<u64>, enabled: bool) -> Self {
        let rate = rate_bps.filter(|&r| r > 0);
        let cap = rate.map(bucket_capacity).unwrap_or(0.0);
        Self {
            enabled: Arc::new(AtomicBool::new(enabled)),
            has_rate_limit: Arc::new(AtomicBool::new(rate.is_some())),
            reset_on_enable: Arc::new(AtomicBool::new(false)),
            config_notify: Arc::new(Notify::new()),
            inner: Arc::new(Mutex::new(BucketState {
                rate_bps: rate,
                capacity: cap,
                tokens: cap * 0.5,
                last_refill: Instant::now(),
            })),
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::SeqCst)
    }

    /// Enable or disable this limiter at runtime; wakes any sleeping callers immediately.
    pub fn set_enabled(&self, enabled: bool) {
        let prev = self.enabled.swap(enabled, Ordering::SeqCst);
        if prev != enabled {
            if enabled {
                self.reset_on_enable.store(true, Ordering::SeqCst);
            }
            self.config_notify.notify_waiters();
        }
    }

    /// Dynamically adjust the rate limit (`None` or `Some(0)` means unlimited); wakes sleepers.
    pub async fn set_rate(&self, rate_bps: Option<u64>) {
        let mut st = self.inner.lock().await;
        let rate = rate_bps.filter(|&r| r > 0);
        let cap = rate.map(bucket_capacity).unwrap_or(0.0);
        st.rate_bps = rate;
        st.capacity = cap;
        st.tokens = st.tokens.clamp(0.0, cap);
        st.last_refill = Instant::now();
        self.has_rate_limit.store(rate.is_some(), Ordering::Release);
        drop(st);
        self.config_notify.notify_waiters();
    }

    pub async fn rate_bps(&self) -> Option<u64> {
        self.inner.lock().await.rate_bps
    }

    /// Acquire permission to consume `bytes` from the network, sleeping smoothly if over budget.
    pub async fn acquire(&self, bytes: usize) {
        if bytes == 0 || !self.is_enabled() || !self.has_rate_limit.load(Ordering::Acquire) {
            return;
        }
        loop {
            if !self.is_enabled() || !self.has_rate_limit.load(Ordering::Acquire) {
                return;
            }
            let notified = self.config_notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();

            let sleep_for = {
                if !self.is_enabled() {
                    return;
                }
                let mut st = self.inner.lock().await;
                let Some(rate) = st.rate_bps else {
                    return;
                };
                let now = Instant::now();
                if self.reset_on_enable.swap(false, Ordering::SeqCst) {
                    st.last_refill = now;
                    st.tokens = (st.capacity * 0.5).min(st.capacity);
                } else {
                    let elapsed = now.duration_since(st.last_refill).as_secs_f64();
                    st.tokens = (st.tokens + elapsed * rate as f64).min(st.capacity);
                    st.last_refill = now;
                }

                let needed = bytes as f64;
                let target = needed.min(st.capacity);
                if st.tokens >= target {
                    st.tokens -= needed;
                    return;
                }
                let deficit = (target - st.tokens).max(0.0);
                Duration::from_secs_f64((deficit / rate as f64).max(0.005))
            };

            tokio::select! {
                _ = tokio::time::sleep(sleep_for) => {}
                _ = &mut notified => {}
            }
        }
    }
}

/// Callback invoked synchronously for every downloaded chunk (e.g., Download Quota accounting).
pub type BytesObserver = Arc<dyn Fn(u64) + Send + Sync>;

/// Composes an optional shared global limiter and an optional per-task limiter.
/// Acquires global first, then per-task so throughput obeys `min(global_share, task_cap)`.
#[derive(Clone, Default)]
pub struct TwoTierLimiter {
    global: Option<TokenBucketLimiter>,
    task: Option<TokenBucketLimiter>,
    observer: Option<BytesObserver>,
}

impl fmt::Debug for TwoTierLimiter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TwoTierLimiter")
            .field("global", &self.global)
            .field("task", &self.task)
            .field("has_observer", &self.observer.is_some())
            .finish()
    }
}

impl TwoTierLimiter {
    pub fn new(global: Option<TokenBucketLimiter>, task: Option<TokenBucketLimiter>) -> Self {
        Self {
            global,
            task,
            observer: None,
        }
    }

    pub fn with_observer(mut self, observer: Option<BytesObserver>) -> Self {
        self.observer = observer;
        self
    }

    pub fn global(&self) -> Option<&TokenBucketLimiter> {
        self.global.as_ref()
    }

    pub fn task(&self) -> Option<&TokenBucketLimiter> {
        self.task.as_ref()
    }

    pub async fn acquire(&self, bytes: usize) {
        if bytes == 0 {
            return;
        }
        if let Some(obs) = &self.observer {
            obs(bytes as u64);
        }
        if let Some(global) = &self.global {
            global.acquire(bytes).await;
        }
        if let Some(task) = &self.task {
            task.acquire(bytes).await;
        }
    }
}

/// Cycle-free cancellation handle cloned from `DownloadControl` for use inside `BytesObserver`.
#[derive(Clone)]
pub struct QuotaCancelHandle {
    cancelled: Arc<AtomicBool>,
    quota_cancelled: Arc<AtomicBool>,
    cancel_notify: Arc<Notify>,
}

impl QuotaCancelHandle {
    pub fn cancel_for_quota(&self) {
        self.quota_cancelled.store(true, Ordering::SeqCst);
        self.cancelled.store(true, Ordering::SeqCst);
        self.cancel_notify.notify_waiters();
    }
}

/// Per-task execution control holding cancellation state, live-recording stop-and-save state,
/// plus two-tier rate limiters (optional shared global bucket + per-task bucket) and byte observer.
#[derive(Clone)]
pub struct DownloadControl {
    cancelled: Arc<AtomicBool>,
    quota_cancelled: Arc<AtomicBool>,
    cancel_notify: Arc<Notify>,
    stop_and_save: Arc<AtomicBool>,
    stop_and_save_notify: Arc<Notify>,
    global_limiter: Option<TokenBucketLimiter>,
    task_limiter: TokenBucketLimiter,
    bytes_observer: Option<BytesObserver>,
}

impl DownloadControl {
    pub fn new(speed_limit_bps: Option<u64>) -> Self {
        Self::with_global_limiter(None, speed_limit_bps)
    }

    pub fn with_global_limiter(
        global_limiter: Option<TokenBucketLimiter>,
        task_speed_limit_bps: Option<u64>,
    ) -> Self {
        Self {
            cancelled: Arc::new(AtomicBool::new(false)),
            quota_cancelled: Arc::new(AtomicBool::new(false)),
            cancel_notify: Arc::new(Notify::new()),
            stop_and_save: Arc::new(AtomicBool::new(false)),
            stop_and_save_notify: Arc::new(Notify::new()),
            global_limiter,
            task_limiter: TokenBucketLimiter::new(task_speed_limit_bps),
            bytes_observer: None,
        }
    }

    pub fn with_bytes_observer(mut self, observer: BytesObserver) -> Self {
        self.bytes_observer = Some(observer);
        self
    }

    pub fn quota_cancel_handle(&self) -> QuotaCancelHandle {
        QuotaCancelHandle {
            cancelled: self.cancelled.clone(),
            quota_cancelled: self.quota_cancelled.clone(),
            cancel_notify: self.cancel_notify.clone(),
        }
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        self.cancel_notify.notify_waiters();
    }

    /// Cancel due to sliding-window Download Quota exhaustion so workers record `"quota_paused"`.
    pub fn cancel_for_quota(&self) {
        self.quota_cancelled.store(true, Ordering::SeqCst);
        self.cancelled.store(true, Ordering::SeqCst);
        self.cancel_notify.notify_waiters();
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    pub fn is_quota_cancelled(&self) -> bool {
        self.quota_cancelled.load(Ordering::SeqCst)
    }

    /// Signal an active Live Recording to stop fetching new fragments and immediately remux & save.
    pub fn stop_and_save(&self) {
        self.stop_and_save.store(true, Ordering::SeqCst);
        self.stop_and_save_notify.notify_waiters();
    }

    pub fn is_stop_and_save(&self) -> bool {
        self.stop_and_save.load(Ordering::SeqCst)
    }

    pub fn stop_and_save_notified(&self) -> tokio::sync::futures::Notified<'_> {
        self.stop_and_save_notify.notified()
    }

    pub async fn set_speed_limit(&self, rate_bps: Option<u64>) {
        self.task_limiter.set_rate(rate_bps).await;
    }

    pub fn global_limiter(&self) -> Option<&TokenBucketLimiter> {
        self.global_limiter.as_ref()
    }

    pub fn task_limiter(&self) -> &TokenBucketLimiter {
        &self.task_limiter
    }

    pub fn two_tier_limiter(&self) -> TwoTierLimiter {
        TwoTierLimiter::new(self.global_limiter.clone(), Some(self.task_limiter.clone()))
            .with_observer(self.bytes_observer.clone())
    }

    pub async fn acquire_rate(&self, bytes: usize) {
        if bytes > 0 {
            if let Some(obs) = &self.bytes_observer {
                obs(bytes as u64);
            }
        }
        if let Some(global) = &self.global_limiter {
            global.acquire(bytes).await;
        }
        self.task_limiter.acquire(bytes).await;
    }

    pub fn cancelled_notified(&self) -> tokio::sync::futures::Notified<'_> {
        self.cancel_notify.notified()
    }
}
