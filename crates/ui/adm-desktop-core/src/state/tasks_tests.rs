use super::*;
use adm_ipc::{MessageBody, QueueCompletionAction, QueueScheduleDto, QueueType};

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
fn filters_sorts_counts_and_multi_selects_tasks_accurately() {
    let mut state = DesktopState::default();
    state.apply_message(MessageBody::TaskList {
        tasks: vec![
            sample_task(
                "t1",
                "alpha.mp4",
                "downloading",
                300,
                Some(1000),
                100,
                "Video",
                "main",
                10,
            ),
            sample_task(
                "t2",
                "beta.zip",
                "queued",
                0,
                Some(2000),
                0,
                "Compressed",
                "night",
                20,
            ),
            sample_task(
                "t3",
                "gamma.pdf",
                "completed",
                500,
                Some(500),
                0,
                "Documents",
                "main",
                30,
            ),
            sample_task(
                "t4",
                "delta.iso",
                "quota_paused",
                100,
                Some(4000),
                0,
                "Programs",
                "night",
                40,
            ),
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
    assert_eq!(
        names,
        vec!["alpha.mp4", "beta.zip", "delta.iso", "gamma.pdf"]
    );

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

    let mut completed = sample_task(
        "c1",
        "done.zip",
        "completed",
        100,
        Some(100),
        0,
        "Docs",
        "main",
        50,
    );
    completed.referer = Some("https://z-site.example/page".into());
    completed.description = Some("Beta release".into());
    completed.output_path = "/srv/z-dir/done.zip".into();

    let mut active = sample_task(
        "a1",
        "live.mp4",
        "downloading",
        40,
        Some(100),
        500,
        "Video",
        "main",
        20,
    );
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
        let col =
            SortColumn::from_column_key(key).expect("every canonical column must be sortable");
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
    assert_eq!(
        state.tasks["c1"].checksum_status.as_deref(),
        Some("verified")
    );
    assert_eq!(
        state.tasks["c1"].actual_checksum.as_deref(),
        Some("sha256:deadbeef")
    );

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
