use std::collections::BTreeMap;

use adm_ipc::{CaptureEnrichRequestDto, PluginRuntimeKind, PluginStatus};
use serde_json::json;

use crate::common::connect_ws;

use super::{
    enrich_capture_ws, ensure_example_wasm_bytes, find_plugin, list_plugins_ws, reload_plugins_ws,
    spawn_isolated_plugin_daemon, update_plugin_settings_ws, write_js_plugin, write_wasm_plugin,
    TEST_TOKEN,
};

fn wasm_capture_manifest(id: &str, priority: i32, host_patterns: &[&str]) -> serde_json::Value {
    json!({
        "schema_version": 1,
        "id": id,
        "name": format!("Wasm Plugin {id}"),
        "version": "0.1.0",
        "runtime": "wasm",
        "entry": "plugin.wasm",
        "priority": priority,
        "host_patterns": host_patterns,
        "capabilities": ["capture"],
        "settings_schema": {
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "filename_prefix": { "type": "string", "default": "" },
                "extra_tag": { "type": "string", "default": "" }
            }
        }
    })
}

#[tokio::test]
async fn real_wasm_wit_component_executes_capture_enrich_with_js_parity() {
    let ctx = spawn_isolated_plugin_daemon("wasm_parity").await;
    let mut ws = connect_ws(ctx.addr, TEST_TOKEN).await;
    let mut seq = 0u64;

    let wasm_bytes = ensure_example_wasm_bytes();
    write_wasm_plugin(
        &ctx.plugins_dir,
        "community.wasm-enrich",
        &wasm_capture_manifest("community.wasm-enrich", 200, &["wasm.example.test"]),
        "plugin.wasm",
        wasm_bytes,
    );

    let list = reload_plugins_ws(&mut ws, &mut seq).await;
    let summary = find_plugin(&list.plugins, "community.wasm-enrich");
    assert_eq!(summary.runtime, PluginRuntimeKind::Wasm);
    assert_eq!(summary.status, PluginStatus::Active);
    assert!(summary.enabled);

    let set_res = update_plugin_settings_ws(
        &mut ws,
        &mut seq,
        "community.wasm-enrich",
        json!({ "filename_prefix": "WASM_", "extra_tag": "compiled-wit" }),
    )
    .await;
    assert!(set_res.ok, "update settings failed: {:?}", set_res.message);

    let out = enrich_capture_ws(
        &mut ws,
        &mut seq,
        CaptureEnrichRequestDto {
            page_url: "https://wasm.example.test/v/1".into(),
            host: "wasm.example.test".into(),
            page_title: Some("Fallback Title".into()),
            fields: BTreeMap::from([("title".into(), Some("Alpine Sunrise".into()))]),
            ..Default::default()
        },
    )
    .await;

    assert_eq!(out.matched_plugin_ids, vec!["community.wasm-enrich"]);
    assert_eq!(out.filename.as_deref(), Some("WASM_Alpine Sunrise.mp4"));
    assert_eq!(out.tags, vec!["wasm-wit", "compiled-wit"]);
    assert_eq!(out.metadata.get("runtime").map(String::as_str), Some("wasm"));
    assert!(out.diagnostics.is_empty(), "unexpected diagnostics: {:?}", out.diagnostics);

    // Invalid response schema emitted by Wasm component is caught by Draft 2020-12 validator
    let invalid_out = enrich_capture_ws(
        &mut ws,
        &mut seq,
        CaptureEnrichRequestDto {
            page_url: "https://wasm.example.test/v/bad".into(),
            host: "wasm.example.test".into(),
            fields: BTreeMap::from([("trigger_invalid_schema".into(), Some("1".into()))]),
            ..Default::default()
        },
    )
    .await;
    assert!(invalid_out.filename.is_none());
    assert!(
        invalid_out
            .diagnostics
            .iter()
            .any(|d| d.contains("schema invalid")),
        "expected schema invalid diagnostic, got {:?}",
        invalid_out.diagnostics
    );
}

#[tokio::test]
async fn mixed_js_and_wasm_pipeline_runs_in_deterministic_priority_order() {
    let ctx = spawn_isolated_plugin_daemon("wasm_js_mixed").await;
    let mut ws = connect_ws(ctx.addr, TEST_TOKEN).await;
    let mut seq = 0u64;

    let wasm_bytes = ensure_example_wasm_bytes();
    write_wasm_plugin(
        &ctx.plugins_dir,
        "community.wasm-top",
        &wasm_capture_manifest("community.wasm-top", 250, &["mixed.example.test"]),
        "plugin.wasm",
        wasm_bytes,
    );

    write_js_plugin(
        &ctx.plugins_dir,
        "community.js-second",
        &json!({
            "schema_version": 1,
            "id": "community.js-second",
            "name": "JS Secondary",
            "version": "1.0.0",
            "runtime": "js",
            "entry": "plugin.js",
            "priority": 150,
            "host_patterns": ["mixed.example.test"],
            "capabilities": ["capture"]
        }),
        Some((
            "plugin.js",
            r#"
            function on_capture_enrich(req) {
              return {
                filename: "js-fallback-name.mp4",
                category: "MixedMedia",
                tags: ["js-sandbox"],
                metadata: { runtime: "js", secondary: "from-js" }
              };
            }
            "#,
        )),
    );

    let _ = reload_plugins_ws(&mut ws, &mut seq).await;

    // Wasm (prio 250) runs before JS (prio 150): Wasm wins filename & runtime metadata,
    // JS contributes category, tag, and non-colliding metadata key
    let merged = enrich_capture_ws(
        &mut ws,
        &mut seq,
        CaptureEnrichRequestDto {
            page_url: "https://mixed.example.test/clip".into(),
            host: "mixed.example.test".into(),
            fields: BTreeMap::from([("title".into(), Some("Dual Track".into()))]),
            ..Default::default()
        },
    )
    .await;

    assert_eq!(
        merged.matched_plugin_ids,
        vec!["community.wasm-top", "community.js-second"]
    );
    assert_eq!(merged.filename.as_deref(), Some("Dual Track.mp4"));
    assert_eq!(merged.category.as_deref(), Some("MixedMedia"));
    assert_eq!(merged.tags, vec!["wasm-wit", "js-sandbox"]);
    assert_eq!(merged.metadata.get("runtime").map(String::as_str), Some("wasm"));
    assert_eq!(
        merged.metadata.get("secondary").map(String::as_str),
        Some("from-js")
    );

    // When Wasm abstains (returns None), JS seamlessly wins filename
    let fallthrough = enrich_capture_ws(
        &mut ws,
        &mut seq,
        CaptureEnrichRequestDto {
            page_url: "https://mixed.example.test/clip2".into(),
            host: "mixed.example.test".into(),
            fields: BTreeMap::from([("abstain".into(), Some("1".into()))]),
            ..Default::default()
        },
    )
    .await;
    assert_eq!(fallthrough.matched_plugin_ids, vec!["community.js-second"]);
    assert_eq!(fallthrough.filename.as_deref(), Some("js-fallback-name.mp4"));
}

#[tokio::test]
async fn wasm_infinite_loop_hits_fuel_budget_and_isolates_while_js_continues() {
    let ctx = spawn_isolated_plugin_daemon("wasm_fuel_limit").await;
    let mut ws = connect_ws(ctx.addr, TEST_TOKEN).await;
    let mut seq = 0u64;

    let wasm_bytes = ensure_example_wasm_bytes();
    write_wasm_plugin(
        &ctx.plugins_dir,
        "community.wasm-runaway",
        &wasm_capture_manifest("community.wasm-runaway", 300, &["fuel.example.test"]),
        "plugin.wasm",
        wasm_bytes,
    );

    write_js_plugin(
        &ctx.plugins_dir,
        "community.js-survivor",
        &json!({
            "schema_version": 1,
            "id": "community.js-survivor",
            "name": "Survivor",
            "version": "1.0.0",
            "runtime": "js",
            "entry": "plugin.js",
            "priority": 100,
            "host_patterns": ["fuel.example.test"],
            "capabilities": ["capture"]
        }),
        Some((
            "plugin.js",
            r#"function on_capture_enrich() { return { filename: "survived-wasm-fuel.mp4" }; }"#,
        )),
    );

    let _ = reload_plugins_ws(&mut ws, &mut seq).await;

    let out = enrich_capture_ws(
        &mut ws,
        &mut seq,
        CaptureEnrichRequestDto {
            page_url: "https://fuel.example.test/loop".into(),
            host: "fuel.example.test".into(),
            fields: BTreeMap::from([("trigger_infinite_loop".into(), Some("1".into()))]),
            ..Default::default()
        },
    )
    .await;

    assert_eq!(out.filename.as_deref(), Some("survived-wasm-fuel.mp4"));
    assert_eq!(out.matched_plugin_ids, vec!["community.js-survivor"]);
    assert!(
        out.diagnostics
            .iter()
            .any(|d| d.to_ascii_lowercase().contains("fuel")),
        "expected fuel budget diagnostic, got {:?}",
        out.diagnostics
    );

    let list = list_plugins_ws(&mut ws, &mut seq).await;
    let runaway = find_plugin(&list.plugins, "community.wasm-runaway");
    assert!(
        runaway
            .last_diagnostic
            .as_deref()
            .is_some_and(|d| d.to_ascii_lowercase().contains("fuel")),
        "expected persisted fuel diagnostic on runaway plugin, got {:?}",
        runaway.last_diagnostic
    );
}

#[tokio::test]
async fn corrupt_wasm_bytes_are_detected_on_load_and_marked_invalid() {
    let ctx = spawn_isolated_plugin_daemon("wasm_corrupt").await;
    let mut ws = connect_ws(ctx.addr, TEST_TOKEN).await;
    let mut seq = 0u64;

    write_wasm_plugin(
        &ctx.plugins_dir,
        "community.wasm-corrupt",
        &wasm_capture_manifest("community.wasm-corrupt", 100, &["corrupt.example.test"]),
        "plugin.wasm",
        b"\x00asm-corrupt-garbage-bytes-not-a-component",
    );

    let list = reload_plugins_ws(&mut ws, &mut seq).await;
    let corrupt = find_plugin(&list.plugins, "community.wasm-corrupt");
    assert_eq!(corrupt.status, PluginStatus::Invalid);
    assert!(!corrupt.enabled);
    assert!(
        corrupt
            .last_diagnostic
            .as_deref()
            .is_some_and(|d| d.to_ascii_lowercase().contains("wasm")),
        "expected invalid wasm diagnostic, got {:?}",
        corrupt.last_diagnostic
    );
}
