use adm_ipc::{CaptureEnrichRequestDto, PluginRuntimeKind, PluginStatus};
use adm_plugin::PluginRegistry;
use adm_store::TaskStore;
use std::collections::BTreeMap;
use std::process::Command;

const ADM_PLUGIN_BIN: &str = env!("CARGO_BIN_EXE_adm-plugin");

#[test]
fn native_rust_cli_scaffolds_validates_and_runs_all_plugin_runtimes() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let plugins_dir = tmp.path().join("plugins");
    std::fs::create_dir_all(&plugins_dir).expect("mkdir plugins");

    // 1. Scaffold TS, JS, declarative, and Rust-WIT Wasm plugins via native Rust `adm-plugin` CLI.
    for (id, name, runtime, hosts, caps) in [
        (
            "community.skill-ts",
            "Skill TS Demo",
            "ts",
            "ts.example.com",
            "capture,resolve_url,download_hooks",
        ),
        (
            "community.skill-js",
            "Skill JS Demo",
            "js",
            "demo.example.com",
            "capture,resolve_url",
        ),
        (
            "community.skill-decl",
            "Skill Declarative Demo",
            "declarative",
            "decl.example.com",
            "capture",
        ),
        (
            "community.skill-wasm",
            "Skill Wasm Demo",
            "wasm",
            "wasm.example.com",
            "capture",
        ),
    ] {
        let out = Command::new(ADM_PLUGIN_BIN)
            .args([
                "init",
                "--id",
                id,
                "--name",
                name,
                "--runtime",
                runtime,
                "--hosts",
                hosts,
                "--capabilities",
                caps,
                "--out",
                plugins_dir.to_str().unwrap(),
            ])
            .output()
            .expect("run adm-plugin init");
        assert!(
            out.status.success(),
            "adm-plugin init failed for {id}: {}",
            String::from_utf8_lossy(&out.stderr)
        );

        // 2. Offline validate via native Rust `adm-plugin validate` (Draft 2020-12 + Oxc + Wasmtime).
        let pkg_dir = plugins_dir.join(id);
        let val = Command::new(ADM_PLUGIN_BIN)
            .args(["validate", pkg_dir.to_str().unwrap()])
            .output()
            .expect("run adm-plugin validate");
        assert!(
            val.status.success(),
            "adm-plugin validate failed for {id}: {}{}",
            String::from_utf8_lossy(&val.stdout),
            String::from_utf8_lossy(&val.stderr)
        );
    }

    // Verify scaffolded TS and JS templates use modern const/let (never `var `) and ship types.
    let ts_pkg = plugins_dir.join("community.skill-ts");
    assert!(ts_pkg.join("adm-plugin.d.ts").is_file());
    let ts_src = std::fs::read_to_string(ts_pkg.join("plugin.ts")).expect("read plugin.ts");
    assert!(!ts_src.contains("var "), "plugin.ts must not use var");
    assert!(ts_src.contains("on_resolve_url"));
    assert!(ts_src.contains("before_download"));
    assert!(ts_src.contains("after_download"));

    let js_src =
        std::fs::read_to_string(plugins_dir.join("community.skill-js/plugin.js")).expect("read plugin.js");
    assert!(!js_src.contains("var "), "plugin.js must not use var");
    assert!(js_src.contains("on_resolve_url"));

    // Verify `--strict` fails when Wasm binary has not yet been compiled, then remove unbuilt Wasm dir.
    let wasm_pkg = plugins_dir.join("community.skill-wasm");
    assert!(wasm_pkg.join("Cargo.toml").is_file());
    assert!(wasm_pkg.join("src/lib.rs").is_file());
    assert!(wasm_pkg.join("wit/world.wit").is_file());
    let strict_wasm = Command::new(ADM_PLUGIN_BIN)
        .args(["validate", "--strict", wasm_pkg.to_str().unwrap()])
        .output()
        .expect("run adm-plugin validate --strict");
    assert!(!strict_wasm.status.success(), "--strict must reject unbuilt Wasm package");
    let _ = std::fs::remove_dir_all(&wasm_pkg);

    // 3. Load into real PluginRegistry host and execute on_capture_enrich for both TS and JS.
    let store = TaskStore::open_in_memory().expect("store");
    let registry = PluginRegistry::new(tmp.path().to_path_buf(), store, None);

    let ts_summary = registry
        .get_summary("community.skill-ts")
        .expect("scaffolded TS plugin loaded");
    assert_eq!(ts_summary.runtime, PluginRuntimeKind::Ts);
    assert_eq!(ts_summary.status, PluginStatus::Active);
    assert!(ts_summary.enabled);

    let js_summary = registry
        .get_summary("community.skill-js")
        .expect("scaffolded JS plugin loaded");
    assert_eq!(js_summary.runtime, PluginRuntimeKind::Js);
    assert_eq!(js_summary.status, PluginStatus::Active);
    assert!(js_summary.enabled);

    let decl_summary = registry
        .get_summary("community.skill-decl")
        .expect("scaffolded declarative plugin loaded");
    assert_eq!(decl_summary.status, PluginStatus::Active);
    assert!(decl_summary.has_capture_rule);

    for (host, expected_id) in [
        ("ts.example.com", "community.skill-ts"),
        ("demo.example.com", "community.skill-js"),
    ] {
        let mut fields = BTreeMap::new();
        fields.insert("author".into(), Some("CreatorOne".into()));
        fields.insert("title".into(), Some("Hello World".into()));
        let enriched = registry.enrich_capture(&CaptureEnrichRequestDto {
            page_url: format!("https://{host}/watch/123"),
            host: host.into(),
            page_title: Some("Fallback Title".into()),
            fields,
            ..Default::default()
        });
        assert!(
            enriched
                .matched_plugin_ids
                .contains(&expected_id.to_string()),
            "expected {expected_id} to match, got {:?}",
            enriched
        );
        assert_eq!(
            enriched.filename.as_deref(),
            Some("CreatorOne - Hello World.mp4")
        );
    }
}

#[test]
fn native_rust_cli_validate_catches_oxc_ts_js_syntax_and_runtime_import_errors() {
    let tmp = tempfile::tempdir().expect("tempdir");

    // 1. Broken TypeScript syntax rejected by Oxc during offline validation.
    let bad_ts = tmp.path().join("community.bad-ts");
    let init_ts = Command::new(ADM_PLUGIN_BIN)
        .args([
            "init",
            "--id",
            "community.bad-ts",
            "--name",
            "Bad TS",
            "--runtime",
            "ts",
            "--out",
            tmp.path().to_str().unwrap(),
        ])
        .output()
        .expect("init ts");
    assert!(init_ts.status.success());
    std::fs::write(bad_ts.join("plugin.ts"), "export function on_capture_enrich( {").unwrap();
    let val_ts = Command::new(ADM_PLUGIN_BIN)
        .args(["validate", bad_ts.to_str().unwrap()])
        .output()
        .expect("validate bad ts");
    assert!(!val_ts.status.success());
    assert!(String::from_utf8_lossy(&val_ts.stderr).contains("TypeScript parse error"));

    // 2. Runtime import in single-file TS plugin rejected offline.
    std::fs::write(
        bad_ts.join("plugin.ts"),
        r#"import { helper } from "./helper"; export function on_capture_enrich() { return { filename: helper() }; }"#,
    )
    .unwrap();
    let val_imp = Command::new(ADM_PLUGIN_BIN)
        .args(["validate", bad_ts.to_str().unwrap()])
        .output()
        .expect("validate ts runtime import");
    assert!(!val_imp.status.success());
    assert!(String::from_utf8_lossy(&val_imp.stderr).contains("runtime import"));

    // 3. Broken JavaScript syntax rejected by Oxc during offline validation.
    let bad_js = tmp.path().join("community.bad-js");
    let init_js = Command::new(ADM_PLUGIN_BIN)
        .args([
            "init",
            "--id",
            "community.bad-js",
            "--name",
            "Bad JS",
            "--runtime",
            "js",
            "--out",
            tmp.path().to_str().unwrap(),
        ])
        .output()
        .expect("init js");
    assert!(init_js.status.success());
    std::fs::write(bad_js.join("plugin.js"), "function on_capture_enrich( {").unwrap();
    let val_js = Command::new(ADM_PLUGIN_BIN)
        .args(["validate", bad_js.to_str().unwrap()])
        .output()
        .expect("validate bad js");
    assert!(!val_js.status.success());
    assert!(String::from_utf8_lossy(&val_js.stderr).contains("JavaScript syntax error"));
}
