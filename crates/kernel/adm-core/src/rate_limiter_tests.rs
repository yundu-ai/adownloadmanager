use crate::rate_limiter::{DownloadControl, TokenBucketLimiter};
use tokio::time::{sleep, Duration, Instant};

#[tokio::test]
async fn shared_global_bucket_caps_combined_rate_across_concurrent_controls() {
    let global = TokenBucketLimiter::new(Some(64 * 1024)); // 64 KiB/s shared total
    let c1 = DownloadControl::with_global_limiter(Some(global.clone()), None);
    let c2 = DownloadControl::with_global_limiter(Some(global), None);

    let start = Instant::now();
    let h1 = tokio::spawn(async move {
        for _ in 0..8 {
            c1.acquire_rate(8 * 1024).await; // 64 KiB
        }
    });
    let h2 = tokio::spawn(async move {
        for _ in 0..8 {
            c2.acquire_rate(8 * 1024).await; // 64 KiB
        }
    });
    h1.await.unwrap();
    h2.await.unwrap();
    let elapsed = start.elapsed();

    // 128 KiB total at 64 KiB/s shared => ~1.8s–2.1s (never ~1.0s as if unshared).
    assert!(
        elapsed >= Duration::from_millis(1650),
        "shared global bucket finished too quickly: {elapsed:?}"
    );
}

#[tokio::test]
async fn two_tier_control_enforces_lower_per_task_cap_below_global() {
    let global = TokenBucketLimiter::new(Some(256 * 1024)); // 256 KiB/s global
    let slow = DownloadControl::with_global_limiter(Some(global.clone()), Some(32 * 1024));
    let fast = DownloadControl::with_global_limiter(Some(global), None);

    let start = Instant::now();
    let h_slow = tokio::spawn(async move {
        for _ in 0..8 {
            slow.acquire_rate(8 * 1024).await; // 64 KiB @ 32 KiB/s => ~1.8s+
        }
        start.elapsed()
    });
    let h_fast = tokio::spawn(async move {
        for _ in 0..8 {
            fast.acquire_rate(8 * 1024).await; // 64 KiB @ 256 KiB/s => < 0.4s
        }
        start.elapsed()
    });

    let slow_dur = h_slow.await.unwrap();
    let fast_dur = h_fast.await.unwrap();
    assert!(fast_dur < Duration::from_millis(600), "fast task took {fast_dur:?}");
    assert!(
        slow_dur >= Duration::from_millis(1500),
        "per-task capped task finished too fast: {slow_dur:?}"
    );
}

#[tokio::test]
async fn disabling_limiter_wakes_sleeping_acquire_immediately() {
    let limiter = TokenBucketLimiter::new(Some(4 * 1024)); // very slow: 4 KiB/s
    assert!(limiter.is_enabled());
    // Drain initial tokens
    limiter.acquire(8 * 1024).await;

    let bg = limiter.clone();
    let start = Instant::now();
    let waiter = tokio::spawn(async move {
        // Would normally sleep ~2s+ at 4 KiB/s
        bg.acquire(16 * 1024).await;
    });

    sleep(Duration::from_millis(80)).await;
    limiter.set_enabled(false);
    assert!(!limiter.is_enabled());

    waiter.await.unwrap();
    let elapsed = start.elapsed();
    assert!(
        elapsed < Duration::from_millis(500),
        "disabling limiter should immediately wake sleeping acquire, took {elapsed:?}"
    );
}

#[tokio::test]
async fn set_rate_toggles_atomic_fastpath_and_wakes_sleepers() {
    let limiter = TokenBucketLimiter::new(None);
    // Unlimited fastpath completes immediately.
    let t0 = Instant::now();
    for _ in 0..1_000 {
        limiter.acquire(16 * 1024).await;
    }
    assert!(t0.elapsed() < Duration::from_millis(50));

    // Dynamically enabling a tight rate limit enforces throttling.
    limiter.set_rate(Some(4 * 1024)).await;
    limiter.acquire(8 * 1024).await; // drain initial tokens

    let bg = limiter.clone();
    let start = Instant::now();
    let waiter = tokio::spawn(async move {
        bg.acquire(16 * 1024).await;
    });

    sleep(Duration::from_millis(60)).await;
    // Clearing rate limit (Some(0) == unlimited) wakes sleeper and re-enables fastpath.
    limiter.set_rate(Some(0)).await;
    waiter.await.unwrap();
    assert!(
        start.elapsed() < Duration::from_millis(500),
        "clearing rate limit should immediately wake sleeping acquire"
    );
}
