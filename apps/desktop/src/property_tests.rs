//! Property-based tests for `adm-desktop` domain invariants (P-09, P-36, P-38).

use std::collections::HashMap;
use std::time::Duration;

use adm_ipc::{AppSettings, MessageBody, TaskStatusDto, MAIN_QUEUE_ID};
use proptest::prelude::*;

use crate::ipc_client::reconnect_backoff_delay;
use crate::state::DesktopState;
use crate::updater::{open_release_command_for_os, validate_release_url};

const FORBIDDEN_SHELLS: &[&str] = &[
    "cmd",
    "cmd.exe",
    "sh",
    "bash",
    "zsh",
    "fish",
    "powershell",
    "powershell.exe",
    "pwsh",
];

fn make_task(id: &str, status: &str) -> TaskStatusDto {
    TaskStatusDto {
        task_id: id.into(),
        url: format!("https://cdn.example.com/{id}.bin"),
        filename: format!("{id}.bin"),
        output_path: format!("/tmp/{id}.bin"),
        category: "General".into(),
        queue_id: MAIN_QUEUE_ID.into(),
        queue_order: 0,
        task_kind: "file".into(),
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
    }
}

fn arb_status() -> impl Strategy<Value = &'static str> {
    prop_oneof![
        Just("queued"),
        Just("downloading"),
        Just("paused"),
        Just("completed"),
        Just("completed_renamed"),
        Just("failed"),
        Just("failed: timeout"),
    ]
}

fn is_completed(status: &str) -> bool {
    status.to_ascii_lowercase().starts_with("completed")
}

fn is_failed(status: &str) -> bool {
    let lower = status.to_ascii_lowercase();
    lower.starts_with("failed") || lower.starts_with("error")
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    // P-09: validate_release_url accepts only clean http/https URLs with no control chars.
    #[test]
    fn property_p09_validate_release_url_accepts_clean_http_https(
        https in any::<bool>(),
        host in "[a-z]{2,8}\\.[a-z]{2,5}",
        path in "/[a-zA-Z0-9._/-]{0,24}",
    ) {
        let scheme = if https { "https" } else { "http" };
        let raw = format!("{scheme}://{host}{path}");
        let res = validate_release_url(&raw);
        prop_assert!(res.is_ok(), "expected Ok for {raw}, got {:?}", res);
        let validated = res.unwrap();
        prop_assert!(validated.starts_with("http://") || validated.starts_with("https://"));
        prop_assert!(!validated.chars().any(char::is_control));
    }

    #[test]
    fn property_p09_validate_release_url_rejects_bad_schemes_and_control_chars(
        bad_scheme in prop_oneof![
            Just("javascript"),
            Just("file"),
            Just("ftp"),
            Just("data"),
            Just("mailto"),
            Just("cmd"),
        ],
        host in "[a-z]{2,8}\\.[a-z]{2,5}",
        ctrl in prop_oneof![Just('\0'), Just('\r'), Just('\n'), Just('\t'), Just('\x1b')],
    ) {
        let bad_scheme_url = format!("{bad_scheme}://{host}/release");
        prop_assert!(validate_release_url(&bad_scheme_url).is_err());

        let ctrl_url = format!("https://{host}/rel{ctrl}ease");
        prop_assert!(validate_release_url(&ctrl_url).is_err());
    }

    // P-09: open_release_command_for_os never invokes a shell on any OS.
    #[test]
    fn property_p09_open_release_command_never_invokes_shell(
        url_str in "https://[a-z]{2,8}\\.[a-z]{2,5}/[a-zA-Z0-9._&|;$-]{0,24}",
        target_os in prop_oneof![
            Just("windows".to_string()),
            Just("macos".to_string()),
            Just("linux".to_string()),
            "[a-z]{2,10}",
        ],
    ) {
        let (program, args) = open_release_command_for_os(&url_str, &target_os);
        let lower_prog = program.to_ascii_lowercase();
        prop_assert!(
            !FORBIDDEN_SHELLS.contains(&lower_prog.as_str()),
            "shell invoked for os={target_os}: {program}"
        );
        prop_assert_eq!(args.last().map(String::as_str), Some(url_str.as_str()));
    }

    // P-36: First TaskList hydration emits zero completed/failed edge notifications.
    #[test]
    fn property_p36_first_hydration_emits_zero_terminal_edges(
        statuses in prop::collection::vec(arb_status(), 0..10),
    ) {
        let mut state = DesktopState::default();
        let tasks: Vec<TaskStatusDto> = statuses
            .iter()
            .enumerate()
            .map(|(i, st)| make_task(&format!("t_{i}"), st))
            .collect();

        let outcome = state.apply_message(MessageBody::TaskList { tasks });
        prop_assert!(state.tasks_hydrated);
        prop_assert!(outcome.completed_task_ids.is_empty());
        prop_assert!(outcome.failed_task_ids.is_empty());
    }

    // P-36: Subsequent TaskList / TaskProgress transitions trigger exact edges (including None -> completed).
    #[test]
    fn property_p36_subsequent_transitions_trigger_exact_edges(
        prev in prop::option::of(arb_status()),
        next in arb_status(),
        via_progress in any::<bool>(),
    ) {
        let mut state = DesktopState::default();
        let initial_tasks = prev
            .map(|st| vec![make_task("t1", st)])
            .unwrap_or_default();
        let hydrate = state.apply_message(MessageBody::TaskList { tasks: initial_tasks });
        prop_assert!(hydrate.completed_task_ids.is_empty());
        prop_assert!(hydrate.failed_task_ids.is_empty());

        let outcome = if via_progress {
            state.apply_message(MessageBody::TaskProgress {
                task_id: "t1".into(),
                url: "https://cdn.example.com/t1.bin".into(),
                filename: "t1.bin".into(),
                output_path: "/tmp/t1.bin".into(),
                downloaded_bytes: 1024,
                total_bytes: Some(1024),
                speed_bps: 0,
                active_workers: 0,
                total_splits: 1,
                status: next.into(),
                is_live_recording: false,
                recorded_duration_secs: 0,
                segments: vec![],
            })
        } else {
            state.apply_message(MessageBody::TaskList {
                tasks: vec![make_task("t1", next)],
            })
        };

        let expect_completed = is_completed(next) && !prev.is_some_and(is_completed);
        let expect_failed = is_failed(next) && !prev.is_some_and(is_failed);
        prop_assert_eq!(outcome.completed_task_ids.contains(&"t1".to_string()), expect_completed);
        prop_assert_eq!(outcome.failed_task_ids.contains(&"t1".to_string()), expect_failed);
    }

    // P-36: SettingsUpdated strictly clamps ui.font_size into 11..=18.
    #[test]
    fn property_p36_settings_updated_clamps_font_size(font_size in any::<u16>()) {
        let mut state = DesktopState::default();
        let mut settings = AppSettings::default();
        settings.ui_preferences.font_size = font_size;

        state.apply_message(MessageBody::SettingsUpdated {
            settings,
            resolved_proxy: "DIRECT".into(),
        });
        prop_assert!((11..=18).contains(&state.ui.font_size));
        prop_assert_eq!(state.ui.font_size, font_size.clamp(11, 18));
    }

    // P-38: WS reconnect backoff is monotonic, bounded within [250ms, 5000ms], caps at attempt >= 5,
    // and resets cleanly to 250ms at attempt 0.
    #[test]
    fn property_p38_reconnect_backoff_monotonic_capped_and_reset(
        a in any::<u32>(),
        b in any::<u32>(),
    ) {
        let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
        let d_lo = reconnect_backoff_delay(lo);
        let d_hi = reconnect_backoff_delay(hi);

        prop_assert!(d_lo <= d_hi);
        prop_assert!(d_lo >= Duration::from_millis(250));
        prop_assert!(d_hi <= Duration::from_millis(5_000));

        if lo < 5 {
            prop_assert_eq!(d_lo, Duration::from_millis(250u64 << lo));
        } else {
            prop_assert_eq!(d_lo, Duration::from_millis(5_000));
        }
        // Reset semantics: attempt = 0 always returns initial 250ms delay.
        prop_assert_eq!(reconnect_backoff_delay(0), Duration::from_millis(250));
    }
}
