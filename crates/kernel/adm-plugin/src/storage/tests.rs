use super::*;
use serde_json::json;

#[test]
fn kv_store_crud_and_atomic_persistence() {
    let tmp = tempfile::tempdir().unwrap();
    let store = PluginKvStore::new(tmp.path(), "community.sample").unwrap();

    assert_eq!(
        store.file_path(),
        tmp.path()
            .join("plugin_data")
            .join("community.sample")
            .join("kv.json")
    );
    assert_eq!(store.list_keys().unwrap(), Vec::<String>::new());
    assert_eq!(store.get("missing").unwrap(), None);

    store.set("b_key", json!({"count": 2})).unwrap();
    store.set("a_key", json!("hello")).unwrap();
    assert_eq!(
        store.list_keys().unwrap(),
        vec!["a_key".to_string(), "b_key".to_string()]
    );
    assert_eq!(store.get("a_key").unwrap(), Some(json!("hello")));
    assert_eq!(store.get("b_key").unwrap(), Some(json!({"count": 2})));
    assert!(store.size_bytes().unwrap() > 0);

    assert!(store.delete("a_key").unwrap());
    assert!(!store.delete("a_key").unwrap());
    assert_eq!(store.list_keys().unwrap(), vec!["b_key".to_string()]);

    store.clear().unwrap();
    assert_eq!(store.list_keys().unwrap(), Vec::<String>::new());

    // Ensure no leftover .tmp files remain in the plugin directory.
    let dir_entries: Vec<String> = std::fs::read_dir(store.file_path().parent().unwrap())
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(dir_entries, vec!["kv.json".to_string()]);
}

#[test]
fn kv_store_rejects_path_traversal_and_enforces_quota() {
    let tmp = tempfile::tempdir().unwrap();

    for bad_id in ["", "..", "../escape", "a/b", "a\\b", "foo..bar", "."] {
        let err = PluginKvStore::new(tmp.path(), bad_id).unwrap_err();
        assert!(
            matches!(err, PluginError::PermissionDenied(_)),
            "expected PermissionDenied for '{bad_id}', got {err:?}"
        );
    }

    let tiny = PluginKvStore::with_quota(tmp.path(), "community.quota", 64).unwrap();
    tiny.set("ok", json!(1)).unwrap();

    let oversized = "x".repeat(200);
    let err = tiny.set("big", json!(oversized)).unwrap_err();
    assert!(
        matches!(err, PluginError::Runtime(ref msg) if msg.contains("quota exceeded")),
        "unexpected error: {err:?}"
    );
    // Existing value remains intact after failed write.
    assert_eq!(tiny.get("ok").unwrap(), Some(json!(1)));
    assert_eq!(tiny.get("big").unwrap(), None);
}

#[test]
fn secret_settings_guard_redacts_splits_and_merges_nested_fields() {
    let schema = json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "type": "object",
        "properties": {
            "endpoint": { "type": "string" },
            "api_key": { "type": "string", "x-adm-secret": true },
            "auth": {
                "type": "object",
                "properties": {
                    "username": { "type": "string" },
                    "cookie": { "type": "string", "x-adm-secret": true },
                    "nested": {
                        "type": "object",
                        "properties": {
                            "refresh_token": { "type": "string", "x-adm-secret": true }
                        }
                    }
                }
            }
        }
    });

    let paths = SecretSettingsGuard::collect_secret_paths(&schema);
    assert_eq!(
        paths,
        vec![
            vec!["api_key".to_string()],
            vec!["auth".to_string(), "cookie".to_string()],
            vec![
                "auth".to_string(),
                "nested".to_string(),
                "refresh_token".to_string()
            ],
        ]
    );

    let settings = json!({
        "endpoint": "https://api.example.com",
        "api_key": "sk-live-12345",
        "auth": {
            "username": "alice",
            "cookie": "SESSDATA=secret-cookie",
            "nested": {
                "refresh_token": "rt-999"
            }
        }
    });

    let redacted = SecretSettingsGuard::redact_secrets(&schema, &settings);
    assert_eq!(redacted["endpoint"], json!("https://api.example.com"));
    assert_eq!(redacted["api_key"], json!(REDACTED_PLACEHOLDER));
    assert_eq!(redacted["auth"]["username"], json!("alice"));
    assert_eq!(redacted["auth"]["cookie"], json!(REDACTED_PLACEHOLDER));
    assert_eq!(
        redacted["auth"]["nested"]["refresh_token"],
        json!(REDACTED_PLACEHOLDER)
    );

    let (public_part, secrets_map) = SecretSettingsGuard::split_secrets(&schema, &settings);
    assert_eq!(public_part["endpoint"], json!("https://api.example.com"));
    assert_eq!(public_part["auth"]["username"], json!("alice"));
    assert!(public_part.get("api_key").is_none());
    assert!(public_part["auth"].get("cookie").is_none());
    assert!(public_part["auth"]["nested"].get("refresh_token").is_none());

    assert_eq!(secrets_map.get("api_key"), Some(&json!("sk-live-12345")));
    assert_eq!(
        secrets_map.get("auth.cookie"),
        Some(&json!("SESSDATA=secret-cookie"))
    );
    assert_eq!(
        secrets_map.get("auth.nested.refresh_token"),
        Some(&json!("rt-999"))
    );

    let restored = SecretSettingsGuard::merge_secrets(&public_part, &secrets_map);
    assert_eq!(restored, settings);
}

#[test]
fn secret_settings_guard_does_not_inject_absent_secret_fields() {
    let schema = json!({
        "type": "object",
        "properties": {
            "endpoint": { "type": "string" },
            "optional_token": { "type": "string", "x-adm-secret": true }
        }
    });
    let settings = json!({ "endpoint": "https://example.com" });

    let redacted = SecretSettingsGuard::redact_secrets(&schema, &settings);
    assert!(redacted.get("optional_token").is_none());

    let (public_part, secrets_map) = SecretSettingsGuard::split_secrets(&schema, &settings);
    assert_eq!(public_part, settings);
    assert!(secrets_map.is_empty());
}
