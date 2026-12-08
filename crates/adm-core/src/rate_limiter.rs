use std::sync::Arc;
use tokio::sync::Mutex;
use tokio::time::{Duration, Instant};

/// Async Token-Bucket rate limiter shared across workers of a download task (or globally).
#[derive(Clone)]
pub struct TokenBucketLimiter {
    inner: Arc<Mutex<BucketState>>,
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
        let rate = rate_bps.filter(|&r| r > 0);
        let cap = rate.map(|r| (r as f64).max(16_384.0)).unwrap_or(0.0);
        Self {
            inner: Arc::new(Mutex::new(BucketState {
                rate_bps: rate,
                capacity: cap,
                tokens: cap,
                last_refill: Instant::now(),
            })),
        }
    }

    pub async fn set_rate(&self, rate_bps: Option<u64>) {
        let mut st = self.inner.lock().await;
        let rate = rate_bps.filter(|&r| r > 0);
        st.rate_bps = rate;
        st.capacity = rate.map(|r| (r as f64).max(16_384.0)).unwrap_or(0.0);
        st.tokens = st.tokens.min(st.capacity);
        st.last_refill = Instant::now();
    }

    /// Acquire permission to consume `bytes` from the network, sleeping smoothly if over budget.
    pub async fn acquire(&self, bytes: usize) {
        if bytes == 0 {
            return;
        }
        loop {
            let sleep_for = {
                let mut st = self.inner.lock().await;
                let Some(rate) = st.rate_bps else {
                    return;
                };
                let now = Instant::now();
                let elapsed = now.duration_since(st.last_refill).as_secs_f64();
                st.tokens = (st.tokens + elapsed * rate as f64).min(st.capacity);
                st.last_refill = now;

                let needed = bytes as f64;
                if st.tokens >= needed || st.tokens >= st.capacity {
                    st.tokens -= needed;
                    return;
                }
                let deficit = needed - st.tokens;
                Duration::from_secs_f64((deficit / rate as f64).max(0.005))
            };
            tokio::time::sleep(sleep_for).await;
        }
    }
}
