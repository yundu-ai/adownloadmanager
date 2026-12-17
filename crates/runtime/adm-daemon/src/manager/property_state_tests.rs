//! Stateful `DownloadManager` property-based tests (P-03, P-32, P-33, P-34, P-35).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use adm_core::auth::crypto::base64_encode;
use adm_ipc::{
    ConflictPolicy, GrabberProjectConfigDto, GrabberProjectStatusDto, OfferDownloadRequest,
    QueueCompletionAction, QueueScheduleDto, SiteLogin, TaskStatusDto, MAIN_QUEUE_ID,
    REDACTED_SECRET,
};
use adm_media::RemuxBackend;
use adm_platform::FakeOsPlatform;
use adm_store::TaskStore;
use proptest::prelude::*;

use super::clock::ClockTime;
use super::grabber::GrabberEntry;
use super::refresh::RefreshCompletionInput;
use super::{DownloadManager, TaskEntry};

fn make_test_manager() -> (DownloadManager, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "adm_prop_test_{}_{}",
        std::process::id(),
        uuid::Uuid::new_v4()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let store = TaskStore::open_in_memory().unwrap();
    let mgr = DownloadManager::with_platform(
        dir.clone(),
        "test-token".into(),
        0,
        store,
        Arc::new(FakeOsPlatform::new()),
    )
    .unwrap();
    (mgr, dir)
}

fn make_task_entry(
    task_id: &str,
    queue_id: &str,
    status: &str,
    task_kind: &str,
    output_path: &PathBuf,
) -> TaskEntry {
    TaskEntry {
        status: TaskStatusDto {
            task_id: task_id.into(),
            url: format!("https://cdn.example.com/{task_id}.bin"),
            filename: format!("{task_id}.bin"),
            output_path: output_path.display().to_string(),
            category: "General".into(),
            queue_id: queue_id.into(),
            queue_order: 0,
            task_kind: task_kind.into(),
            downloaded_bytes: 0,
            total_bytes: Some(1024),
            speed_bps: 0,
            active_workers: 0,
            total_splits: 1,
            status: status.into(),
            speed_limit_bps: None,
            completion_action: Default::default(),
            created_at: 100,
            last_attempt_at: None,
            retry_count: 0,
            ignore_quota: false,
            force_sync_without_validator: false,
            is_live_recording: false,
            recorded_duration_secs: 0,
            server_last_modified: None,
            referer: None,
            description: None,
            expected_checksum: None,
            actual_checksum: None,
            checksum_status: None,
            post_process_result: None,
            awaiting_address_refresh: false,
            headers: HashMap::new(),
            segments: vec![],
            protocol_label: None,
            probe_summary: None,
            trace_logs: vec![],
        },
        headers: HashMap::new(),
        method: "GET".into(),
        post_body_b64: None,
        proxy_override: None,
        max_connections: 1,
        explicit_max_connections: None,
        speed_limit_bps: None,
        conflict_policy: None,
        explicit_filename: true,
        remux_backend: RemuxBackend::Auto,
        media_selection: None,
        subtitle_attachments: None,
        open_publish_draft_on_complete: false,
        server_last_modified: None,
        server_etag: None,
        next_retry_at: None,
        created_at: 100,
        launch_id: 0,
        quota_exempt: Arc::new(AtomicBool::new(false)),
        live_bytes: Arc::new(AtomicU64::new(0)),
        control: None,
        media_cancel: None,
        abort_handles: vec![],
    }
}

fn arb_task_status() -> impl Strategy<Value = &'static str> {
    prop_oneof![
        Just("completed"),
        Just("completed_renamed"),
        Just("skipped"),
        Just("downloading"),
        Just("queued"),
        Just("paused"),
        Just("failed"),
        Just("conflict"),
        Just("quota_paused"),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    // P-03: SiteLogin redacted secret restoration matches (pattern, path_prefix, protocol, username)
    // without cross-protocol password leakage.
    #[test]
    fn property_p03_site_login_redacted_restoration_no_cross_protocol_leak(
        pattern in "[a-z]{2,8}\\.example\\.com",
        user in "[a-z]{2,10}",
        http_pass in "[A-Za-z0-9!@#]{4,16}",
        ftp_pass in "[A-Za-z0-9!@#]{4,16}",
    ) {
        prop_assume!(http_pass != ftp_pass);
        prop_assume!(http_pass != REDACTED_SECRET && ftp_pass != REDACTED_SECRET);

        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let (mgr, dir) = make_test_manager();

        rt.block_on(async {
            let mut initial = mgr.settings().await;
            initial.site_logins = vec![
                SiteLogin {
                    pattern: pattern.clone(),
                    path_prefix: "/files".into(),
                    protocol: "http".into(),
                    username: user.clone(),
                    password: http_pass.clone(),
                    domain: None,
                },
                SiteLogin {
                    pattern: pattern.clone(),
                    path_prefix: "/files".into(),
                    protocol: "ftp".into(),
                    username: user.clone(),
                    password: ftp_pass.clone(),
                    domain: None,
                },
            ];
            mgr.apply_settings(initial).await.unwrap();

            // Client sends back redacted placeholders + an unrelated "all" protocol entry with placeholder.
            let mut redacted = mgr.settings().await;
            for login in &mut redacted.site_logins {
                login.password = REDACTED_SECRET.into();
            }
            redacted.site_logins.push(SiteLogin {
                pattern: pattern.clone(),
                path_prefix: "/files".into(),
                protocol: "all".into(),
                username: user.clone(),
                password: REDACTED_SECRET.into(),
                domain: None,
            });
            mgr.apply_settings(redacted).await.unwrap();

            let stored = mgr.settings().await;
            assert_eq!(stored.site_logins[0].password, http_pass);
            assert_eq!(stored.site_logins[1].password, ftp_pass);
            // Cross-protocol entry must NOT steal either http or ftp password.
            assert_eq!(stored.site_logins[2].password, REDACTED_SECRET);
        });
        let _ = std::fs::remove_dir_all(&dir);
    }

    // P-32: Queue completion predicate triggers iff >= 1 completed task AND no active/queued/paused/failed/conflict tasks.
    #[test]
    fn property_p32_queue_completion_predicate(
        statuses in prop::collection::vec(arb_task_status(), 1..8),
    ) {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let (mgr, dir) = make_test_manager();

        let expected = statuses.iter().any(|s| s.starts_with("completed"))
            && statuses.iter().all(|s| s.starts_with("completed") || *s == "skipped");

        let triggered = rt.block_on(async {
            {
                let mut qg = mgr.queues.write().await;
                if let Some(q) = qg.get_mut(MAIN_QUEUE_ID) {
                    q.completion_action = QueueCompletionAction::Sleep;
                }
            }
            mgr.set_power_countdown_secs(30);
            {
                let mut tg = mgr.tasks.write().await;
                for (idx, st) in statuses.iter().enumerate() {
                    let tid = format!("t_{idx}");
                    let path = dir.join(format!("{tid}.bin"));
                    tg.insert(tid.clone(), make_task_entry(&tid, MAIN_QUEUE_ID, st, "file", &path));
                }
            }

            mgr.check_queue_completion_action(MAIN_QUEUE_ID).await;

            let mut pending = mgr.pending_power_actions.lock().unwrap();
            let did_trigger = !pending.is_empty();
            for act in pending.values() {
                act.cancel_flag.store(true, Ordering::SeqCst);
            }
            pending.clear();
            did_trigger
        });

        let _ = std::fs::remove_dir_all(&dir);
        prop_assert_eq!(triggered, expected);
    }

    // P-32: Schedule edge deduplication fires at most once per (kind, queue_id, minute_epoch).
    #[test]
    fn property_p32_schedule_edge_dedup(
        weekday in 0u8..7,
        hour in 0u8..24,
        minute in 0u8..60,
        minute_epoch in 10_000i64..500_000,
        is_start in any::<bool>(),
    ) {
        let (mgr, dir) = make_test_manager();
        let hhmm = format!("{hour:02}:{minute:02}");
        let sched = QueueScheduleDto {
            start_enabled: true,
            start_time: hhmm.clone(),
            stop_enabled: true,
            stop_time: hhmm.clone(),
            recurring: true,
            days_mask: 1u8 << weekday,
            ..Default::default()
        };
        let now = ClockTime {
            year: 2026,
            month: 6,
            day: 15,
            weekday,
            hour,
            minute,
            minute_epoch,
        };
        let kind = if is_start { "start" } else { "stop" };
        let other_kind = if is_start { "stop" } else { "start" };

        prop_assert!(mgr.try_fire_schedule_edge(MAIN_QUEUE_ID, kind, &sched, &hhmm, now));
        prop_assert!(!mgr.try_fire_schedule_edge(MAIN_QUEUE_ID, kind, &sched, &hhmm, now));
        // Opposite edge kind at the same minute_epoch is independent.
        prop_assert!(mgr.try_fire_schedule_edge(MAIN_QUEUE_ID, other_kind, &sched, &hhmm, now));
        // Next matching epoch fires again.
        let later = ClockTime { minute_epoch: minute_epoch + 1440, ..now };
        prop_assert!(mgr.try_fire_schedule_edge(MAIN_QUEUE_ID, kind, &sched, &hhmm, later));

        let _ = std::fs::remove_dir_all(&dir);
    }

    // P-33: Grabber run_id generation guard makes stale r != current_run_id updates/finishes strict no-ops.
    #[test]
    fn property_p33_grabber_run_id_generation_guard(
        current_run_id in any::<u64>(),
        stale_run_id in any::<u64>(),
        initial_pages in 0usize..500,
        stale_pages in 0usize..500,
        fresh_pages in 0usize..500,
    ) {
        prop_assume!(stale_run_id != current_run_id);

        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let (mgr, dir) = make_test_manager();

        rt.block_on(async {
            let pid = "proj_prop".to_string();
            let mut cfg = GrabberProjectConfigDto::default();
            cfg.project_id = pid.clone();
            mgr.grabber_projects.write().await.insert(
                pid.clone(),
                GrabberEntry {
                    status: GrabberProjectStatusDto {
                        config: cfg,
                        state: "crawling".into(),
                        pages_crawled: initial_pages,
                        resources: vec![],
                    },
                    cancel: Some(Arc::new(AtomicBool::new(false))),
                    run_id: current_run_id,
                },
            );

            mgr.update_grabber_progress(&pid, stale_run_id, stale_pages, vec![]).await;
            mgr.finish_grabber(&pid, stale_run_id, "completed".into(), stale_pages, vec![]).await;
            {
                let g = mgr.grabber_projects.read().await;
                let entry = g.get(&pid).unwrap();
                assert_eq!(entry.status.state, "crawling");
                assert_eq!(entry.status.pages_crawled, initial_pages);
                assert!(entry.cancel.is_some());
            }

            mgr.update_grabber_progress(&pid, current_run_id, fresh_pages, vec![]).await;
            {
                let g = mgr.grabber_projects.read().await;
                assert_eq!(g.get(&pid).unwrap().status.pages_crawled, fresh_pages);
            }
            mgr.finish_grabber(&pid, current_run_id, "completed".into(), fresh_pages, vec![]).await;
            {
                let g = mgr.grabber_projects.read().await;
                let entry = g.get(&pid).unwrap();
                assert_eq!(entry.status.state, "completed");
                assert!(entry.cancel.is_none());
            }
        });

        let _ = std::fs::remove_dir_all(&dir);
    }

    // P-34: Address Refresh isolates file vs media kinds, rejects invalid base64, and clears old body on GET.
    #[test]
    fn property_p34_address_refresh_isolation_and_payload_consistency(
        is_media_task in any::<bool>(),
        slug in "[a-z0-9]{3,12}",
        old_body in "[a-z0-9=]{4,24}",
    ) {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let (mgr, dir) = make_test_manager();

        rt.block_on(async {
            let tid = format!("refresh_{slug}");
            let task_kind = if is_media_task { "media" } else { "file" };
            let path = dir.join(format!("{tid}.bin"));
            let mut entry = make_task_entry(&tid, MAIN_QUEUE_ID, "paused", task_kind, &path);
            entry.method = "POST".into();
            entry.post_body_b64 = Some(base64_encode(old_body.as_bytes()));
            let original_url = entry.status.url.clone();
            mgr.tasks.write().await.insert(tid.clone(), entry);

            mgr.begin_address_refresh(&tid).await.unwrap();

            // 1. Opposite-kind offer must NOT consume the active refresh session.
            let opposite_url = if is_media_task {
                format!("https://cdn.example.com/{slug}.zip")
            } else {
                format!("https://cdn.example.com/{slug}/master.m3u8")
            };
            let _ = mgr
                .handle_offer_download(OfferDownloadRequest {
                    url: opposite_url,
                    final_url: None,
                    filename: Some(format!("{slug}.dat")),
                    headers: HashMap::new(),
                    referer: None,
                    cookies: None,
                    user_agent: None,
                    method: Some("GET".into()),
                    post_body_b64: None,
                    proxy_override: None,
                    category: None,
                    subdirectory: None,
                    mime: None,
                    file_size: None,
                    browser_download_id: None,
                    remux_backend: None,
                    media_selection: None,
                    plugin_metadata: Default::default(),
                })
                .await;
            assert_eq!(
                mgr.active_refresh_target().await,
                Some((tid.clone(), task_kind.to_string()))
            );
            assert_eq!(mgr.tasks.read().await.get(&tid).unwrap().status.url, original_url);

            // 2. Invalid base64 is rejected without mutating task state.
            let err = mgr
                .complete_address_refresh(RefreshCompletionInput {
                    task_id: tid.clone(),
                    new_url: format!("https://cdn2.example.com/{slug}.bin"),
                    headers: HashMap::new(),
                    referer: None,
                    cookies: None,
                    user_agent: None,
                    method: Some("POST".into()),
                    post_body_b64: Some("!!!not-valid-base64@@@".into()),
                })
                .await;
            assert!(err.is_err());
            assert_eq!(mgr.tasks.read().await.get(&tid).unwrap().status.url, original_url);

            // 3. Switching to GET without post_body_b64 clears the old POST body.
            // Keep queue stopped so resume_task stays queued without spawning network I/O.
            if let Some(q) = mgr.queues.write().await.get_mut(MAIN_QUEUE_ID) {
                q.running = false;
            }
            let new_url = format!("https://cdn3.example.com/{slug}.bin");
            let ok = mgr
                .complete_address_refresh(RefreshCompletionInput {
                    task_id: tid.clone(),
                    new_url: new_url.clone(),
                    headers: HashMap::new(),
                    referer: None,
                    cookies: None,
                    user_agent: None,
                    method: Some("GET".into()),
                    post_body_b64: None,
                })
                .await;
            assert_eq!(ok, Ok(tid.clone()));
            let guard = mgr.tasks.read().await;
            let refreshed = guard.get(&tid).unwrap();
            assert_eq!(refreshed.status.url, new_url);
            assert_eq!(refreshed.method, "GET");
            assert_eq!(refreshed.post_body_b64, None);
        });

        let _ = std::fs::remove_dir_all(&dir);
    }

    // P-35 (stateful): ConflictPolicy::Ask is always rejected by resolve_conflict without mutating task state.
    #[test]
    fn property_p35_conflict_policy_ask_guard(status in arb_task_status()) {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let (mgr, dir) = make_test_manager();

        rt.block_on(async {
            let tid = "conflict_task".to_string();
            let path = dir.join("conflict.bin");
            mgr.tasks.write().await.insert(
                tid.clone(),
                make_task_entry(&tid, MAIN_QUEUE_ID, status, "file", &path),
            );

            let resolved = mgr.resolve_conflict(&tid, ConflictPolicy::Ask).await;
            assert!(!resolved);
            let guard = mgr.tasks.read().await;
            let entry = guard.get(&tid).unwrap();
            assert_eq!(entry.status.status, status);
            assert_eq!(entry.conflict_policy, None);
        });

        let _ = std::fs::remove_dir_all(&dir);
    }
}
