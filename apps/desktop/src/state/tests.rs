use super::*;
use adm_ipc::{
    DuplicateUrlAction, GrabberProjectConfigDto, MessageBody, OfferAction, QueueCompletionAction,
    QueueScheduleDto, QueueType, SegmentDto,
};

fn sample_task(
    id: &str,
    filename: &str,
    status: &str,
    downloaded: u64,
    total: Option<u64>,
    speed: u64,
    category: &str,
    queue_id: &str,
    created_at: i64,
) -> TaskStatusDto {
    TaskStatusDto {
        task_id: id.into(),
        url: format!("https://cdn.example.com/{filename}"),
        filename: filename.into(),
        output_path: format!("/tmp/{category}/{filename}"),
        category: category.into(),
        queue_id: queue_id.into(),
        queue_order: 0,
        task_kind: "file".into(),
        downloaded_bytes: downloaded,
        total_bytes: total,
        speed_bps: speed,
        active_workers: if speed > 0 { 4 } else { 0 },
        total_splits: 4,
        status: status.into(),
        speed_limit_bps: None,
        completion_action: Default::default(),
        created_at,
        last_attempt_at: Some(created_at + 10),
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
        segments: Vec::new(),
        protocol_label: None,
        probe_summary: None,
        trace_logs: vec![],
    }
}

#[test]
fn apply_message_hydrates_all_daemon_snapshots_and_live_broadcasts() {
    let mut state = DesktopState::default();

    // Welcome sets connected state & daemon version
    state.apply_message(MessageBody::Welcome {
        protocol_version: 1,
        daemon_version: "0.2.0".into(),
        ws_url: "ws://127.0.0.1:17890".into(),
        auth_token: "tok".into(),
        capture_extensions: vec![],
        excluded_domains: vec![],
        site_rules: vec![],
        capture_rules: vec![],
        media_auto_best_quality: false,
        force_capture_hotkey: "Alt+Shift".into(),
        bypass_capture_hotkey: "Alt".into(),
        media_panel: Default::default(),
        subtitle_preferences: Default::default(),
    });
    assert_eq!(state.connection.status, ConnectionStatus::Connected);
    assert_eq!(state.connection.daemon_version, "0.2.0");

    // TaskList & incremental TaskProgress
    state.apply_message(MessageBody::TaskList {
        tasks: vec![sample_task(
            "t1",
            "ubuntu.iso",
            "downloading",
            500,
            Some(1000),
            250,
            "Programs",
            "main",
            100,
        )],
    });
    assert_eq!(state.tasks.len(), 1);
    assert_eq!(state.total_speed_bps(), 250);
    assert_eq!(state.aggregate_active_progress(), Some(0.5));

    let out = state.apply_message(MessageBody::TaskProgress {
        task_id: "t1".into(),
        url: "https://cdn.example.com/ubuntu.iso".into(),
        filename: "ubuntu.iso".into(),
        output_path: "/tmp/Programs/ubuntu.iso".into(),
        downloaded_bytes: 900,
        total_bytes: Some(1000),
        speed_bps: 400,
        active_workers: 4,
        total_splits: 4,
        status: "downloading".into(),
        is_live_recording: false,
        recorded_duration_secs: 0,
        segments: vec![SegmentDto {
            id: 0,
            start: 0,
            current: 900,
            end: 999,
            state: "active".into(),
            detail_state: "receiving".into(),
            downloaded_bytes: 900,
            speed_bps: 400,
            stolen_from: None,
            worker_id: None,
        }],
    });
    assert!(!out.needs_task_list_refresh);
    assert_eq!(state.tasks["t1"].downloaded_bytes, 900);
    assert_eq!(state.tasks["t1"].segments.len(), 1);

    // Unseen task in TaskProgress creates entry and requests full TaskList refresh
    let out_new = state.apply_message(MessageBody::TaskProgress {
        task_id: "t2".into(),
        url: "https://cdn.example.com/new.zip".into(),
        filename: "new.zip".into(),
        output_path: String::new(),
        downloaded_bytes: 10,
        total_bytes: Some(100),
        speed_bps: 10,
        active_workers: 1,
        total_splits: 1,
        status: "downloading".into(),
        is_live_recording: false,
        recorded_duration_secs: 0,
        segments: vec![],
    });
    assert!(out_new.needs_task_list_refresh);
    assert!(state.tasks.contains_key("t2"));

    // Queues, Categories, Settings, Quota
    state.apply_message(MessageBody::QueueList {
        queues: vec![
            QueueDto {
                queue_id: "main".into(),
                name: "Main Queue".into(),
                queue_type: QueueType::Download,
                max_concurrent: 4,
                running: true,
                sync_interval_mins: 60,
                retry_interval_secs: 30,
                max_retries: 5,
                schedule: QueueScheduleDto::default(),
                completion_action: QueueCompletionAction::None,
                completion_command: None,
                force_shutdown: false,
            },
            QueueDto {
                queue_id: "sync-docs".into(),
                name: "Docs Sync".into(),
                queue_type: QueueType::Sync,
                max_concurrent: 2,
                running: false,
                sync_interval_mins: 30,
                retry_interval_secs: 30,
                max_retries: 5,
                schedule: QueueScheduleDto {
                    start_enabled: true,
                    start_time: "03:00".into(),
                    ..Default::default()
                },
                completion_action: QueueCompletionAction::None,
                completion_command: None,
                force_shutdown: false,
            },
        ],
    });
    assert_eq!(state.queues.len(), 2);

    state.apply_message(MessageBody::CategoryList {
        categories: vec![CategoryRule {
            id: "video".into(),
            name: "Video".into(),
            extensions: vec!["mp4".into()],
            domain_patterns: vec![],
            save_dir: "/tmp/Video".into(),
            sort_order: 1,
        }],
    });
    assert_eq!(state.categories.len(), 1);

    let mut cfg = AppSettings::default();
    cfg.language = "en".into();
    cfg.speed_limiter_enabled = true;
    cfg.global_speed_limit_kbps = 2048;
    state.apply_message(MessageBody::SettingsSnapshot {
        settings: cfg,
        resolved_proxy: "direct".into(),
    });
    assert_eq!(state.ui.language, Language::En);
    assert_eq!(state.resolved_proxy, "direct");
    assert!(state.settings.speed_limiter_enabled);

    state.apply_message(MessageBody::QuotaStatus {
        enabled: true,
        used_bytes: 400 * 1024 * 1024,
        limit_bytes: 500 * 1024 * 1024,
        remaining_bytes: 100 * 1024 * 1024,
        window_secs: 3600,
        reset_in_secs: 600,
        quota_paused_task_ids: vec!["t1".into()],
    });
    let quota = state.quota.as_ref().unwrap();
    assert!(quota.has_paused_tasks());
    assert!((quota.usage_ratio() - 0.8).abs() < 1e-6);

    // Grabber projects & templates
    state.apply_message(MessageBody::GrabberProjectUpdate {
        project: GrabberProjectStatusDto {
            config: GrabberProjectConfigDto {
                project_id: "g1".into(),
                name: "Rust Book".into(),
                start_url: "https://doc.rust-lang.org/book/".into(),
                ..Default::default()
            },
            state: "idle".into(),
            pages_crawled: 12,
            resources: vec![],
        },
    });
    state.apply_message(MessageBody::GrabberTemplatesList {
        templates: vec![GrabberTemplateDto {
            template_id: "tpl-mirror".into(),
            name: "Offline Mirror".into(),
            is_builtin: true,
            config_json: "{}".into(),
            updated_at: 0,
        }],
    });
    assert_eq!(state.grabber_projects.len(), 1);
    assert_eq!(state.grabber_templates.len(), 1);

    // Offers, Duplicate URLs, Power countdown, FocusGui
    state.apply_message(MessageBody::DownloadOfferPending {
        offer: DownloadOfferDto {
            offer_id: "off-1".into(),
            browser_download_id: Some(7),
            url: "https://example.com/app.dmg".into(),
            filename: "app.dmg".into(),
            mime: None,
            file_size: Some(42),
            supports_range: Some(true),
            category: "Programs".into(),
            save_dir: "/tmp".into(),
            queue_id: "main".into(),
            conflict_policy: Default::default(),
            referer: None,
            method: "GET".into(),
            created_at: 1,
            prefetched_bytes: 0,
            prefetch_status: None,
            is_media_stream: false,
            media_mode: None,
            plugin_metadata: Default::default(),
        },
    });
    assert_eq!(state.pending_offers.len(), 1);
    let offer_resolved = state.apply_message(MessageBody::DownloadOfferResolved {
        offer_id: "off-1".into(),
        browser_download_id: Some(7),
        accepted: true,
        action: OfferAction::StartNow,
        task_id: Some("t3".into()),
        reason: None,
    });
    assert!(state.pending_offers.is_empty());
    assert!(offer_resolved.needs_task_list_refresh);

    state.apply_message(MessageBody::DuplicateUrlDetected {
        pending_id: "dup-1".into(),
        url: "https://example.com/a.zip".into(),
        existing_task_id: "t1".into(),
        existing_filename: "a.zip".into(),
        existing_status: "completed".into(),
        existing_output_path: "/tmp/a.zip".into(),
        suggested_filename: "a (1).zip".into(),
        browser_download_id: None,
    });
    assert_eq!(state.pending_duplicates.len(), 1);
    state.apply_message(MessageBody::DuplicateUrlResolved {
        pending_id: "dup-1".into(),
        action: DuplicateUrlAction::Cancel,
        task_id: None,
    });
    assert!(state.pending_duplicates.is_empty());

    state.apply_message(MessageBody::PowerActionCountdown {
        countdown_id: "pwr-1".into(),
        source: "Main Queue".into(),
        action: QueueCompletionAction::Shutdown,
        remaining_secs: 30,
    });
    assert_eq!(state.power_countdown.as_ref().unwrap().remaining_secs, 30);
    state.apply_message(MessageBody::PowerActionCancelled {
        countdown_id: "pwr-1".into(),
    });
    assert!(state.power_countdown.is_none());

    let focus_out = state.apply_message(MessageBody::FocusGui);
    assert!(focus_out.focus_window);
    assert_eq!(state.ui.focus_requested_seq, 1);
}

#[test]
fn filters_sorts_counts_and_multi_selects_tasks_accurately() {
    let mut state = DesktopState::default();
    state.apply_message(MessageBody::TaskList {
        tasks: vec![
            sample_task("t1", "alpha.mp4", "downloading", 300, Some(1000), 100, "Video", "main", 10),
            sample_task("t2", "beta.zip", "queued", 0, Some(2000), 0, "Compressed", "night", 20),
            sample_task("t3", "gamma.pdf", "completed", 500, Some(500), 0, "Documents", "main", 30),
            sample_task("t4", "delta.iso", "quota_paused", 100, Some(4000), 0, "Programs", "night", 40),
        ],
    });

    let counts = state.sidebar_counts();
    assert_eq!(counts.all, 4);
    assert_eq!(counts.active, 1);
    assert_eq!(counts.queued, 1);
    assert_eq!(counts.completed, 1);
    assert_eq!(counts.paused, 1);
    assert_eq!(counts.by_category.get("Video"), Some(&1));
    assert_eq!(counts.by_queue.get("night"), Some(&2));

    // Filter by queue + search query
    state.filter = SidebarFilter::Queue("night".into());
    assert_eq!(state.visible_tasks().len(), 2);
    state.search_query = "iso".into();
    let vis = state.visible_tasks();
    assert_eq!(vis.len(), 1);
    assert_eq!(vis[0].task_id, "t4");

    // Reset filter and sort by filename ascending
    state.filter = SidebarFilter::All;
    state.search_query.clear();
    state.toggle_sort(SortColumn::Filename);
    let names: Vec<&str> = state
        .visible_tasks()
        .into_iter()
        .map(|t| t.filename.as_str())
        .collect();
    assert_eq!(names, vec!["alpha.mp4", "beta.zip", "delta.iso", "gamma.pdf"]);

    // Range selection across visible tasks
    state.select_single("t1");
    state.select_range_in_visible("t4");
    assert_eq!(state.selected_ids, vec!["t1", "t2", "t4"]);

    // Toggle deselects single item and updates inspector target
    state.toggle_select("t4");
    assert_eq!(state.selected_ids, vec!["t1", "t2"]);
    assert_eq!(state.active_inspector_id.as_deref(), Some("t2"));

    state.select_all_visible();
    assert_eq!(state.selected_ids.len(), 4);
    state.clear_selection();
    assert!(state.selected_ids.is_empty());
    assert!(state.active_inspector_id.is_none());
}

#[test]
fn enforces_completed_task_download_queue_move_guard_and_13_column_sorting() {
    let dl_queue = QueueDto {
        queue_id: "main".into(),
        name: "Main Queue".into(),
        queue_type: QueueType::Download,
        max_concurrent: 4,
        running: true,
        sync_interval_mins: 60,
        retry_interval_secs: 30,
        max_retries: 5,
        schedule: QueueScheduleDto::default(),
        completion_action: QueueCompletionAction::None,
        completion_command: None,
        force_shutdown: false,
    };
    let sync_queue = QueueDto {
        queue_id: "sync-1".into(),
        name: "Nightly Sync".into(),
        queue_type: QueueType::Sync,
        ..dl_queue.clone()
    };

    let mut completed = sample_task("c1", "done.zip", "completed", 100, Some(100), 0, "Docs", "main", 50);
    completed.referer = Some("https://z-site.example/page".into());
    completed.description = Some("Beta release".into());
    completed.output_path = "/srv/z-dir/done.zip".into();

    let mut active = sample_task("a1", "live.mp4", "downloading", 40, Some(100), 500, "Video", "main", 20);
    active.referer = Some("https://a-site.example/page".into());
    active.description = Some("Alpha stream".into());
    active.output_path = "/srv/a-dir/live.mp4".into();

    // Domain rule: completed tasks can ONLY move into Sync Queues, NEVER into Download Queues
    assert!(!can_move_task_to_queue(&completed, &dl_queue));
    assert!(can_move_task_to_queue(&completed, &sync_queue));
    assert!(can_move_task_to_queue(&active, &dl_queue));
    assert!(can_move_task_to_queue(&active, &sync_queue));

    // Mixed selection containing a completed task is blocked from Download Queue, allowed in Sync Queue
    assert!(!can_move_tasks_to_queue(&[&active, &completed], &dl_queue));
    assert!(can_move_tasks_to_queue(&[&active, &completed], &sync_queue));
    assert!(!can_move_tasks_to_queue(&[], &sync_queue));

    // All 13 column keys roundtrip cleanly through SortColumn
    for &key in crate::prefs::ALL_TABLE_COLUMNS {
        let col = SortColumn::from_column_key(key).expect("every canonical column must be sortable");
        assert_eq!(col.column_key(), key);
    }

    let mut state = DesktopState::default();
    state.apply_message(MessageBody::TaskList {
        tasks: vec![completed, active],
    });

    state.toggle_sort(SortColumn::Referer);
    assert_eq!(state.visible_tasks()[0].task_id, "a1");
    state.toggle_sort(SortColumn::SavePath);
    assert_eq!(state.visible_tasks()[0].task_id, "a1");
    state.toggle_sort(SortColumn::Description);
    assert_eq!(state.visible_tasks()[0].task_id, "a1");

    // ChecksumResult & AddressRefresh reducer handling
    state.apply_message(MessageBody::ChecksumResult {
        task_id: "c1".into(),
        algorithm: "sha256".into(),
        actual: "deadbeef".into(),
        expected: Some("sha256:deadbeef".into()),
        status: "verified".into(),
    });
    assert_eq!(state.tasks["c1"].checksum_status.as_deref(), Some("verified"));
    assert_eq!(state.tasks["c1"].actual_checksum.as_deref(), Some("sha256:deadbeef"));

    state.apply_message(MessageBody::AddressRefreshStarted {
        task_id: "a1".into(),
        referer: None,
        filename: "live.mp4".into(),
        task_kind: "file".into(),
    });
    assert!(state.tasks["a1"].awaiting_address_refresh);
    let end_out = state.apply_message(MessageBody::AddressRefreshEnded {
        task_id: "a1".into(),
        completed: true,
    });
    assert!(!state.tasks["a1"].awaiting_address_refresh);
    assert!(end_out.needs_task_list_refresh);
}
