//! Adaptive congestion control for HTTP `429 Too Many Requests` and `Retry-After`.
//!
//! Shared across all segment workers of a single download task:
//! - Parses `Retry-After` (delta-seconds or RFC 9110 HTTP-date) with safe caps and exponential fallback.
//! - Sets a shared backoff deadline (`not_before`) so all workers pause instead of hammering the origin.
//! - Applies AIMD concurrency control: halves `active_limit` (min 1) on 429 and parks surplus workers,
//!   then gradually restores `active_limit` (+1 per sustained healthy transfer window) up to `max_connections`.
//! - Maintains a separate generous 429 budget so cooperative rate-limit backoffs do not exhaust the
//!   short transient network retry counter while still terminating cleanly on permanent 429 responses.

use std::sync::{Arc, Mutex};
use std::time::SystemTime;
use tokio::sync::Notify;
use tokio::time::{Duration, Instant};
use tracing::{debug, info, warn};

use crate::error::{AdmError, Result};
use crate::http_date::parse_http_date;
use crate::rate_limiter::DownloadControl;

pub const MAX_RETRY_AFTER: Duration = Duration::from_secs(120);
pub const DEFAULT_FALLBACK_BACKOFF_MS: u64 = 500;
pub const MAX_FALLBACK_BACKOFF_MS: u64 = 30_000;
pub const DEFAULT_HEALTHY_WINDOW: Duration = Duration::from_millis(800);
pub const DEFAULT_MIN_HEALTHY_BYTES: u64 = 16 * 1024;
pub const DEFAULT_MAX_429_BUDGET: u32 = 24;

/// Parse an HTTP `Retry-After` header value against `now` (RFC 9110 §10.2.3).
/// Supports non-negative integer delta-seconds and HTTP-date formats, capped to `MAX_RETRY_AFTER`.
pub fn parse_retry_after_at(raw: &str, now: SystemTime) -> Option<Duration> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(secs) = trimmed.parse::<u64>() {
        return Some(Duration::from_secs(secs).min(MAX_RETRY_AFTER));
    }
    let target = parse_http_date(trimmed)?;
    match target.duration_since(now) {
        Ok(delta) => Some(delta.min(MAX_RETRY_AFTER)),
        Err(_) => Some(Duration::ZERO),
    }
}

/// Parse an HTTP `Retry-After` header value relative to `SystemTime::now()`.
pub fn parse_retry_after(raw: &str) -> Option<Duration> {
    parse_retry_after_at(raw, SystemTime::now())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CongestionStats {
    pub max_connections: usize,
    pub active_limit: usize,
    pub in_flight: usize,
    pub total_429_episodes: u32,
    pub min_observed_limit: usize,
    pub limit_restorations: u32,
}

#[derive(Debug)]
struct Inner {
    max_connections: usize,
    active_limit: usize,
    in_flight: usize,
    not_before: Option<Instant>,
    consecutive_429: u32,
    total_429_episodes: u32,
    max_429_budget: u32,
    healthy_window_start: Option<Instant>,
    healthy_bytes_in_window: u64,
    min_observed_limit: usize,
    limit_restorations: u32,
}

/// Per-task AIMD congestion controller coordinating backoff and active worker concurrency.
#[derive(Clone)]
pub struct AdaptiveCongestionController {
    inner: Arc<Mutex<Inner>>,
    notify: Arc<Notify>,
    healthy_window: Duration,
    min_healthy_bytes: u64,
}

/// RAII concurrency slot leased by a worker while performing a segment request.
pub struct CongestionPermit {
    controller: AdaptiveCongestionController,
}

impl Drop for CongestionPermit {
    fn drop(&mut self) {
        let mut st = self.controller.inner.lock().unwrap();
        st.in_flight = st.in_flight.saturating_sub(1);
        drop(st);
        self.controller.notify.notify_waiters();
    }
}

impl AdaptiveCongestionController {
    pub fn new(max_connections: usize) -> Self {
        Self::with_config(
            max_connections,
            DEFAULT_HEALTHY_WINDOW,
            DEFAULT_MIN_HEALTHY_BYTES,
            DEFAULT_MAX_429_BUDGET,
        )
    }

    pub fn with_config(
        max_connections: usize,
        healthy_window: Duration,
        min_healthy_bytes: u64,
        max_429_budget: u32,
    ) -> Self {
        let max_conns = max_connections.max(1);
        Self {
            inner: Arc::new(Mutex::new(Inner {
                max_connections: max_conns,
                active_limit: max_conns,
                in_flight: 0,
                not_before: None,
                consecutive_429: 0,
                total_429_episodes: 0,
                max_429_budget: max_429_budget.max(1),
                healthy_window_start: None,
                healthy_bytes_in_window: 0,
                min_observed_limit: max_conns,
                limit_restorations: 0,
            })),
            notify: Arc::new(Notify::new()),
            healthy_window,
            min_healthy_bytes,
        }
    }

    pub fn stats(&self) -> CongestionStats {
        let st = self.inner.lock().unwrap();
        CongestionStats {
            max_connections: st.max_connections,
            active_limit: st.active_limit,
            in_flight: st.in_flight,
            total_429_episodes: st.total_429_episodes,
            min_observed_limit: st.min_observed_limit,
            limit_restorations: st.limit_restorations,
        }
    }

    pub fn active_limit(&self) -> usize {
        self.inner.lock().unwrap().active_limit
    }

    pub fn not_before(&self) -> Option<Instant> {
        self.inner.lock().unwrap().not_before
    }

    pub fn wake_all(&self) {
        self.notify.notify_waiters();
    }

    /// Wait until any active shared backoff deadline expires (used by probe / single-stream retries).
    pub async fn wait_if_backed_off(&self, control: &DownloadControl) -> Result<()> {
        loop {
            let cancel_notified = control.cancelled_notified();
            tokio::pin!(cancel_notified);
            cancel_notified.as_mut().enable();
            if control.is_cancelled() {
                return Err(AdmError::Cancelled);
            }
            let deadline = {
                let st = self.inner.lock().unwrap();
                st.not_before.filter(|&d| Instant::now() < d)
            };
            let Some(until) = deadline else {
                return Ok(());
            };
            tokio::select! {
                _ = &mut cancel_notified => return Err(AdmError::Cancelled),
                _ = tokio::time::sleep_until(until) => {}
            }
        }
    }

    /// Acquire an active concurrency slot, honoring both the shared `not_before` backoff deadline
    /// and the current AIMD `active_limit`. Surplus workers park gracefully until concurrency
    /// opens up or all work finishes (returning `Ok(None)`).
    pub async fn acquire_permit(
        &self,
        control: &DownloadControl,
        has_work: impl Fn() -> bool,
        work_notify: &Notify,
    ) -> Result<Option<CongestionPermit>> {
        loop {
            // Register notifications before checking state to prevent lost wakeups.
            let cancel_notified = control.cancelled_notified();
            let c_notified = self.notify.notified();
            let w_notified = work_notify.notified();
            tokio::pin!(cancel_notified);
            tokio::pin!(c_notified);
            tokio::pin!(w_notified);
            cancel_notified.as_mut().enable();
            c_notified.as_mut().enable();
            w_notified.as_mut().enable();

            if control.is_cancelled() {
                return Err(AdmError::Cancelled);
            }
            if !has_work() {
                return Ok(None);
            }

            let wait_until = {
                let mut st = self.inner.lock().unwrap();
                let now = Instant::now();
                if let Some(deadline) = st.not_before {
                    if now < deadline {
                        Some(deadline)
                    } else {
                        st.not_before = None;
                        if st.in_flight < st.active_limit {
                            st.in_flight += 1;
                            return Ok(Some(CongestionPermit {
                                controller: self.clone(),
                            }));
                        }
                        None
                    }
                } else if st.in_flight < st.active_limit {
                    st.in_flight += 1;
                    return Ok(Some(CongestionPermit {
                        controller: self.clone(),
                    }));
                } else {
                    None
                }
            };

            if let Some(deadline) = wait_until {
                tokio::select! {
                    _ = &mut cancel_notified => return Err(AdmError::Cancelled),
                    _ = &mut w_notified => {
                        if !has_work() {
                            return Ok(None);
                        }
                    }
                    _ = tokio::time::sleep_until(deadline) => {}
                }
            } else {
                // Parked surplus worker: wait for permit release, AIMD restoration, or completion.
                tokio::select! {
                    _ = &mut cancel_notified => return Err(AdmError::Cancelled),
                    _ = &mut c_notified => {}
                    _ = &mut w_notified => {
                        if !has_work() {
                            return Ok(None);
                        }
                    }
                    _ = tokio::time::sleep(Duration::from_millis(80)) => {
                        if !has_work() {
                            return Ok(None);
                        }
                    }
                }
            }
        }
    }

    /// Record an HTTP `429 Too Many Requests` response, updating the shared backoff deadline and
    /// halving `active_limit` (down to 1). Returns `Err(AdmError::HttpStatus { status: 429 })`
    /// once the generous 429 retry budget is exhausted.
    pub fn on_rate_limited(
        &self,
        retry_after_header: Option<&str>,
        url: &str,
    ) -> Result<Duration> {
        let now = Instant::now();
        let parsed_delay = retry_after_header.and_then(parse_retry_after);

        let (delay, new_limit, episodes, exhausted) = {
            let mut st = self.inner.lock().unwrap();
            let in_existing_backoff = st.not_before.is_some_and(|d| now < d);

            let exp_step = if in_existing_backoff {
                st.consecutive_429.saturating_sub(1)
            } else {
                st.consecutive_429
            };
            let fallback_ms = (DEFAULT_FALLBACK_BACKOFF_MS << exp_step.min(6))
                .min(MAX_FALLBACK_BACKOFF_MS);
            let delay = parsed_delay.unwrap_or_else(|| Duration::from_millis(fallback_ms));

            if !in_existing_backoff {
                st.total_429_episodes += 1;
                st.consecutive_429 = st.consecutive_429.saturating_add(1);
                st.active_limit = (st.active_limit / 2).max(1);
                st.min_observed_limit = st.min_observed_limit.min(st.active_limit);
            }

            let candidate_deadline = now + delay;
            st.not_before = Some(match st.not_before {
                Some(existing) => existing.max(candidate_deadline),
                None => candidate_deadline,
            });
            // Reset healthy progress window on any 429 event.
            st.healthy_window_start = None;
            st.healthy_bytes_in_window = 0;

            let exhausted = st.total_429_episodes > st.max_429_budget;
            (delay, st.active_limit, st.total_429_episodes, exhausted)
        };

        self.notify.notify_waiters();

        if exhausted {
            warn!(
                url = %url,
                episodes,
                "429 Too Many Requests retry budget exhausted"
            );
            return Err(AdmError::HttpStatus {
                status: 429,
                url: url.to_string(),
            });
        }

        info!(
            url = %url,
            delay_ms = delay.as_millis() as u64,
            active_limit = new_limit,
            episodes,
            "HTTP 429 received; applying adaptive backoff and concurrency reduction"
        );
        Ok(delay)
    }

    /// Record successfully downloaded bytes. Once sustained healthy progress spans `healthy_window`
    /// with at least `min_healthy_bytes` and no 429s, increases `active_limit` by +1 up to `max_connections`.
    pub fn record_healthy_bytes(&self, bytes: u64) {
        if bytes == 0 {
            return;
        }
        let now = Instant::now();
        let restored_to = {
            let mut st = self.inner.lock().unwrap();
            if st.active_limit >= st.max_connections {
                st.consecutive_429 = 0;
                return;
            }
            if st.not_before.is_some_and(|d| now < d) {
                return;
            }
            st.not_before = None;
            let start = *st.healthy_window_start.get_or_insert(now);
            st.healthy_bytes_in_window = st.healthy_bytes_in_window.saturating_add(bytes);
            if now.duration_since(start) >= self.healthy_window
                && st.healthy_bytes_in_window >= self.min_healthy_bytes
            {
                st.active_limit = (st.active_limit + 1).min(st.max_connections);
                st.limit_restorations += 1;
                st.consecutive_429 = 0;
                st.healthy_window_start = Some(now);
                st.healthy_bytes_in_window = 0;
                Some(st.active_limit)
            } else {
                None
            }
        };

        if let Some(new_limit) = restored_to {
            debug!(
                active_limit = new_limit,
                "sustained healthy transfer; restored adaptive concurrency limit"
            );
            self.notify.notify_waiters();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::UNIX_EPOCH;

    #[test]
    fn parses_retry_after_delta_seconds_and_http_date() {
        let now = UNIX_EPOCH + Duration::from_secs(784_111_770);
        assert_eq!(parse_retry_after_at("2", now), Some(Duration::from_secs(2)));
        assert_eq!(parse_retry_after_at("0", now), Some(Duration::ZERO));
        assert_eq!(parse_retry_after_at("99999", now), Some(MAX_RETRY_AFTER));
        // Sun, 06 Nov 1994 08:49:37 GMT == 784_111_777 (7s in the future)
        assert_eq!(
            parse_retry_after_at("Sun, 06 Nov 1994 08:49:37 GMT", now),
            Some(Duration::from_secs(7))
        );
        // Past HTTP-date clamps to 0s
        let later = UNIX_EPOCH + Duration::from_secs(784_111_800);
        assert_eq!(
            parse_retry_after_at("Sun, 06 Nov 1994 08:49:37 GMT", later),
            Some(Duration::ZERO)
        );
        assert_eq!(parse_retry_after_at("garbage", now), None);
    }

    #[tokio::test]
    async fn shrinks_on_429_coalesces_same_wave_and_restores_on_healthy_window() {
        let ctl = AdaptiveCongestionController::with_config(
            4,
            Duration::from_millis(60),
            1024,
            5,
        );
        assert_eq!(ctl.active_limit(), 4);

        // First wave of 429 (e.g. 2 workers hit 429 nearly simultaneously) -> 4 -> 2, 1 episode
        let d1 = ctl.on_rate_limited(Some("1"), "http://ex/file").unwrap();
        assert_eq!(d1, Duration::from_secs(1));
        assert_eq!(ctl.active_limit(), 2);
        let _ = ctl.on_rate_limited(Some("1"), "http://ex/file").unwrap();
        assert_eq!(ctl.active_limit(), 2);
        assert_eq!(ctl.stats().total_429_episodes, 1);

        // Simulate zero-delay 429s after backoff clears
        let ctl2 = AdaptiveCongestionController::with_config(
            4,
            Duration::from_millis(40),
            1024,
            3,
        );
        ctl2.on_rate_limited(Some("0"), "http://ex/a").unwrap();
        assert_eq!(ctl2.active_limit(), 2);
        tokio::time::sleep(Duration::from_millis(5)).await;
        ctl2.on_rate_limited(Some("0"), "http://ex/a").unwrap();
        assert_eq!(ctl2.active_limit(), 1);

        // Sustained healthy progress gradually restores 1 -> 2 -> 3
        tokio::time::sleep(Duration::from_millis(5)).await;
        ctl2.record_healthy_bytes(512);
        tokio::time::sleep(Duration::from_millis(50)).await;
        ctl2.record_healthy_bytes(1024);
        assert_eq!(ctl2.active_limit(), 2);
        tokio::time::sleep(Duration::from_millis(50)).await;
        ctl2.record_healthy_bytes(2048);
        assert_eq!(ctl2.active_limit(), 3);
        assert_eq!(ctl2.stats().limit_restorations, 2);

        // Permanent 429 eventually exhausts budget cleanly
        ctl2.on_rate_limited(Some("0"), "http://ex/a").unwrap();
        tokio::time::sleep(Duration::from_millis(5)).await;
        let err = ctl2.on_rate_limited(Some("0"), "http://ex/a").unwrap_err();
        assert!(matches!(err, AdmError::HttpStatus { status: 429, .. }));
    }

    #[tokio::test]
    async fn wait_if_backed_off_exits_immediately_on_pre_or_concurrent_cancel() {
        let ctl = AdaptiveCongestionController::new(2);
        ctl.on_rate_limited(Some("60"), "http://ex/slow").unwrap();

        // Already-cancelled control must return immediately without sleeping 60s.
        let cancelled = DownloadControl::new(None);
        cancelled.cancel();
        let started = Instant::now();
        let err = ctl.wait_if_backed_off(&cancelled).await.unwrap_err();
        assert!(matches!(err, AdmError::Cancelled));
        assert!(started.elapsed() < Duration::from_secs(1));

        // Concurrent cancellation while waiting must also wake immediately.
        let race_ctl = DownloadControl::new(None);
        let race_clone = race_ctl.clone();
        let canceller = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(15)).await;
            race_clone.cancel();
        });
        let started2 = Instant::now();
        let err2 = ctl.wait_if_backed_off(&race_ctl).await.unwrap_err();
        canceller.await.unwrap();
        assert!(matches!(err2, AdmError::Cancelled));
        assert!(started2.elapsed() < Duration::from_secs(1));
    }
}
