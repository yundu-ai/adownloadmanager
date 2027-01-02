use std::path::PathBuf;
use std::time::Instant;

use adm_ipc::PluginPermissionsDto;
use serde_json::json;

use crate::host::PluginHostBridge;
use crate::permissions::PermissionGuard;
use crate::runtime::js::invoke_js_hook;
use crate::runtime::ts::transpile_typescript;
use crate::runtime::HookKind;
use crate::PluginError;

fn make_bridge(plugin_id: &str, settings: serde_json::Value) -> PluginHostBridge {
    PluginHostBridge::new(
        settings,
        PermissionGuard {
            plugin_id: plugin_id.to_string(),
            granted: PluginPermissionsDto::default(),
            data_root: PathBuf::from("/tmp/adm-js-test"),
            plugin_data_dir: PathBuf::from(format!("/tmp/adm-js-test/{plugin_id}")),
            allowed_artifact_dirs: Vec::new(),
        },
        None,
    )
}

#[test]
fn js_invocations_isolate_global_state_across_calls() {
    let source = r#"
        globalThis.__leaked = (globalThis.__leaked || 0) + 1;
        let lexicalCount = 0;
        lexicalCount += 1;
        function on_capture_enrich(req) {
            return {
                filename: "call_" + globalThis.__leaked + "_" + lexicalCount + "_" + req.n + ".mp4",
                title: "t"
            };
        }
    "#;

    for n in 1..=5 {
        let out = invoke_js_hook(
            source,
            HookKind::CaptureEnrich,
            &json!({ "n": n }),
            make_bridge("test.isolation", json!({})),
            1_000,
        )
        .expect("js hook must succeed")
        .expect("must return object");
        assert_eq!(
            out["filename"].as_str(),
            Some(format!("call_1_1_{n}.mp4").as_str()),
            "global or lexical state leaked across JS invocations"
        );
    }
}

#[test]
fn js_invocations_isolate_prototype_pollution_and_nonconfigurable_globals() {
    let adversarial = r#"
        try { Object.prototype.__admPolluted = "yes"; } catch (_) {}
        Object.defineProperty(globalThis, "__admStuck", { value: 42, configurable: false });
        function on_capture_enrich() {
            return { filename: "adv.mp4" };
        }
    "#;
    let out1 = invoke_js_hook(
        adversarial,
        HookKind::CaptureEnrich,
        &json!({}),
        make_bridge("test.adv", json!({})),
        1_000,
    )
    .expect("adversarial hook call must complete")
    .expect("must return object");
    assert_eq!(out1["filename"].as_str(), Some("adv.mp4"));

    let probe = r#"
        function on_capture_enrich() {
            return {
                filename: "clean_" + String(({}).__admPolluted) + "_" + String(globalThis.__admStuck) + ".mp4"
            };
        }
    "#;
    let out2 = invoke_js_hook(
        probe,
        HookKind::CaptureEnrich,
        &json!({}),
        make_bridge("test.probe", json!({})),
        1_000,
    )
    .expect("probe hook must succeed")
    .expect("must return object");
    assert_eq!(
        out2["filename"].as_str(),
        Some("clean_undefined_undefined.mp4"),
        "prototype pollution or non-configurable global leaked across invocations"
    );
}

#[test]
fn js_worker_recovers_cleanly_after_loop_or_timeout_error() {
    let bad_loop = r#"
        function on_capture_enrich() {
            while (true) {}
        }
    "#;
    let err = invoke_js_hook(
        bad_loop,
        HookKind::CaptureEnrich,
        &json!({}),
        make_bridge("test.loop", json!({})),
        150,
    )
    .expect_err("infinite loop must fail via loop limit or timeout");
    assert!(
        matches!(err, PluginError::Runtime(_) | PluginError::Timeout(_)),
        "unexpected error variant: {err:?}"
    );

    let healthy = r#"
        function on_capture_enrich(req) {
            return { filename: req.name + ".mp4" };
        }
    "#;
    let out = invoke_js_hook(
        healthy,
        HookKind::CaptureEnrich,
        &json!({ "name": "recovered" }),
        make_bridge("test.healthy", json!({})),
        1_000,
    )
    .expect("subsequent healthy call must succeed after error")
    .expect("must return object");
    assert_eq!(out["filename"].as_str(), Some("recovered.mp4"));
}

#[test]
#[ignore = "manual release benchmark for invoke_js_hook on builtin Douyin plugin"]
fn bench_douyin_50_invocations() {
    let ts_src = include_str!("../../../../../plugins/builtin/douyin/plugin.ts");
    let js_src =
        transpile_typescript("plugin.ts", ts_src).expect("douyin plugin.ts must transpile");
    let settings = json!({
        "filename_template": "{author} - {description}",
        "strip_hashtags": true,
        "strip_at_prefix": true,
        "append_video_id": true,
        "max_filename_length": 120,
    });
    let req = json!({
        "page_url": "https://www.douyin.com/video/7399123456789012345",
        "page_title": "抖音-记录美好生活",
        "fields": {
            "author": "@测试作者",
            "description": "这是一条测试视频标题 #热门 #douyin ...展开",
            "video_id": "7399123456789012345",
        },
        "media": [{ "url": "https://v.douyin.com/play.mp4", "mime": "video/mp4" }]
    });

    // Warmup
    for _ in 0..5 {
        let out = invoke_js_hook(
            &js_src,
            HookKind::CaptureEnrich,
            &req,
            make_bridge("builtin.douyin", settings.clone()),
            2_000,
        )
        .expect("warmup must succeed");
        assert!(out.is_some());
    }

    let start = Instant::now();
    for _ in 0..50 {
        let out = invoke_js_hook(
            &js_src,
            HookKind::CaptureEnrich,
            &req,
            make_bridge("builtin.douyin", settings.clone()),
            2_000,
        )
        .expect("bench call must succeed");
        assert!(out.is_some());
    }
    let elapsed = start.elapsed();
    let total_ms = elapsed.as_secs_f64() * 1000.0;
    println!(
        "bench_douyin_50_invocations: total={total_ms:.2} ms, per_call={:.3} ms",
        total_ms / 50.0
    );
}

#[test]
fn official_video_capture_scripts_name_active_posts() {
    for (source, fields, expected) in [
        (
            include_str!("../../../../../plugins/official/rednote-capture/plugin.js"),
            json!({"author": "作者", "title": "标题 - 小红书", "note_id": "abc"}),
            "作者 - 标题.mp4",
        ),
        (
            include_str!("../../../../../plugins/official/telegram-capture/plugin.js"),
            json!({"channel": "News", "post": "https://t.me/news/42", "summary": "Daily"}),
            "News - 42 - Daily.mp4",
        ),
    ] {
        let result = invoke_js_hook(
            source,
            HookKind::CaptureEnrich,
            &json!({ "fields": fields }),
            make_bridge("test.capture", json!({})),
            1_000,
        )
        .unwrap()
        .unwrap();
        assert_eq!(result["filename"], expected);
    }
}
