use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use adm_ipc::{
    CaptureEnrichRequestDto, MessageBody, OfferAction, OfferDownloadRequest,
    UpdatePluginSettingsRequest,
};
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::common::{connect_ws, list_tasks, send_req, wait_for_tasks_completed};

use super::{
    approve_plugin_ws, enrich_capture_ws, reload_plugins_ws, spawn_isolated_plugin_daemon,
    write_js_plugin, TEST_TOKEN,
};

#[tokio::test]
async fn priority_ranking_prefers_high_priority_exact_builtin_over_low_priority_wildcard_user() {
    let ctx = spawn_isolated_plugin_daemon("review-priority-order").await;
    let mut ws = connect_ws(ctx.addr, TEST_TOKEN).await;
    let mut seq = 1u64;

    write_js_plugin(
        &ctx.plugins_dir,
        "community.low-wildcard",
        &json!({
            "schema_version": 1,
            "id": "community.low-wildcard",
            "name": "Low Priority Wildcard",
            "version": "1.0.0",
            "runtime": "js",
            "entry": "plugin.js",
            "priority": 10,
            "host_patterns": ["*"],
            "capabilities": ["capture"]
        }),
        Some((
            "plugin.js",
            r#"function on_capture_enrich() { return { filename: "wildcard-wrong.mp4", tags: ["wildcard"] }; }"#,
        )),
    );
    let _ = reload_plugins_ws(&mut ws, &mut seq).await;

    let mut fields = BTreeMap::new();
    fields.insert("author".into(), Some("@Alice".into()));
    fields.insert("description".into(), Some("Sunset dance展开".into()));
    fields.insert("video_uri".into(), Some("tos-cn-vd-basketball".into()));
    let resp = enrich_capture_ws(
        &mut ws,
        &mut seq,
        CaptureEnrichRequestDto {
            page_url: "https://www.douyin.com/video/123456".into(),
            host: "www.douyin.com".into(),
            fields,
            media: vec![
                adm_ipc::CaptureMediaCandidateDto {
                    url: "https://v26.douyinvod.com/video/tos-cn-vd-other/stream.mp4".into(),
                    kind: Some("mp4".into()),
                    mime: Some("video/mp4".into()),
                    ..Default::default()
                },
                adm_ipc::CaptureMediaCandidateDto {
                    url: "https://v26.douyinvod.com/video/tos-cn-vd-basketball/stream.mp4".into(),
                    kind: Some("mp4".into()),
                    mime: Some("video/mp4".into()),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    )
    .await;

    assert_eq!(resp.filename.as_deref(), Some("Alice - Sunset dance.mp4"));
    assert_eq!(
        resp.preferred_media_urls,
        vec!["https://v26.douyinvod.com/video/tos-cn-vd-basketball/stream.mp4"]
    );
    assert_eq!(
        resp.matched_plugin_ids,
        vec!["builtin.douyin", "community.low-wildcard"]
    );
    assert!(resp.tags.contains(&"douyin".to_string()));
    assert!(resp.tags.contains(&"wildcard".to_string()));
}

#[tokio::test]
async fn douyin_append_video_id_survives_max_filename_length_truncation() {
    let ctx = spawn_isolated_plugin_daemon("review-douyin-id-suffix").await;
    let mut ws = connect_ws(ctx.addr, TEST_TOKEN).await;
    let mut seq = 1u64;

    let update = send_req(
        &mut ws,
        seq,
        MessageBody::UpdatePluginSettings(UpdatePluginSettingsRequest {
            plugin_id: "builtin.douyin".into(),
            settings: json!({
                "filename_template": "{author} - {description}",
                "strip_hashtags": false,
                "strip_at_prefix": true,
                "append_video_id": true,
                "max_filename_length": 36
            }),
        }),
    )
    .await;
    seq += 1;
    let MessageBody::PluginActionResult(res) = update.body else {
        panic!("expected PluginActionResult");
    };
    assert!(res.ok);

    let mut fields = BTreeMap::new();
    fields.insert("author".into(), Some("@Creator".into()));
    fields.insert(
        "description".into(),
        Some("A very long video caption that exceeds the thirty six character budget".into()),
    );
    fields.insert("video_id".into(), Some("739912345".into()));

    let resp = enrich_capture_ws(
        &mut ws,
        &mut seq,
        CaptureEnrichRequestDto {
            page_url: "https://www.douyin.com/video/739912345".into(),
            host: "www.douyin.com".into(),
            fields,
            media: vec![adm_ipc::CaptureMediaCandidateDto {
                url: "https://v26.douyinvod.com/video.webm".into(),
                kind: Some("webm".into()),
                mime: Some("video/webm".into()),
                ..Default::default()
            }],
            ..Default::default()
        },
    )
    .await;

    let filename = resp.filename.expect("expected filename");
    assert!(
        filename.ends_with("[739912345].webm"),
        "video_id suffix and native .webm extension must survive truncation, got {filename}"
    );
    let stem_len = filename.strip_suffix(".webm").unwrap().chars().count();
    assert!(
        stem_len <= 36,
        "stem length {stem_len} exceeded max_filename_length 36: {filename}"
    );
}

#[tokio::test]
async fn offer_download_propagates_plugin_enrichment_and_strips_internal_headers() {
    let ctx = spawn_isolated_plugin_daemon("review-offer-enrichment").await;
    let mut ws = connect_ws(ctx.addr, TEST_TOKEN).await;

    let captured_headers: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let captured_clone = Arc::clone(&captured_headers);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let http_addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        for _ in 0..4 {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let cap = Arc::clone(&captured_clone);
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                if let Ok(n) = stream.read(&mut buf).await {
                    let req = String::from_utf8_lossy(&buf[..n]).to_string();
                    cap.lock().unwrap().push(req);
                    let body = b"offer-payload-bytes";
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: video/mp4\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(resp.as_bytes()).await;
                    let _ = stream.write_all(body).await;
                }
            });
        }
    });

    let mut headers = HashMap::new();
    headers.insert("X-ADM-Metadata".into(), r#"{"secret":"leak"}"#.into());
    headers.insert("X-ADM-Category".into(), "Leak".into());
    headers.insert("Referer".into(), "https://www.douyin.com/".into());

    let mut plugin_metadata = BTreeMap::new();
    plugin_metadata.insert("author".into(), "Alice".into());
    plugin_metadata.insert("platform".into(), "douyin".into());

    let offer_dec = send_req(
        &mut ws,
        1,
        MessageBody::OfferDownload(OfferDownloadRequest {
            url: format!("http://{http_addr}/video.mp4"),
            filename: Some("Alice - Demo.mp4".into()),
            headers,
            method: Some("GET".into()),
            category: Some("Video".into()),
            subdirectory: Some("Douyin/Alice".into()),
            plugin_metadata: plugin_metadata.clone(),
            ..Default::default()
        }),
    )
    .await;

    let MessageBody::DownloadDecision {
        pending_confirmation: true,
        offer_id: Some(offer_id),
        ..
    } = offer_dec.body
    else {
        panic!("expected pending offer, got {:?}", offer_dec.body);
    };

    let list_reply = send_req(&mut ws, 2, MessageBody::ListPendingOffers).await;
    let MessageBody::PendingOffersList { offers } = list_reply.body else {
        panic!("expected PendingOffersList");
    };
    let dto = offers.iter().find(|o| o.offer_id == offer_id).unwrap();
    assert_eq!(dto.category, "Video");
    assert!(
        dto.save_dir.ends_with("Douyin/Alice") || dto.save_dir.ends_with(r"Douyin\Alice"),
        "expected subdirectory appended to save_dir, got {}",
        dto.save_dir
    );
    assert_eq!(dto.plugin_metadata, plugin_metadata);

    let _ = send_req(
        &mut ws,
        3,
        MessageBody::RespondDownloadOffer {
            offer_id,
            action: OfferAction::StartNow,
            filename: Some(dto.filename.clone()),
            category: Some(dto.category.clone()),
            save_dir: Some(dto.save_dir.clone()),
            queue_id: None,
            conflict_policy: None,
            description: None,
            expected_checksum: None,
            open_publish_draft_on_complete: false,
        },
    )
    .await;

    let mut list_seq = 4u64;
    let tasks = list_tasks(&mut ws, &mut list_seq).await;
    let tids: Vec<String> = tasks.into_iter().map(|t| t.task_id).collect();
    assert_eq!(tids.len(), 1);
    wait_for_tasks_completed(&mut ws, &tids, Duration::from_secs(10)).await;
    server.abort();

    let seen = captured_headers.lock().unwrap();
    assert!(!seen.is_empty());
    for raw in seen.iter() {
        let lower = raw.to_ascii_lowercase();
        assert!(
            !lower.contains("x-adm-metadata") && !lower.contains("x-adm-category"),
            "internal X-ADM-* header leaked outbound: {raw}"
        );
    }
}

#[tokio::test]
async fn download_file_automatically_resolves_page_url_via_approved_plugin() {
    let ctx = spawn_isolated_plugin_daemon("review-download-file-resolve").await;
    let mut ws = connect_ws(ctx.addr, TEST_TOKEN).await;
    let mut seq = 1u64;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let http_addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        for _ in 0..6 {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                if let Ok(n) = stream.read(&mut buf).await {
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let path = req
                        .lines()
                        .next()
                        .and_then(|l| l.split_whitespace().nth(1))
                        .unwrap_or("/");
                    if path == "/watch/42" {
                        let body = format!(
                            r#"{{"download_url":"http://{http_addr}/cdn/resolved.bin","filename":"resolved-42.bin"}}"#
                        );
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        );
                        let _ = stream.write_all(resp.as_bytes()).await;
                    } else {
                        let body = b"resolved-binary-data-42";
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        );
                        let _ = stream.write_all(resp.as_bytes()).await;
                        let _ = stream.write_all(body).await;
                    }
                }
            });
        }
    });

    write_js_plugin(
        &ctx.plugins_dir,
        "community.auto-resolver",
        &json!({
            "schema_version": 1,
            "id": "community.auto-resolver",
            "name": "Auto URL Resolver",
            "version": "1.0.0",
            "runtime": "js",
            "entry": "plugin.js",
            "host_patterns": ["127.0.0.1"],
            "capabilities": ["resolve_url"],
            "permissions": { "network": { "domains": ["127.0.0.1"] } }
        }),
        Some((
            "plugin.js",
            r#"
function on_resolve_url(req) {
  if (req.url.indexOf('/watch/') === -1) return null;
  var resp = adm.httpRequest({ method: 'GET', url: req.url });
  var data = JSON.parse(resp.body);
  return {
    download_url: data.download_url,
    filename: data.filename,
    subdirectory: 'Resolved'
  };
}
"#,
        )),
    );

    let _ = reload_plugins_ws(&mut ws, &mut seq).await;
    approve_plugin_ws(&mut ws, &mut seq, "community.auto-resolver").await;

    let reply = send_req(
        &mut ws,
        seq,
        MessageBody::DownloadFile {
            url: format!("http://{http_addr}/watch/42"),
            filename: None,
            headers: HashMap::new(),
            max_connections: Some(1),
            speed_limit_bps: None,
            conflict_policy: None,
            method: None,
            post_body_b64: None,
            expected_checksum: None,
            proxy_override: None,
            save_dir: None,
            queue_id: None,
            start_now: Some(true),
            completion_action: None,
        },
    )
    .await;
    let MessageBody::DownloadDecision {
        accepted: true,
        task_id: Some(tid),
        ..
    } = reply.body
    else {
        panic!("expected accepted DownloadDecision, got {:?}", reply.body);
    };

    wait_for_tasks_completed(&mut ws, &[tid], Duration::from_secs(10)).await;
    server.abort();

    let expected_path = ctx
        .download_dir
        .join("General")
        .join("Resolved")
        .join("resolved-42.bin");
    let alt_path = ctx.download_dir.join("Resolved").join("resolved-42.bin");
    let landed = if expected_path.is_file() {
        expected_path
    } else {
        alt_path
    };
    assert!(
        landed.is_file(),
        "expected resolved file to land under Resolved/resolved-42.bin in {:?}",
        ctx.download_dir
    );
    assert_eq!(std::fs::read(&landed).unwrap(), b"resolved-binary-data-42");
}
