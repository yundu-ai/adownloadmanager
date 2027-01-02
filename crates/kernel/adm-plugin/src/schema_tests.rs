#[cfg(test)]
mod tests {
    use adm_ipc::PluginRuntimeKind;
    use serde_json::json;

    use crate::builtins::builtin_packages;
    use crate::schema::{
        merge_settings_defaults, validate_settings_value, HookSchemaKind, SchemaSuite,
    };

    #[test]
    fn builtin_douyin_manifest_and_settings_defaults_validate_under_draft_2020_12() {
        let pkgs = builtin_packages();
        assert_eq!(pkgs.len(), 8);
        assert!(pkgs.iter().any(|p| p.id == "official.ytdlp-executor"));
        assert!(pkgs.iter().any(|p| p.id == "official.subtitle-providers"));
        for pkg in &pkgs {
            assert!(
                pkg.load_error.is_none(),
                "plugin {} load_error: {:?}",
                pkg.id,
                pkg.load_error
            );
            let manifest = pkg.manifest.as_ref().expect("manifest");
            let defaults = merge_settings_defaults(manifest.settings_schema.as_ref(), &json!({}));
            validate_settings_value(manifest.settings_schema.as_ref(), &defaults)
                .expect("defaults must pass settings_schema");
        }
        assert!(!pkgs.iter().any(|p| p.id == "official.rednote-capture"));
        assert!(!pkgs.iter().any(|p| p.id == "official.telegram-capture"));
        let douyin = pkgs
            .iter()
            .find(|p| p.id == "builtin.douyin")
            .expect("builtin.douyin");
        assert!(pkgs.iter().any(|p| p.id == "official.bilibili-capture"));
        assert!(pkgs.iter().any(|p| p.id == "official.youtube-chapters"));
        assert!(pkgs.iter().any(|p| p.id == "official.instagram-capture"));
        assert!(pkgs.iter().any(|p| p.id == "official.x-twitter-capture"));
        assert!(pkgs.iter().any(|p| p.id == "official.facebook-capture"));

        let manifest = douyin.manifest.as_ref().expect("manifest");
        assert_eq!(manifest.runtime, PluginRuntimeKind::Ts);
        assert_eq!(manifest.entry.as_deref(), Some("plugin.ts"));
        let defaults = merge_settings_defaults(manifest.settings_schema.as_ref(), &json!({}));
        assert_eq!(defaults["filename_template"], "{author} - {description}");
        assert_eq!(defaults["strip_hashtags"], false);
        assert_eq!(defaults["strip_at_prefix"], true);
        assert_eq!(defaults["max_filename_length"], 120);

        validate_settings_value(manifest.settings_schema.as_ref(), &defaults)
            .expect("defaults must pass settings_schema");

        // Reject out-of-range integer
        let invalid = json!({
            "filename_template": "{author}",
            "strip_hashtags": false,
            "strip_at_prefix": true,
            "append_video_id": false,
            "max_filename_length": 5
        });
        assert!(validate_settings_value(manifest.settings_schema.as_ref(), &invalid).is_err());
    }

    #[test]
    fn manifest_schema_rejects_invalid_ids_and_missing_entry_for_js() {
        let suite = SchemaSuite::global();

        let missing_entry = json!({
            "schema_version": 1,
            "id": "community.test",
            "name": "Test",
            "version": "1.0.0",
            "runtime": "js",
            "capabilities": ["capture"]
        });
        assert!(suite.validate_manifest(&missing_entry).is_err());

        let missing_ts_entry = json!({
            "schema_version": 1,
            "id": "community.test-ts",
            "name": "Test TS",
            "version": "1.0.0",
            "runtime": "ts",
            "capabilities": ["capture"]
        });
        assert!(suite.validate_manifest(&missing_ts_entry).is_err());

        let valid_ts = json!({
            "schema_version": 1,
            "id": "community.test-ts",
            "name": "Test TS",
            "version": "1.0.0",
            "runtime": "ts",
            "entry": "plugin.ts",
            "capabilities": ["capture"]
        });
        suite
            .validate_manifest(&valid_ts)
            .expect("valid ts manifest");

        let bad_id = json!({
            "schema_version": 1,
            "id": "BAD_ID",
            "name": "Test",
            "version": "1.0.0",
            "runtime": "declarative",
            "capabilities": ["capture"]
        });
        assert!(suite.validate_manifest(&bad_id).is_err());

        let valid_decl = json!({
            "schema_version": 1,
            "id": "community.declarative-site",
            "name": "Declarative",
            "version": "0.1.0",
            "runtime": "declarative",
            "capabilities": ["capture"]
        });
        suite
            .validate_manifest(&valid_decl)
            .expect("valid declarative manifest");
    }

    #[test]
    fn hook_response_schema_validates_capture_enrich_payloads() {
        let suite = SchemaSuite::global();
        let ok_payload = json!({
            "filename": "Alice - Great Video.mp4",
            "tags": ["douyin", "Alice"],
            "metadata": { "author": "Alice" }
        });
        suite
            .validate_hook(HookSchemaKind::CaptureEnrichResponse, &ok_payload)
            .expect("valid capture enrich response");

        let bad_payload = json!({
            "filename": 12345,
            "unknown_extra_field": true
        });
        assert!(suite
            .validate_hook(HookSchemaKind::CaptureEnrichResponse, &bad_payload)
            .is_err());
    }
}
