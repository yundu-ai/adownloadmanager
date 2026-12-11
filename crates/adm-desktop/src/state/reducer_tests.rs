use adm_ipc::{MessageBody, SiteRule, TaskStatusDto};
use std::collections::HashMap;

use crate::state::DesktopState;

fn mini_task(id: &str, status: &str, queue_id: &str) -> TaskStatusDto {
    TaskStatusDto {
        task_id: id.into(),
        url: format!("https://example.com/{id}.bin"),
        filename: format!("{id}.bin"),
        output_path: format!("/tmp/{id}.bin"),
        category: "General".into(),
        queue_id: queue_id.into(),
        queue_order: 0,
        task_kind: "file".into(),
        downloaded_bytes: 50,
        total_bytes: Some(100),
        speed_bps: 10,
        active_workers: 1,
        total_splits: 1,
        status: status.into(),
        speed_limit_bps: None,
        completion_action: Default::default(),
        created_at: 1,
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
    }
}

#[test]
fn reducer_detects_failed_tasks_clean_queue_completion_and_site_rules_updates() {
    let mut state = DesktopState::default();
    state.apply_message(MessageBody::TaskList {
        tasks: vec![
            mini_task("q1", "downloading", "main"),
            mini_task("q2", "completed", "main"),
            mini_task("f1", "downloading", "night"),
        ],
    });

    let fail_out = state.apply_message(MessageBody::TaskProgress {
        task_id: "f1".into(),
        url: String::new(),
        filename: String::new(),
        output_path: String::new(),
        downloaded_bytes: 10,
        total_bytes: Some(100),
        speed_bps: 0,
        active_workers: 0,
        total_splits: 1,
        status: "failed: HTTP 404".into(),
        is_live_recording: false,
        recorded_duration_secs: 0,
        segments: vec![],
    });
    assert_eq!(fail_out.failed_task_ids, vec!["f1"]);
    assert!(fail_out.completed_queue_ids.is_empty());

    let done_out = state.apply_message(MessageBody::TaskProgress {
        task_id: "q1".into(),
        url: String::new(),
        filename: String::new(),
        output_path: String::new(),
        downloaded_bytes: 100,
        total_bytes: Some(100),
        speed_bps: 0,
        active_workers: 0,
        total_splits: 1,
        status: "completed".into(),
        is_live_recording: false,
        recorded_duration_secs: 0,
        segments: vec![],
    });
    assert_eq!(done_out.completed_task_ids, vec!["q1"]);
    assert_eq!(done_out.completed_queue_ids, vec!["main"]);

    state.apply_message(MessageBody::SiteRulesList {
        version: 4,
        rules: vec![SiteRule {
            id: "r1".into(),
            name: "Rule One".into(),
            host_patterns: vec!["*.example.com".into()],
            title_selector: None,
            response_url_patterns: vec![],
            media_json_paths: vec![],
            media_regexes: vec![],
            enabled: true,
        }],
    });
    assert_eq!(state.site_rules_version, 4);
    assert_eq!(state.site_rules.len(), 1);
}
