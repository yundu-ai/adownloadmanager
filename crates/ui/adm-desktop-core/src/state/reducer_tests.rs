use adm_ipc::{AppSettings, MessageBody, SiteRule, TaskStatusDto, UiPreferences};
use std::collections::HashMap;

use crate::prefs::{DensityMode, ThemeMode, VisualPreset};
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
        protocol_label: None,
        probe_summary: None,
        trace_logs: vec![],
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
            subtitle_url_patterns: vec![],
            subtitle_json_paths: vec![],
            subtitle_regexes: vec![],
            subtitle_protocol: adm_ipc::SubtitleProtocolKind::Generic,
            enabled: true,
        }],
    });
    assert_eq!(state.site_rules_version, 4);
    assert_eq!(state.site_rules.len(), 1);
}

#[test]
fn reducer_fires_direct_prefetch_completion_and_first_packet_failure_but_never_on_initial_hydration()
 {
    let mut state = DesktopState::default();
    assert!(!state.tasks_hydrated);

    // 1. Initial TaskList hydration containing already-completed & already-failed tasks emits NONE.
    let init_out = state.apply_message(MessageBody::TaskList {
        tasks: vec![
            mini_task("hist-done", "completed", "main"),
            mini_task("hist-fail", "failed: 404", "main"),
            mini_task("q-queued", "queued", "main"),
            mini_task("q-probing", "probing", "main"),
        ],
    });
    assert!(state.tasks_hydrated);
    assert!(init_out.completed_task_ids.is_empty());
    assert!(init_out.failed_task_ids.is_empty());
    assert!(init_out.completed_queue_ids.is_empty());

    // 2. Direct prefetch completion (unseen task_id -> prev is None) triggers TaskComplete & Complete Window!
    let prefetch_out = state.apply_message(MessageBody::TaskProgress {
        task_id: "prefetch-fast".into(),
        url: "https://example.com/small.txt".into(),
        filename: "small.txt".into(),
        output_path: "/tmp/small.txt".into(),
        downloaded_bytes: 512,
        total_bytes: Some(512),
        speed_bps: 0,
        active_workers: 0,
        total_splits: 1,
        status: "completed".into(),
        is_live_recording: false,
        recorded_duration_secs: 0,
        segments: vec![],
    });
    assert_eq!(prefetch_out.completed_task_ids, vec!["prefetch-fast"]);

    // Subsequent duplicate completed tick must NOT double-fire.
    let dup_done = state.apply_message(MessageBody::TaskProgress {
        task_id: "prefetch-fast".into(),
        url: String::new(),
        filename: String::new(),
        output_path: String::new(),
        downloaded_bytes: 512,
        total_bytes: Some(512),
        speed_bps: 0,
        active_workers: 0,
        total_splits: 1,
        status: "completed".into(),
        is_live_recording: false,
        recorded_duration_secs: 0,
        segments: vec![],
    });
    assert!(dup_done.completed_task_ids.is_empty());

    // 3. Direct queued -> completed transition triggers completion.
    let queued_done = state.apply_message(MessageBody::TaskProgress {
        task_id: "q-queued".into(),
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
    assert_eq!(queued_done.completed_task_ids, vec!["q-queued"]);

    // 4. First-packet failure (unseen task_id -> prev is None) triggers TaskFailed!
    let first_fail = state.apply_message(MessageBody::TaskProgress {
        task_id: "fail-instant".into(),
        url: "https://example.com/403.bin".into(),
        filename: "403.bin".into(),
        output_path: "/tmp/403.bin".into(),
        downloaded_bytes: 0,
        total_bytes: None,
        speed_bps: 0,
        active_workers: 0,
        total_splits: 0,
        status: "failed: HTTP 403".into(),
        is_live_recording: false,
        recorded_duration_secs: 0,
        segments: vec![],
    });
    assert_eq!(first_fail.failed_task_ids, vec!["fail-instant"]);

    // 5. Probing -> failed transition triggers TaskFailed!
    let probe_fail = state.apply_message(MessageBody::TaskProgress {
        task_id: "q-probing".into(),
        url: String::new(),
        filename: String::new(),
        output_path: String::new(),
        downloaded_bytes: 0,
        total_bytes: None,
        speed_bps: 0,
        active_workers: 0,
        total_splits: 0,
        status: "failed: DNS error".into(),
        is_live_recording: false,
        recorded_duration_secs: 0,
        segments: vec![],
    });
    assert_eq!(probe_fail.failed_task_ids, vec!["q-probing"]);
}

#[test]
fn reducer_syncs_ui_preferences_from_settings_snapshot_and_updated() {
    let mut state = DesktopState::default();
    let mut settings = AppSettings::default();
    settings.language = "en".into();
    settings.ui_preferences = UiPreferences {
        theme: "dark".into(),
        preset: "high_contrast".into(),
        accent_color: "#e11d48".into(),
        density: "spacious".into(),
        font_family: "JetBrains Mono".into(),
        font_size: 16,
        reduced_motion: true,
    };

    state.apply_message(MessageBody::SettingsSnapshot {
        settings: settings.clone(),
        resolved_proxy: "direct".into(),
    });
    assert_eq!(state.ui.theme, ThemeMode::Dark);
    assert_eq!(state.ui.preset, VisualPreset::HighContrast);
    assert_eq!(state.ui.accent_color, "#e11d48");
    assert_eq!(state.ui.density, DensityMode::Spacious);
    assert_eq!(state.ui.font_family, "JetBrains Mono");
    assert_eq!(state.ui.font_size, 16);
    assert!(state.ui.reduced_motion);
    assert_eq!(state.prefs.theme, ThemeMode::Dark);
    assert_eq!(state.prefs.preset, VisualPreset::HighContrast);
    assert_eq!(state.prefs.accent_color, "#e11d48");
    assert_eq!(state.prefs.density, DensityMode::Spacious);
    assert_eq!(state.prefs.font_family, "JetBrains Mono");
    assert_eq!(state.prefs.font_size, 16);
    assert!(state.prefs.reduced_motion);

    settings.ui_preferences.theme = "light".into();
    settings.ui_preferences.density = "compact".into();
    settings.ui_preferences.font_size = 12;
    state.apply_message(MessageBody::SettingsUpdated {
        settings,
        resolved_proxy: "direct".into(),
    });
    assert_eq!(state.ui.theme, ThemeMode::Light);
    assert_eq!(state.ui.density, DensityMode::Compact);
    assert_eq!(state.ui.font_size, 12);
    assert_eq!(state.prefs.theme, ThemeMode::Light);
    assert_eq!(state.prefs.density, DensityMode::Compact);
    assert_eq!(state.prefs.font_size, 12);
}
