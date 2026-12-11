use adm_ipc::{TaskStatusDto, MAIN_QUEUE_ID};

use super::*;
use crate::sidebar::SidebarFilter;

fn sample_task(id: &str, name: &str, total: u64, speed: u64, created: i64) -> TaskStatusDto {
    TaskStatusDto {
        task_id: id.into(),
        url: format!("https://example.com/{name}"),
        filename: name.into(),
        output_path: format!("/tmp/{name}"),
        category: "General".into(),
        queue_id: MAIN_QUEUE_ID.into(),
        queue_order: 1,
        task_kind: "file".into(),
        downloaded_bytes: total / 2,
        total_bytes: Some(total),
        speed_bps: speed,
        active_workers: 1,
        total_splits: 1,
        status: "downloading".into(),
        speed_limit_bps: None,
        completion_action: adm_ipc::TaskCompletionAction::None,
        created_at: created,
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
        headers: std::collections::HashMap::new(),
        segments: vec![],
    }
}

#[test]
fn formats_eta_and_timestamps_accurately() {
    assert_eq!(format_eta(500, Some(1000), 0), "—");
    assert_eq!(format_eta(500, Some(1000), 100), "5s");
    assert_eq!(format_eta(0, Some(3665), 1), "1h 01m 05s");
    assert_eq!(format_timestamp(0), "—");
    assert_eq!(format_timestamp(1_700_000_000), "2023-11-14 22:13");
}

#[test]
fn filters_by_keyword_and_sorts_columns_both_directions() {
    let tasks = vec![
        sample_task("1", "zeta.zip", 100, 10, 1000),
        sample_task("2", "alpha.zip", 500, 50, 2000),
        sample_task("3", "beta.pdf", 200, 20, 1500),
    ];
    let filtered = filter_and_sort_tasks(
        &tasks,
        &SidebarFilter::All,
        "zip",
        SortColumn::Filename,
        SortDir::Asc,
    );
    assert_eq!(filtered.len(), 2);
    assert_eq!(filtered[0].filename, "alpha.zip");
    assert_eq!(filtered[1].filename, "zeta.zip");

    let by_size_desc = filter_and_sort_tasks(
        &tasks,
        &SidebarFilter::All,
        "",
        SortColumn::Size,
        SortDir::Desc,
    );
    assert_eq!(by_size_desc[0].task_id, "2");
    assert_eq!(by_size_desc[2].task_id, "1");
}
