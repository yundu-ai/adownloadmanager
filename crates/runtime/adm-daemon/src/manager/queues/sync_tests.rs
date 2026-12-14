use super::sync::{compare_sync_validators, SyncDecision, SyncProbeResult};

#[test]
fn validator_comparison_detects_changes_unchanged_and_missing_validators() {
    let v1 = SyncProbeResult {
        etag: Some("\"v1\"".into()),
        last_modified: Some("Mon, 01 Jan 2025 00:00:00 GMT".into()),
        content_length: Some(100),
    };
    assert_eq!(
        compare_sync_validators(
            &v1,
            Some("\"v1\""),
            Some("Mon, 01 Jan 2025 00:00:00 GMT"),
            Some(100),
            true,
            false,
        ),
        SyncDecision::Unchanged
    );

    let v2_etag = SyncProbeResult {
        etag: Some("\"v2\"".into()),
        ..v1.clone()
    };
    assert!(matches!(
        compare_sync_validators(
            &v2_etag,
            Some("\"v1\""),
            Some("Mon, 01 Jan 2025 00:00:00 GMT"),
            Some(100),
            true,
            false,
        ),
        SyncDecision::Redownload {
            forced_without_validator: false,
            ..
        }
    ));

    let v2_lm = SyncProbeResult {
        last_modified: Some("Tue, 02 Jan 2025 00:00:00 GMT".into()),
        ..v1.clone()
    };
    assert!(matches!(
        compare_sync_validators(
            &v2_lm,
            Some("\"v1\""),
            Some("Mon, 01 Jan 2025 00:00:00 GMT"),
            Some(100),
            true,
            false,
        ),
        SyncDecision::Redownload {
            forced_without_validator: false,
            ..
        }
    ));

    let v2_len = SyncProbeResult {
        content_length: Some(200),
        ..v1
    };
    assert!(matches!(
        compare_sync_validators(
            &v2_len,
            Some("\"v1\""),
            Some("Mon, 01 Jan 2025 00:00:00 GMT"),
            Some(100),
            true,
            false,
        ),
        SyncDecision::Redownload {
            forced_without_validator: false,
            ..
        }
    ));

    let no_val = SyncProbeResult {
        etag: None,
        last_modified: None,
        content_length: None,
    };
    assert_eq!(
        compare_sync_validators(&no_val, None, None, Some(100), true, false),
        SyncDecision::SkippedNoValidator
    );
    assert!(matches!(
        compare_sync_validators(&no_val, None, None, Some(100), true, true),
        SyncDecision::Redownload {
            forced_without_validator: true,
            ..
        }
    ));
}
