use std::collections::BTreeMap;
use std::sync::Arc;

use adm_ipc::{CaptureEnrichRequestDto, CaptureMediaCandidateDto, OfferAction};
use serde_json::json;
use tokio::time::{sleep, timeout, Duration};

use crate::common::{
    connect_ws, list_tasks, make_payload, offer_get_ws, respond_offer_ws, spawn_mock_range_server,
};

use super::{
    enrich_capture_ws, find_plugin, list_plugins_ws, reload_plugins_ws,
    spawn_isolated_plugin_daemon, update_plugin_settings_ws, write_js_plugin, TEST_TOKEN,
};

#[tokio::test]
async fn builtin_douyin_enrich_cleaning_settings_and_schema_validation() {
    let ctx = spawn_isolated_plugin_daemon("douyin_settings").await;
    let mut ws = connect_ws(ctx.addr, TEST_TOKEN).await;
    let mut seq = 0u64;

    let req = CaptureEnrichRequestDto {
        page_url: "https://www.douyin.com/video/7412345678901234567".into(),
        host: "www.douyin.com".into(),
        page_title: Some("抖音-记录美好生活".into()),
        fields: BTreeMap::from([
            ("author".into(), Some("  @摄影师:小王\n ".into())),
            (
                "description".into(),
                Some("海边/日落*慢动作?\n超美 #旅行 #摄影 - 抖音".into()),
            ),
            ("video_id".into(), Some("7412345678901234567".into())),
        ]),
        media: vec![CaptureMediaCandidateDto {
            url: "https://v26.douyinvod.com/stream/abc?mime_type=video_mp4".into(),
            kind: Some("mp4".into()),
            mime: Some("video/mp4".into()),
            ..Default::default()
        }],
        ..Default::default()
    };

    // Default settings clean @ prefix, newlines, illegal chars, and platform suffix
    let default_out = enrich_capture_ws(&mut ws, &mut seq, req.clone()).await;
    assert_eq!(
        default_out.filename.as_deref(),
        Some("摄影师 小王 - 海边 日落 慢动作 超美 #旅行 #摄影.mp4")
    );
    assert_eq!(default_out.metadata.get("platform").map(String::as_str), Some("douyin"));
    assert_eq!(default_out.metadata.get("author").map(String::as_str), Some("摄影师 小王"));
    assert_eq!(
        default_out.metadata.get("video_id").map(String::as_str),
        Some("7412345678901234567")
    );
    assert!(default_out.tags.contains(&"douyin".to_string()));
    assert!(default_out.tags.contains(&"摄影师 小王".to_string()));

    // Non-mp4 native formats (.webm, .flv, .mov) must preserve their actual container extension!
    for (mime, url, expected_ext) in [
        ("video/webm", "https://v26.douyinvod.com/stream/v1.webm", ".webm"),
        ("video/x-flv", "https://v26.douyinvod.com/stream/v2.flv", ".flv"),
        ("video/quicktime", "https://v26.douyinvod.com/stream/v3.mov", ".mov"),
    ] {
        let mut fmt_req = req.clone();
        fmt_req.media = vec![CaptureMediaCandidateDto {
            url: url.into(),
            kind: None,
            mime: Some(mime.into()),
            ..Default::default()
        }];
        let out = enrich_capture_ws(&mut ws, &mut seq, fmt_req).await;
        assert!(
            out.filename.as_deref().is_some_and(|n| n.ends_with(expected_ext)),
            "expected extension {expected_ext} for {mime}, got {:?}",
            out.filename
        );
    }

    // Customize settings -> immediate effect on next capture
    let updated = update_plugin_settings_ws(
        &mut ws,
        &mut seq,
        "builtin.douyin",
        json!({
            "strip_hashtags": true,
            "filename_template": "[{author}] {description}",
            "append_video_id": true,
            "max_filename_length": 40
        }),
    )
    .await;
    assert!(updated.ok, "settings update failed: {:?}", updated.message);

    let short_req = CaptureEnrichRequestDto {
        page_url: "https://www.douyin.com/video/99887766".into(),
        host: "www.douyin.com".into(),
        fields: BTreeMap::from([
            ("author".into(), Some("@Alice".into())),
            ("description".into(), Some("Sunset Walk #beach #vlog".into())),
        ]),
        media: vec![CaptureMediaCandidateDto {
            url: "https://v26.douyinvod.com/clip.webm".into(),
            kind: Some("webm".into()),
            mime: Some("video/webm".into()),
            ..Default::default()
        }],
        ..Default::default()
    };
    let custom_out = enrich_capture_ws(&mut ws, &mut seq, short_req).await;
    assert_eq!(
        custom_out.filename.as_deref(),
        Some("[Alice] Sunset Walk [99887766].webm")
    );

    // Long description respects max_filename_length = 40
    let long_out = enrich_capture_ws(&mut ws, &mut seq, req).await;
    let long_name = long_out.filename.expect("expected truncated filename");
    assert!(long_name.ends_with(".mp4"));
    assert!(!long_name.contains('#'), "hashtags must be stripped: {long_name}");
    let stem = long_name.trim_end_matches(".mp4");
    assert!(
        stem.chars().count() <= 40,
        "stem exceeded 40 chars ({}): {stem}",
        stem.chars().count()
    );

    // Invalid settings (max_filename_length < 24) return Draft 2020-12 validation_errors and do not overwrite
    let invalid = update_plugin_settings_ws(
        &mut ws,
        &mut seq,
        "builtin.douyin",
        json!({ "max_filename_length": 5 }),
    )
    .await;
    assert!(!invalid.ok);
    assert!(
        !invalid.validation_errors.is_empty(),
        "expected Draft 2020-12 validation_errors"
    );

    let list = list_plugins_ws(&mut ws, &mut seq).await;
    let douyin = find_plugin(&list.plugins, "builtin.douyin");
    assert_eq!(douyin.settings["max_filename_length"], 40);
    assert_eq!(douyin.settings["strip_hashtags"], true);
}

#[tokio::test]
async fn builtin_douyin_degradation_chain_handles_missing_fields_cleanly() {
    let ctx = spawn_isolated_plugin_daemon("douyin_degrade").await;
    let mut ws = connect_ws(ctx.addr, TEST_TOKEN).await;
    let mut seq = 0u64;

    // 1. Author + video_id (no description, no media -> stem without forcing .mp4)
    let author_vid = enrich_capture_ws(
        &mut ws,
        &mut seq,
        CaptureEnrichRequestDto {
            page_url: "https://www.douyin.com/discover?modal_id=749900112233".into(),
            host: "www.douyin.com".into(),
            fields: BTreeMap::from([("author".into(), Some("@CreatorA".into()))]),
            ..Default::default()
        },
    )
    .await;
    assert_eq!(
        author_vid.filename.as_deref(),
        Some("CreatorA - 749900112233")
    );

    // 2. Description only with webm media -> keeps .webm extension
    let desc_only = enrich_capture_ws(
        &mut ws,
        &mut seq,
        CaptureEnrichRequestDto {
            page_url: "https://www.douyin.com/".into(),
            host: "www.douyin.com".into(),
            fields: BTreeMap::from([("description".into(), Some("Only Caption Here".into()))]),
            media: vec![CaptureMediaCandidateDto {
                url: "https://v26.douyinvod.com/clip.webm".into(),
                kind: Some("webm".into()),
                mime: Some("video/webm".into()),
                ..Default::default()
            }],
            ..Default::default()
        },
    )
    .await;
    assert_eq!(desc_only.filename.as_deref(), Some("Only Caption Here.webm"));

    // 3. Douyin NEVER falls back to HTML <head><title> when author/description/video_id are absent
    let no_html_title_fallback = enrich_capture_ws(
        &mut ws,
        &mut seq,
        CaptureEnrichRequestDto {
            page_url: "https://www.douyin.com/".into(),
            host: "www.douyin.com".into(),
            page_title: Some("深夜街头美食实拍 - 抖音".into()),
            ..Default::default()
        },
    )
    .await;
    assert!(
        no_html_title_fallback.filename.is_none(),
        "Douyin plugin must NOT use HTML <title> as filename, got {:?}",
        no_html_title_fallback.filename
    );

    // 4. Total empty + generic platform title -> None
    let empty_out = enrich_capture_ws(
        &mut ws,
        &mut seq,
        CaptureEnrichRequestDto {
            page_url: "https://www.douyin.com/".into(),
            host: "www.douyin.com".into(),
            page_title: Some("抖音-记录美好生活".into()),
            ..Default::default()
        },
    )
    .await;
    assert!(
        empty_out.filename.is_none(),
        "expected None filename for empty Douyin metadata, got {:?}",
        empty_out.filename
    );
}

#[tokio::test]
async fn builtin_douyin_enriched_filename_lands_on_disk_via_offer_download_flow() {
    let ctx = spawn_isolated_plugin_daemon("douyin_offer_e2e").await;
    let mut ws = connect_ws(ctx.addr, TEST_TOKEN).await;
    let mut seq = 0u64;

    let payload = Arc::new(make_payload(0x42, 32 * 1024));
    let media_url = spawn_mock_range_server(payload.clone(), 0, 0).await;

    let enriched = enrich_capture_ws(
        &mut ws,
        &mut seq,
        CaptureEnrichRequestDto {
            page_url: "https://www.douyin.com/video/740000111122223333".into(),
            host: "www.douyin.com".into(),
            page_title: Some("抖音-记录美好生活".into()),
            fields: BTreeMap::from([
                ("author".into(), Some("@海风日记".into())),
                ("description".into(), Some("青岛栈桥日出 - 抖音".into())),
            ]),
            media: vec![CaptureMediaCandidateDto {
                url: media_url.clone(),
                kind: Some("mp4".into()),
                mime: Some("video/mp4".into()),
                ..Default::default()
            }],
            ..Default::default()
        },
    )
    .await;
    let enriched_name = enriched.filename.expect("expected Douyin enriched filename");
    assert_eq!(enriched_name, "海风日记 - 青岛栈桥日出.mp4");

    // Pass enriched filename through OfferDownload -> RespondDownloadOffer(StartNow)
    let offer_id = offer_get_ws(&mut ws, &mut seq, 777, media_url, &enriched_name).await;
    respond_offer_ws(&mut ws, &mut seq, offer_id, OfferAction::StartNow).await;

    let completed = timeout(Duration::from_secs(10), async {
        loop {
            let tasks = list_tasks(&mut ws, &mut seq).await;
            if let Some(task) = tasks.into_iter().find(|t| t.filename == enriched_name) {
                if task.status.starts_with("completed") {
                    return task;
                }
            }
            sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .expect("timed out waiting for Douyin offer download task to complete");

    let landed_path = std::path::PathBuf::from(&completed.output_path);
    assert!(
        landed_path.starts_with(&ctx.download_dir),
        "expected output under download_dir {}, got {}",
        ctx.download_dir.display(),
        landed_path.display()
    );
    assert_eq!(
        landed_path.file_name().and_then(|n| n.to_str()),
        Some(enriched_name.as_str())
    );
    assert!(landed_path.is_file(), "expected file at {}", landed_path.display());
    assert_eq!(std::fs::read(&landed_path).unwrap(), *payload);
}

#[tokio::test]
async fn multi_plugin_pipeline_orders_priority_accumulates_and_falls_through() {
    let ctx = spawn_isolated_plugin_daemon("js_pipeline_order").await;
    let mut ws = connect_ws(ctx.addr, TEST_TOKEN).await;
    let mut seq = 0u64;

    write_js_plugin(
        &ctx.plugins_dir,
        "community.high-prio",
        &json!({
            "schema_version": 1,
            "id": "community.high-prio",
            "name": "High Priority",
            "version": "1.0.0",
            "runtime": "js",
            "entry": "plugin.js",
            "priority": 200,
            "host_patterns": ["media.example.test"],
            "capabilities": ["capture"]
        }),
        Some((
            "plugin.js",
            r#"
            function on_capture_enrich(req) {
              if (req.fields && req.fields.abstain === "1") return null;
              return {
                filename: "high-wins.mp4",
                category: "Videos",
                tags: ["high", "shared"],
                metadata: { owner: "high", from_high: "yes" }
              };
            }
            "#,
        )),
    );

    write_js_plugin(
        &ctx.plugins_dir,
        "community.low-prio",
        &json!({
            "schema_version": 1,
            "id": "community.low-prio",
            "name": "Low Priority",
            "version": "1.0.0",
            "runtime": "js",
            "entry": "plugin.js",
            "priority": 100,
            "host_patterns": ["*.example.test"],
            "capabilities": ["capture"]
        }),
        Some((
            "plugin.js",
            r#"
            function on_capture_enrich(req) {
              return {
                filename: "low-fallback.mp4",
                category: "Clips",
                tags: ["low", "shared"],
                metadata: { owner: "low", from_low: "yes" }
              };
            }
            "#,
        )),
    );

    let _ = reload_plugins_ws(&mut ws, &mut seq).await;

    // High priority wins single-value fields while tags & metadata accumulate across both
    let combined = enrich_capture_ws(
        &mut ws,
        &mut seq,
        CaptureEnrichRequestDto {
            page_url: "https://media.example.test/watch/1".into(),
            host: "media.example.test".into(),
            ..Default::default()
        },
    )
    .await;
    assert_eq!(
        combined.matched_plugin_ids,
        vec!["community.high-prio", "community.low-prio"]
    );
    assert_eq!(combined.filename.as_deref(), Some("high-wins.mp4"));
    assert_eq!(combined.category.as_deref(), Some("Videos"));
    assert_eq!(combined.tags, vec!["high", "shared", "low"]);
    assert_eq!(combined.metadata.get("owner").map(String::as_str), Some("high"));
    assert_eq!(combined.metadata.get("from_high").map(String::as_str), Some("yes"));
    assert_eq!(combined.metadata.get("from_low").map(String::as_str), Some("yes"));

    // High priority returning null cleanly falls through to low priority
    let fallthrough = enrich_capture_ws(
        &mut ws,
        &mut seq,
        CaptureEnrichRequestDto {
            page_url: "https://media.example.test/watch/2".into(),
            host: "media.example.test".into(),
            fields: BTreeMap::from([("abstain".into(), Some("1".into()))]),
            ..Default::default()
        },
    )
    .await;
    assert_eq!(fallthrough.matched_plugin_ids, vec!["community.low-prio"]);
    assert_eq!(fallthrough.filename.as_deref(), Some("low-fallback.mp4"));
    assert_eq!(fallthrough.category.as_deref(), Some("Clips"));
}

#[tokio::test]
async fn broken_throwing_invalid_schema_and_infinite_loop_js_plugins_are_isolated() {
    let ctx = spawn_isolated_plugin_daemon("js_fault_isolation").await;
    let mut ws = connect_ws(ctx.addr, TEST_TOKEN).await;
    let mut seq = 0u64;

    let faulty_specs = [
        (
            "community.js-syntax",
            340,
            "function on_capture_enrich( {",
        ),
        (
            "community.js-throw",
            330,
            "function on_capture_enrich() { throw new Error('boom-runtime'); }",
        ),
        (
            "community.js-bad-schema",
            320,
            "function on_capture_enrich() { return { filename: 12345, unknown_extra: true }; }",
        ),
        (
            "community.js-loop",
            310,
            "function on_capture_enrich() { while (true) {} }",
        ),
    ];

    for (id, prio, code) in faulty_specs {
        write_js_plugin(
            &ctx.plugins_dir,
            id,
            &json!({
                "schema_version": 1,
                "id": id,
                "name": id,
                "version": "1.0.0",
                "runtime": "js",
                "entry": "plugin.js",
                "priority": prio,
                "host_patterns": ["fault.example.test"],
                "capabilities": ["capture"]
            }),
            Some(("plugin.js", code)),
        );
    }

    write_js_plugin(
        &ctx.plugins_dir,
        "community.js-healthy",
        &json!({
            "schema_version": 1,
            "id": "community.js-healthy",
            "name": "Healthy Downstream",
            "version": "1.0.0",
            "runtime": "js",
            "entry": "plugin.js",
            "priority": 100,
            "host_patterns": ["fault.example.test"],
            "capabilities": ["capture"]
        }),
        Some((
            "plugin.js",
            r#"function on_capture_enrich() { return { filename: "healthy-survived.mp4", tags: ["healthy"] }; }"#,
        )),
    );

    let _ = reload_plugins_ws(&mut ws, &mut seq).await;

    let resp = enrich_capture_ws(
        &mut ws,
        &mut seq,
        CaptureEnrichRequestDto {
            page_url: "https://fault.example.test/video".into(),
            host: "fault.example.test".into(),
            ..Default::default()
        },
    )
    .await;

    assert_eq!(resp.filename.as_deref(), Some("healthy-survived.mp4"));
    assert_eq!(resp.matched_plugin_ids, vec!["community.js-healthy"]);
    assert_eq!(
        resp.diagnostics.len(),
        4,
        "expected 4 isolated diagnostics, got: {:?}",
        resp.diagnostics
    );

    let list = list_plugins_ws(&mut ws, &mut seq).await;
    for (id, _, _) in faulty_specs {
        let p = find_plugin(&list.plugins, id);
        assert!(
            p.last_diagnostic
                .as_deref()
                .is_some_and(|d| !d.trim().is_empty()),
            "expected persisted diagnostic for faulty plugin {id}"
        );
    }
}
