use std::collections::HashMap;
use std::fs;

use adm_ipc::{
    PluginCapability, PluginStatus, PluginSubtitleFetchRequestDto,
    PluginTransferCanHandleRequestDto,
};
use adm_plugin::supply_chain::{pack_admpkg, verify_admpkg, PackOptions, VerifyLimits};
use adm_plugin::tooling::scaffold::{scaffold_plugin, ScaffoldLanguage, ScaffoldOptions};
use adm_plugin::tooling::validate::validate_plugin_dir;
use adm_plugin::PluginRegistry;
use adm_store::TaskStore;
use serde_json::json;
use tempfile::tempdir;

fn make_registry() -> (tempfile::TempDir, PluginRegistry) {
    let dir = tempdir().expect("tempdir");
    let store = TaskStore::open(&dir.path().join("adm.db")).expect("open store");
    let registry = PluginRegistry::new(dir.path().to_path_buf(), store, None);
    (dir, registry)
}

fn probe(reg: &PluginRegistry, url: &str) -> bool {
    let host = url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_ascii_lowercase))
        .unwrap_or_default();
    let req = PluginTransferCanHandleRequestDto {
        url: url.to_string(),
        host,
        headers: HashMap::new(),
    };
    reg.probe_transfer_executor(&req)
        .is_some_and(|(_, r)| r.can_handle && r.mode.as_deref() == Some("ytdlp"))
}

#[test]
fn site_plugins_own_capture_and_transfer_until_removed() {
    let (_dir, reg) = make_registry();
    for (site, url) in [
        ("telegram", "https://t.me/news/42"),
        ("rednote", "https://www.xiaohongshu.com/explore/65a1b2c3d4e5"),
    ] {
        let id = format!("official.{site}-capture");
        let installed = || reg.compile_capture_rules(&[]).iter().any(|r| {
            r.plugin_id == id && !r.browser_actions.is_empty()
        });
        assert!(!installed() && !probe(&reg, url));
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../../plugins/official/{site}-capture"));
        reg.import_package(&source, false).unwrap();
        assert!(installed() && probe(&reg, url));
        reg.set_enabled(&id, false).unwrap();
        assert!(!installed() && !probe(&reg, url));
        reg.set_enabled(&id, true).unwrap();
        fs::remove_dir_all(reg.plugins_dir().join(&id)).unwrap();
        reg.reload().unwrap();
        assert!(!installed() && !probe(&reg, url));
    }
}

#[test]
fn official_ytdlp_executor_plugin_replaces_hardcoded_daemon_routing_and_can_be_disabled() {
    let (_dir, reg) = make_registry();

    // All previously hardcoded video platform URLs are now matched by `official.ytdlp-executor`.
    for supported in [
        "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
        "https://youtube.com/shorts/dQw4w9WgXcQ",
        "https://www.youtube.com/live/dQw4w9WgXcQ",
        "https://youtu.be/dQw4w9WgXcQ",
        "https://www.tiktok.com/@creator/video/7123456789012345678",
        "https://www.douyin.com/video/7123456789012345678",
        "https://www.bilibili.com/video/BV1xx411c7mD",
        "https://b23.tv/abc1234",
        "https://x.com/user/status/1899999999999999999",
        "https://twitter.com/i/status/1899999999999999999",
        "https://www.instagram.com/reel/Cx12345/",
        "https://www.instagram.com/stories/user/123456/",
        "https://www.facebook.com/watch/?v=1234567890",
        "https://www.facebook.com/reel/1234567890",
        "https://www.facebook.com/page/videos/1234567890",
        "https://fb.watch/abc12345/",
        "https://www.reddit.com/r/rust/comments/abc123/demo/",
        "https://vimeo.com/123456789",
        "https://www.twitch.tv/videos/123456789",
    ] {
        assert!(probe(&reg, supported), "expected ytdlp plugin to claim {supported}");
    }

    for unsupported in [
        "https://t.me/c/42/123",
        "https://web.telegram.org/k/",
        "https://t.me/s/news",
        "https://example.com/master.m3u8",
        "https://rr1.googlevideo.com/videoplayback?itag=137",
    ] {
        assert!(
            !probe(&reg, unsupported),
            "expected ytdlp plugin NOT to claim {unsupported}"
        );
    }

    // Disabling the plugin immediately detaches yt-dlp routing from the microkernel.
    reg.set_enabled("official.ytdlp-executor", false)
        .expect("disable ytdlp executor");
    assert!(!probe(&reg, "https://www.youtube.com/watch?v=dQw4w9WgXcQ"));

    // Re-enabling and customizing settings works dynamically.
    reg.set_enabled("official.ytdlp-executor", true)
        .expect("enable ytdlp executor");
    reg.update_settings(
        "official.ytdlp-executor",
        json!({
            "extra_domains": ["custom-video.example"],
            "disabled_domains": ["vimeo.com"]
        }),
    )
    .expect("update settings");
    assert!(probe(&reg, "https://custom-video.example/watch/123"));
    assert!(!probe(&reg, "https://vimeo.com/123456789"));
}

#[test]
fn official_subtitle_providers_routes_bilibili_and_generic_without_daemon_hardcoding() {
    let (_dir, reg) = make_registry();

    let bili = reg
        .fetch_subtitles(&PluginSubtitleFetchRequestDto {
            page_url: "https://www.bilibili.com/video/BV1xx411c7mD".into(),
            host: "www.bilibili.com".into(),
            languages: vec!["zh".into()],
            target_format: Some("srt".into()),
            headers: HashMap::new(),
        })
        .expect("bilibili subtitle provider matched");
    assert_eq!(bili.1.provider_name.as_deref(), Some("bilibili_cli"));

    let yt = reg
        .fetch_subtitles(&PluginSubtitleFetchRequestDto {
            page_url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".into(),
            host: "www.youtube.com".into(),
            languages: vec!["en".into()],
            target_format: Some("srt".into()),
            headers: HashMap::new(),
        })
        .expect("generic subtitle provider matched");
    assert_eq!(yt.1.provider_name.as_deref(), Some("yt_dlp"));
}

#[test]
fn polyglot_scaffolds_for_c_cpp_go_and_sidecar_validate_and_pack_cleanly() {
    let dir = tempdir().expect("tempdir");

    for (lang, id) in [
        (ScaffoldLanguage::C, "community.demo-c"),
        (ScaffoldLanguage::Cpp, "community.demo-cpp"),
        (ScaffoldLanguage::Go, "community.demo-go"),
        (ScaffoldLanguage::Sidecar, "community.demo-sidecar"),
    ] {
        let caps = if lang == ScaffoldLanguage::Sidecar {
            vec![PluginCapability::TransferExecutor]
        } else {
            vec![PluginCapability::Capture]
        };
        let res = scaffold_plugin(&ScaffoldOptions {
            plugin_id: id.into(),
            name: format!("Demo {id}"),
            runtime: lang.runtime_kind(),
            language: Some(lang),
            hosts: vec!["example.com".into()],
            capabilities: caps,
            out_dir: dir.path().to_path_buf(),
            description: Some("Polyglot conformance test".into()),
            author: Some("ADM QA".into()),
            force: true,
        })
        .unwrap_or_else(|e| panic!("scaffold {id} failed: {e}"));

        let report = validate_plugin_dir(&res.target_dir, false);
        assert!(
            report.is_valid(),
            "scaffold {id} failed validation: {:?}",
            report.errors
        );

        let pkg_out = dir.path().join(format!("{id}.admpkg"));
        let packed = pack_admpkg(&res.target_dir, &pkg_out, &PackOptions::default())
            .unwrap_or_else(|e| panic!("pack {id} failed: {e}"));
        let verified = verify_admpkg(&packed.output_path, &VerifyLimits::default())
            .unwrap_or_else(|e| panic!("verify {id} failed: {e}"));
        assert_eq!(verified.plugin_id, id);
    }
}

#[test]
fn registry_enforces_dependency_resolution_secret_redaction_kv_and_service_sync() {
    let (dir, reg) = make_registry();

    // Service registry synced built-in transfer.executor and subtitle.provider.
    let executors = reg.service_registry().query("transfer.executor", None);
    assert!(executors
        .iter()
        .any(|p| p.plugin_id == "official.ytdlp-executor"));

    // Isolated per-plugin KV store works.
    let kv = reg.kv_store("official.ytdlp-executor").expect("open kv");
    kv.set("last_check", json!({"ok": true})).expect("kv set");
    assert_eq!(kv.get("last_check").unwrap(), Some(json!({"ok": true})));

    // Install a plugin with a missing dependency -> surfaces as DependencyError.
    let dep_dir = dir.path().join("plugins").join("community.missing-dep");
    fs::create_dir_all(&dep_dir).unwrap();
    fs::write(
        dep_dir.join("manifest.json"),
        serde_json::to_string_pretty(&json!({
            "schema_version": 2,
            "id": "community.missing-dep",
            "name": "Missing Dep Plugin",
            "version": "1.0.0",
            "license": "MIT",
            "runtime": "declarative",
            "capabilities": ["capture"],
            "dependencies": {
                "community.nonexistent": "^1.0.0"
            }
        }))
        .unwrap(),
    )
    .unwrap();

    // Install a plugin with a secret setting -> redacted in summary DTO.
    let sec_dir = dir.path().join("plugins").join("community.secret-cfg");
    fs::create_dir_all(&sec_dir).unwrap();
    fs::write(
        sec_dir.join("manifest.json"),
        serde_json::to_string_pretty(&json!({
            "schema_version": 2,
            "id": "community.secret-cfg",
            "name": "Secret Config Plugin",
            "version": "1.0.0",
            "license": "MIT",
            "runtime": "declarative",
            "capabilities": ["capture"],
            "settings_schema": {
                "type": "object",
                "properties": {
                    "api_token": {
                        "type": "string",
                        "x-adm-secret": true,
                        "default": "super-secret-value"
                    },
                    "prefix": {
                        "type": "string",
                        "default": "vid"
                    }
                }
            }
        }))
        .unwrap(),
    )
    .unwrap();

    reg.reload().expect("reload");

    let missing = reg.get_summary("community.missing-dep").expect("missing dep");
    assert_eq!(missing.status, PluginStatus::DependencyError);
    assert!(!missing.enabled);

    let sec = reg.get_summary("community.secret-cfg").expect("secret cfg");
    assert_eq!(sec.status, PluginStatus::Active);
    assert_eq!(sec.settings["api_token"], json!("***REDACTED***"));
    assert_eq!(sec.settings["prefix"], json!("vid"));
}
