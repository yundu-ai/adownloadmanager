use adm_ipc::{CaptureEnrichRequestDto, PluginStatus};
use adm_plugin::PluginRegistry;
use adm_store::TaskStore;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Command;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("repo root")
        .to_path_buf()
}

#[test]
fn skill_scaffold_generates_validated_plugins_that_load_and_run_in_real_host() {
    let root = repo_root();
    let init_script = root.join(".agents/skills/adm-plugin-authoring/scripts/init_plugin.py");
    let validate_script =
        root.join(".agents/skills/adm-plugin-authoring/scripts/validate_plugin.py");
    assert!(init_script.is_file(), "missing init_plugin.py");
    assert!(validate_script.is_file(), "missing validate_plugin.py");

    let tmp = tempfile::tempdir().expect("tempdir");
    let plugins_dir = tmp.path().join("plugins");
    std::fs::create_dir_all(&plugins_dir).expect("mkdir plugins");

    // 1. Scaffold declarative, JS, and Rust-WIT Wasm plugins using the skill script.
    for (id, name, runtime, hosts) in [
        (
            "community.skill-js",
            "Skill JS Demo",
            "js",
            "demo.example.com",
        ),
        (
            "community.skill-decl",
            "Skill Declarative Demo",
            "declarative",
            "decl.example.com",
        ),
        (
            "community.skill-wasm",
            "Skill Wasm Demo",
            "wasm",
            "wasm.example.com",
        ),
    ] {
        let out = Command::new("python3")
            .arg(&init_script)
            .args([
                "--id",
                id,
                "--name",
                name,
                "--runtime",
                runtime,
                "--hosts",
                hosts,
                "--out",
                plugins_dir.to_str().unwrap(),
            ])
            .output()
            .expect("run init_plugin.py");
        assert!(
            out.status.success(),
            "init_plugin.py failed for {id}: {}",
            String::from_utf8_lossy(&out.stderr)
        );

        // 2. Validate generated package via offline validate_plugin.py.
        let pkg_dir = plugins_dir.join(id);
        let val = Command::new("python3")
            .arg(&validate_script)
            .arg(&pkg_dir)
            .output()
            .expect("run validate_plugin.py");
        assert!(
            val.status.success(),
            "validate_plugin.py failed for {id}: {}{}",
            String::from_utf8_lossy(&val.stdout),
            String::from_utf8_lossy(&val.stderr)
        );
    }

    // Verify scaffolded Wasm Rust template contains valid WIT & Cargo.toml, then remove
    // the uncompiled wasm package folder before testing JS/declarative runtime execution.
    let wasm_pkg = plugins_dir.join("community.skill-wasm");
    assert!(wasm_pkg.join("Cargo.toml").is_file());
    assert!(wasm_pkg.join("src/lib.rs").is_file());
    assert!(wasm_pkg.join("wit/world.wit").is_file());
    let _ = std::fs::remove_dir_all(&wasm_pkg);

    // 3. Load into real PluginRegistry host and execute on_capture_enrich.
    let store = TaskStore::open_in_memory().expect("store");
    let registry = PluginRegistry::new(tmp.path().to_path_buf(), store, None);

    let js_summary = registry
        .get_summary("community.skill-js")
        .expect("scaffolded JS plugin loaded");
    assert_eq!(js_summary.status, PluginStatus::Active);
    assert!(js_summary.enabled);

    let decl_summary = registry
        .get_summary("community.skill-decl")
        .expect("scaffolded declarative plugin loaded");
    assert_eq!(decl_summary.status, PluginStatus::Active);
    assert!(decl_summary.has_capture_rule);

    let mut fields = BTreeMap::new();
    fields.insert("author".into(), Some("CreatorOne".into()));
    fields.insert("title".into(), Some("Hello World".into()));
    let enriched = registry.enrich_capture(&CaptureEnrichRequestDto {
        page_url: "https://demo.example.com/watch/123".into(),
        host: "demo.example.com".into(),
        page_title: Some("Fallback Title".into()),
        fields,
        ..Default::default()
    });
    assert!(
        enriched
            .matched_plugin_ids
            .contains(&"community.skill-js".to_string()),
        "expected community.skill-js to match, got {:?}",
        enriched
    );
    assert!(
        enriched.filename.is_some(),
        "expected non-empty filename from scaffolded JS plugin, got {:?}",
        enriched
    );
}
