use adm_ipc::DownloadQuotaConfig;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

pub(crate) const FLUSH_BYTES_THRESHOLD: u64 = 512 * 1024;
pub(crate) const FLUSH_INTERVAL_MS: u64 = 500;
pub(crate) const UNSET_BUCKET: i64 = i64::MIN;

#[derive(Debug, Clone, Copy)]
pub(crate) struct QuotaTestOverride {
    pub limit_bytes: u64,
    pub window_secs: u64,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct EffectiveQuota {
    pub enabled: bool,
    pub limit_bytes: u64,
    pub window_secs: u64,
    pub bucket_width_secs: u64,
    pub window_buckets: i64,
}

pub(crate) fn compute_effective_quota(
    cfg: &DownloadQuotaConfig,
    ov: Option<QuotaTestOverride>,
) -> EffectiveQuota {
    let limit_bytes = ov
        .map(|o| o.limit_bytes)
        .filter(|&v| v > 0)
        .unwrap_or_else(|| cfg.limit_mb.saturating_mul(1024 * 1024));
    let window_secs = ov
        .map(|o| o.window_secs)
        .filter(|&v| v > 0)
        .unwrap_or_else(|| (cfg.window_hours.max(1) as u64).saturating_mul(3600));
    let bucket_width_secs = if window_secs < 60 { 1 } else { 60 };
    let window_buckets = window_secs.div_ceil(bucket_width_secs).max(1) as i64;
    EffectiveQuota {
        enabled: cfg.enabled,
        limit_bytes,
        window_secs,
        bucket_width_secs,
        window_buckets,
    }
}

pub(crate) struct QuotaFastState {
    pub(crate) enabled: AtomicBool,
    pub(crate) limit_bytes: AtomicU64,
    pub(crate) bucket_width_secs: AtomicU64,
    pub(crate) window_buckets: AtomicI64,
    pub(crate) custom_clock: AtomicBool,
    pub(crate) pending_bytes: AtomicU64,
    pub(crate) pending_bucket: AtomicI64,
    pub(crate) cached_db_window_bytes: AtomicU64,
    pub(crate) cached_bucket: AtomicI64,
    pub(crate) last_flush_ms: AtomicU64,
    epoch: Instant,
    pub(crate) flush_lock: std::sync::Mutex<()>,
}

impl QuotaFastState {
    fn new(eq: EffectiveQuota) -> Self {
        Self {
            enabled: AtomicBool::new(eq.enabled),
            limit_bytes: AtomicU64::new(eq.limit_bytes),
            bucket_width_secs: AtomicU64::new(eq.bucket_width_secs),
            window_buckets: AtomicI64::new(eq.window_buckets),
            custom_clock: AtomicBool::new(false),
            pending_bytes: AtomicU64::new(0),
            pending_bucket: AtomicI64::new(UNSET_BUCKET),
            cached_db_window_bytes: AtomicU64::new(0),
            cached_bucket: AtomicI64::new(UNSET_BUCKET),
            last_flush_ms: AtomicU64::new(0),
            epoch: Instant::now(),
            flush_lock: std::sync::Mutex::new(()),
        }
    }

    #[inline]
    pub(crate) fn elapsed_ms(&self) -> u64 {
        self.epoch.elapsed().as_millis() as u64
    }

    fn apply_effective(&self, eq: EffectiveQuota) {
        self.limit_bytes.store(eq.limit_bytes, Ordering::Release);
        self.bucket_width_secs
            .store(eq.bucket_width_secs, Ordering::Release);
        self.window_buckets
            .store(eq.window_buckets, Ordering::Release);
        self.cached_bucket.store(UNSET_BUCKET, Ordering::Release);
        self.enabled.store(eq.enabled, Ordering::Release);
    }
}

#[derive(Clone)]
pub(crate) struct QuotaState {
    pub(crate) config: Arc<std::sync::RwLock<DownloadQuotaConfig>>,
    pub(crate) test_override: Arc<std::sync::Mutex<Option<QuotaTestOverride>>>,
    pub(crate) enforce_in_flight: Arc<AtomicBool>,
    pub(crate) fast: Arc<QuotaFastState>,
}

impl QuotaState {
    pub(crate) fn new(initial: DownloadQuotaConfig) -> Self {
        let eq = compute_effective_quota(&initial, None);
        Self {
            config: Arc::new(std::sync::RwLock::new(initial)),
            test_override: Arc::new(std::sync::Mutex::new(None)),
            enforce_in_flight: Arc::new(AtomicBool::new(false)),
            fast: Arc::new(QuotaFastState::new(eq)),
        }
    }

    fn sync_fast(&self) {
        let cfg = self.config.read().unwrap().clone();
        let ov = *self.test_override.lock().unwrap();
        self.fast.apply_effective(compute_effective_quota(&cfg, ov));
    }

    pub(crate) fn update_config(&self, cfg: DownloadQuotaConfig) {
        *self.config.write().unwrap() = cfg;
        self.sync_fast();
    }

    pub(crate) fn set_test_override(&self, limit_bytes: u64, window_secs: u64) {
        *self.test_override.lock().unwrap() = Some(QuotaTestOverride {
            limit_bytes,
            window_secs,
        });
        self.sync_fast();
    }

    pub(crate) fn clear_test_override(&self) {
        *self.test_override.lock().unwrap() = None;
        self.sync_fast();
    }

    pub(crate) fn mark_custom_clock(&self) {
        self.fast.custom_clock.store(true, Ordering::Release);
        self.fast.cached_bucket.store(UNSET_BUCKET, Ordering::Release);
    }
}
