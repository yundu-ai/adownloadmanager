use serde_json::json;
use std::path::PathBuf;

use crate::host::PluginHostBridge;
use crate::permissions::PermissionGuard;
use crate::runtime::js::invoke_js_hook;
use crate::runtime::ts::transpile_typescript;
use crate::runtime::HookKind;

fn test_bridge(settings: serde_json::Value) -> PluginHostBridge {
    let guard = PermissionGuard {
        plugin_id: "community.ts-unit".to_string(),
        data_root: PathBuf::from("/tmp/adm-ts-unit"),
        plugin_data_dir: PathBuf::from("/tmp/adm-ts-unit/plugin_data/community.ts-unit"),
        allowed_artifact_dirs: Vec::new(),
        granted: Default::default(),
    };
    PluginHostBridge::new(settings, guard, None)
}

#[test]
fn transpiles_modern_typescript_with_types_enums_generics_and_runs_in_boa() {
    let ts_source = r#"
import type { CaptureEnrichRequest, CaptureEnrichResponse } from "../../../schemas/plugin/adm-plugin";

const enum Mode {
  Compact = "compact",
  Full = "full",
}

interface MediaLabel {
  author: string;
  title: string;
}

const pickFirst = <T,>(items: readonly T[]): T | undefined => items[0];

export function on_capture_enrich(req: CaptureEnrichRequest): CaptureEnrichResponse | null {
  const settings = adm.getSettings();
  const mode: Mode = settings.compact ? Mode.Compact : Mode.Full;
  const label: MediaLabel = {
    author: req.fields?.author?.trim() ?? "Unknown",
    title: req.fields?.title?.trim() ?? "Untitled",
  };
  const firstMedia = pickFirst(req.media ?? []);
  const ext = firstMedia?.kind ?? "mp4";
  const stem = mode === Mode.Compact ? label.title : `${label.author} - ${label.title}`;
  return {
    filename: `${stem}.${ext}`,
    title: stem,
    tags: ["ts", label.author],
    metadata: { mode },
  };
}
"#;

    let js = transpile_typescript("plugin.ts", ts_source).expect("transpile should succeed");
    assert!(!js.contains("interface "));
    assert!(!js.contains("import "));
    assert!(!js.contains("export "));

    let req = json!({
        "page_url": "https://example.test/v/1",
        "host": "example.test",
        "fields": { "author": "Alice", "title": "Ocean View" },
        "media": [{ "url": "https://cdn.example.test/v.webm", "kind": "webm" }]
    });

    let out = invoke_js_hook(
        &js,
        HookKind::CaptureEnrich,
        &req,
        test_bridge(json!({ "compact": false })),
        500,
    )
    .expect("hook execution succeeds")
    .expect("hook returns enrichment");

    assert_eq!(out["filename"], "Alice - Ocean View.webm");
    assert_eq!(out["metadata"]["mode"], "full");
}

#[test]
fn supports_arrow_const_hook_exports_via_lexical_binding_lookup() {
    let ts_source = r#"
export const on_capture_enrich = (req: { fields?: Record<string, string | null> }) => {
  const name = req.fields?.title ?? "fallback";
  return { filename: `${name}.mp4`, title: name };
};
"#;

    let js = transpile_typescript("plugin.ts", ts_source).expect("transpile arrow export");
    let out = invoke_js_hook(
        &js,
        HookKind::CaptureEnrich,
        &json!({ "page_url": "https://example.test/1", "host": "example.test", "fields": { "title": "ArrowHook" } }),
        test_bridge(json!({})),
        500,
    )
    .expect("arrow hook succeeds")
    .expect("arrow hook result");

    assert_eq!(out["filename"], "ArrowHook.mp4");
}

#[test]
fn supports_local_export_clause_and_empty_module_marker() {
    let ts_source = r#"
function on_capture_enrich() {
  return { filename: "local.mp4" };
}
export { on_capture_enrich };
export {};
"#;

    let js = transpile_typescript("plugin.ts", ts_source).expect("transpile local export");
    let out = invoke_js_hook(
        &js,
        HookKind::CaptureEnrich,
        &json!({ "page_url": "https://example.test/1", "host": "example.test" }),
        test_bridge(json!({})),
        500,
    )
    .expect("hook runs")
    .expect("hook result");

    assert_eq!(out["filename"], "local.mp4");
}

#[test]
fn rejects_syntax_errors_runtime_imports_and_cross_file_reexports() {
    let syntax_err = transpile_typescript("broken.ts", "export function on_capture_enrich( {")
        .expect_err("syntax error must fail");
    assert!(syntax_err.to_string().contains("parse error"));

    let import_err = transpile_typescript(
        "runtime_import.ts",
        r#"import { helper } from "./helper"; export function on_capture_enrich() { return { filename: helper() }; }"#,
    )
    .expect_err("runtime import must fail");
    assert!(import_err.to_string().contains("runtime import"));

    let reexport_err = transpile_typescript(
        "reexport.ts",
        r#"export { on_capture_enrich } from "./other";"#,
    )
    .expect_err("cross-file re-export must fail");
    assert!(reexport_err.to_string().contains("re-export"));

    let rename_err = transpile_typescript(
        "rename.ts",
        r#"function enrich() { return null; } export { enrich as on_capture_enrich };"#,
    )
    .expect_err("renamed export must fail");
    assert!(rename_err.to_string().contains("renamed export"));
}

#[test]
fn invalid_ts_package_surfaces_invalid_status_during_registry_reload() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let pkg_dir = tmp.path().join("plugins/community.bad-ts");
    std::fs::create_dir_all(&pkg_dir).expect("mkdir");
    std::fs::write(
        pkg_dir.join("manifest.json"),
        serde_json::to_string_pretty(&json!({
            "schema_version": 1,
            "id": "community.bad-ts",
            "name": "Broken TS",
            "version": "1.0.0",
            "runtime": "ts",
            "entry": "plugin.ts",
            "host_patterns": ["broken.example.test"],
            "capabilities": ["capture"]
        }))
        .unwrap(),
    )
    .unwrap();
    std::fs::write(
        pkg_dir.join("plugin.ts"),
        "export function on_capture_enrich(req: { broken {",
    )
    .unwrap();

    let store = adm_store::TaskStore::open_in_memory().expect("store");
    let registry = crate::PluginRegistry::new(tmp.path().to_path_buf(), store, None);
    let summary = registry
        .get_summary("community.bad-ts")
        .expect("broken TS plugin recorded");
    assert_eq!(summary.status, adm_ipc::PluginStatus::Invalid);
    assert!(!summary.enabled);
    assert!(summary
        .last_diagnostic
        .as_deref()
        .is_some_and(|msg| msg.contains("TypeScript parse error")));
}
