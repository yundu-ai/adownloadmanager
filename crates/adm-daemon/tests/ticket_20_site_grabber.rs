mod common;

use adm_ipc::{
    Envelope, GrabberDomainScope, GrabberLayoutMode, GrabberProjectConfigDto,
    GrabberProjectStatusDto, MessageBody, SiteLogin, REDACTED_SECRET,
};
use common::{connect_ws, send_req, spawn_test_daemon, temp_test_dir, wait_for_tasks_completed};
use futures_util::StreamExt;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::{timeout, Duration};
use tokio_tungstenite::tungstenite::Message;

struct MockRoute {
    content_type: &'static str,
    body: Vec<u8>,
    require_auth: bool,
}

async fn spawn_mock_site() -> (SocketAddr, HashMap<String, Vec<u8>>) {
    let logo_bytes = vec![0x89u8; 200];
    let bg_bytes = vec![0x77u8; 128];
    let tiny_bytes = vec![0x11u8; 16];
    let guide_bytes = b"%PDF-1.4 guide content ".repeat(48);
    let secret_bytes = b"%PDF-1.4 private secret ".repeat(24);
    let deep_bytes = vec![0x55u8; 160];

    let index_html = concat!(
        "<!doctype html><html><head><link rel=\"stylesheet\" href=\"/styles/site.css\"></head><body>",
        "<img src=\"/images/logo.png\"><img src=\"/images/tiny.png\">",
        "<img src=\"http://external.example/cdn/ad.png\">",
        "<a href=\"/docs/page1.html\">P1</a><a href=\"/index.html#top\">Self</a></body></html>"
    )
    .as_bytes()
    .to_vec();
    let site_css =
        b"@import \"extra.css\"; body { background: url('../images/bg.png'); }".to_vec();
    let extra_css = b"@import \"site.css\"; .x { color: red; }".to_vec();
    let page1_html = concat!(
        "<html><body><a href=\"/index.html\">Home</a><a href=\"/docs/guide.pdf\">Guide</a>",
        "<a href=\"/private/secret.pdf\">Secret</a><a href=\"/docs/nested/page2.html\">P2</a></body></html>"
    )
    .as_bytes()
    .to_vec();
    let page2_html = b"<html><body><img src=\"/docs/nested/deep.png\"></body></html>".to_vec();

    let expected = HashMap::from([
        ("logo.png".into(), logo_bytes.clone()),
        ("guide.pdf".into(), guide_bytes.clone()),
        ("secret.pdf".into(), secret_bytes.clone()),
    ]);
    let route_list: Vec<(&str, &str, Vec<u8>, bool)> = vec![
        ("/index.html", "text/html; charset=utf-8", index_html, false),
        ("/styles/site.css", "text/css", site_css, false),
        ("/styles/extra.css", "text/css", extra_css, false),
        ("/images/logo.png", "image/png", logo_bytes, false),
        ("/images/bg.png", "image/png", bg_bytes, false),
        ("/images/tiny.png", "image/png", tiny_bytes, false),
        ("/docs/page1.html", "text/html", page1_html, false),
        ("/docs/guide.pdf", "application/pdf", guide_bytes, false),
        ("/private/secret.pdf", "application/pdf", secret_bytes, true),
        ("/docs/nested/page2.html", "text/html", page2_html, false),
        ("/docs/nested/deep.png", "image/png", deep_bytes, false),
    ];
    let routes: Arc<HashMap<String, MockRoute>> = Arc::new(
        route_list
            .into_iter()
            .map(|(path, ct, body, auth)| {
                (
                    path.to_string(),
                    MockRoute {
                        content_type: ct,
                        body,
                        require_auth: auth,
                    },
                )
            })
            .collect(),
    );

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    // Base64("admin:pass123") == "YWRtaW46cGFzczEyMw=="
    let expected_basic = "Basic YWRtaW46cGFzczEyMw==".to_string();

    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let routes = routes.clone();
            let expected_basic = expected_basic.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 8192];
                let Ok(n) = sock.read(&mut buf).await else { return };
                if n == 0 { return; }
                let req = String::from_utf8_lossy(&buf[..n]);
                let mut lines = req.lines();
                let mut first = lines.next().unwrap_or("").split_whitespace();
                let method = first.next().unwrap_or("GET");
                let path = first.next().unwrap_or("/");
                let (mut cookie, mut auth) = (String::new(), String::new());
                for line in lines {
                    if let Some((k, v)) = line.split_once(':') {
                        if k.eq_ignore_ascii_case("cookie") {
                            cookie = v.trim().to_string();
                        } else if k.eq_ignore_ascii_case("authorization") {
                            auth = v.trim().to_string();
                        }
                    }
                }
                let Some(route) = routes.get(path) else {
                    let _ = sock
                        .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .await;
                    return;
                };
                if route.require_auth
                    && (!cookie.contains("sid=secret_cookie") || auth != expected_basic)
                {
                    let _ = sock
                        .write_all(b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"Site\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .await;
                    return;
                }
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                    route.content_type,
                    route.body.len()
                );
                let _ = sock.write_all(head.as_bytes()).await;
                if !method.eq_ignore_ascii_case("HEAD") {
                    let _ = sock.write_all(&route.body).await;
                }
            });
        }
    });
    (addr, expected)
}

fn make_cfg(
    project_id: &str,
    start_url: &str,
    target_dir: &std::path::Path,
    queue_id: &str,
) -> GrabberProjectConfigDto {
    GrabberProjectConfigDto {
        project_id: project_id.into(),
        name: project_id.into(),
        start_url: start_url.into(),
        max_depth: 1,
        domain_scope: GrabberDomainScope::SameHost,
        include_extensions: vec![],
        include_mime_prefixes: vec![],
        min_size_bytes: None,
        max_size_bytes: None,
        cookie_header: Some("sid=secret_cookie".into()),
        use_site_logins: true,
        max_concurrency: 4,
        polite_delay_ms: 0,
        target_dir: target_dir.to_string_lossy().into_owned(),
        layout_mode: GrabberLayoutMode::MirrorDirectory,
        queue_id: queue_id.into(),
        ..Default::default()
    }
}

async fn wait_grabber_state(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    project_id: &str,
    wanted_state: &str,
) -> GrabberProjectStatusDto {
    timeout(Duration::from_secs(12), async {
        while let Some(Ok(Message::Text(txt))) = ws.next().await {
            if let Ok(env) = serde_json::from_str::<Envelope>(&txt) {
                if let MessageBody::GrabberProjectUpdate { project } = env.body {
                    assert_ne!(
                        project.config.cookie_header.as_deref(),
                        Some("sid=secret_cookie"),
                        "ADR-0005: cookie_header must be redacted in WS broadcasts"
                    );
                    if project.config.project_id == project_id && project.state == wanted_state {
                        return project;
                    }
                }
            }
        }
        panic!("WS stream closed before grabber reached {wanted_state}");
    })
    .await
    .expect("timed out waiting for grabber state")
}

#[tokio::test]
async fn grabber_depth_cycles_filters_auth_stop_and_mirror_enqueue_e2e() {
    let dir = temp_test_dir("t20_grabber");
    let mirror_dir = dir.join("mirror_out");
    let flat_dir = dir.join("flat_out");
    let token = "tok_t20_grabber";
    let (ws_addr, _mgr, store) = spawn_test_daemon(dir.clone(), token).await;
    let (site_addr, expected_files) = spawn_mock_site().await;
    let start_url = format!("http://{site_addr}/index.html");
    let mut ws = connect_ws(ws_addr, token).await;

    // 1. Configure SiteLogin + custom GrabQueue.
    let MessageBody::SettingsSnapshot { mut settings, .. } =
        send_req(&mut ws, 1, MessageBody::GetSettings).await.body
    else {
        panic!("expected SettingsSnapshot");
    };
    settings.site_logins.push(SiteLogin {
        pattern: "127.0.0.1".into(),
        path_prefix: String::new(),
        protocol: "http".into(),
        username: "admin".into(),
        password: "pass123".into(),
        domain: None,
    });
    let _ = send_req(&mut ws, 2, MessageBody::UpdateSettings { settings }).await;
    let MessageBody::QueueList { queues } = send_req(
        &mut ws,
        3,
        MessageBody::CreateQueue {
            name: "GrabQueue".into(),
            max_concurrent: Some(4),
            queue_type: Default::default(),
            sync_interval_mins: None,
        },
    )
    .await
    .body
    else {
        panic!("expected QueueList");
    };
    let grab_q = queues.iter().find(|q| q.name == "GrabQueue").unwrap().queue_id.clone();

    // 2. Depth = 1 + SameHost + Cookie redaction + CSS bg.png discovery + cycle termination.
    let save_d1 = send_req(
        &mut ws,
        4,
        MessageBody::SaveGrabberProject {
            config: make_cfg("proj_d1", &start_url, &mirror_dir, &grab_q),
        },
    )
    .await;
    let MessageBody::GrabberProjectUpdate { project } = save_d1.body else {
        panic!("expected GrabberProjectUpdate");
    };
    assert_eq!(project.config.cookie_header.as_deref(), Some(REDACTED_SECRET));

    let _ = send_req(&mut ws, 5, MessageBody::StartGrabberProject { project_id: "proj_d1".into() }).await;
    let d1_done = wait_grabber_state(&mut ws, "proj_d1", "completed").await;
    let d1_paths: Vec<&str> = d1_done.resources.iter().map(|r| r.relative_path.as_str()).collect();
    assert!(d1_paths.contains(&"images/logo.png"));
    assert!(d1_paths.contains(&"images/bg.png"), "CSS bg.png missing: {d1_paths:?}");
    assert!(!d1_paths.contains(&"docs/guide.pdf"), "depth 2 leaked at max_depth=1");
    assert!(!d1_done.resources.iter().any(|r| r.url.contains("external.example")));

    // 3. Depth = 2 + extension & size filters + preserved redacted Cookie + SiteLogin auth.
    let mut cfg_d2 = make_cfg("proj_d1", &start_url, &mirror_dir, &grab_q);
    cfg_d2.max_depth = 2;
    cfg_d2.include_extensions = vec!["png".into(), "pdf".into()];
    cfg_d2.min_size_bytes = Some(50);
    cfg_d2.max_size_bytes = Some(5000);
    cfg_d2.cookie_header = Some(REDACTED_SECRET.into());
    let _ = send_req(&mut ws, 6, MessageBody::SaveGrabberProject { config: cfg_d2 }).await;
    let _ = send_req(&mut ws, 7, MessageBody::StartGrabberProject { project_id: "proj_d1".into() }).await;
    let d2_done = wait_grabber_state(&mut ws, "proj_d1", "completed").await;
    let d2_paths: Vec<&str> = d2_done.resources.iter().map(|r| r.relative_path.as_str()).collect();
    assert!(d2_paths.contains(&"images/logo.png"));
    assert!(d2_paths.contains(&"images/bg.png"));
    assert!(d2_paths.contains(&"docs/guide.pdf"));
    assert!(d2_paths.contains(&"private/secret.pdf"), "auth failed: {d2_paths:?}");
    assert!(!d2_paths.contains(&"images/tiny.png"), "min_size_bytes failed");
    assert!(!d2_paths.contains(&"docs/nested/deep.png"), "depth 3 leaked at max_depth=2");

    // 4. Mirror directory enqueue + exact bytes verification.
    let mirror_urls: Vec<String> = d2_done
        .resources
        .iter()
        .filter(|r| matches!(r.relative_path.as_str(), "images/logo.png" | "docs/guide.pdf" | "private/secret.pdf"))
        .map(|r| r.url.clone())
        .collect();
    let MessageBody::BatchDownloadResult { accepted_count, task_ids } = send_req(
        &mut ws,
        8,
        MessageBody::EnqueueGrabberResources {
            project_id: "proj_d1".into(),
            resource_urls: mirror_urls,
            target_dir: Some(mirror_dir.to_string_lossy().into_owned()),
            layout_mode: Some(GrabberLayoutMode::MirrorDirectory),
            queue_id: Some(grab_q.clone()),
        },
    )
    .await
    .body
    else {
        panic!("expected BatchDownloadResult");
    };
    assert_eq!(accepted_count, 3);
    wait_for_tasks_completed(&mut ws, &task_ids, Duration::from_secs(12)).await;
    assert_eq!(std::fs::read(mirror_dir.join("images/logo.png")).unwrap(), expected_files["logo.png"]);
    assert_eq!(std::fs::read(mirror_dir.join("docs/guide.pdf")).unwrap(), expected_files["guide.pdf"]);
    assert_eq!(std::fs::read(mirror_dir.join("private/secret.pdf")).unwrap(), expected_files["secret.pdf"]);

    // 5. Flat directory enqueue.
    let flat_urls: Vec<String> = d2_done
        .resources
        .iter()
        .filter(|r| matches!(r.relative_path.as_str(), "images/logo.png" | "docs/guide.pdf"))
        .map(|r| r.url.clone())
        .collect();
    let MessageBody::BatchDownloadResult { task_ids: flat_ids, .. } = send_req(
        &mut ws,
        9,
        MessageBody::EnqueueGrabberResources {
            project_id: "proj_d1".into(),
            resource_urls: flat_urls,
            target_dir: Some(flat_dir.to_string_lossy().into_owned()),
            layout_mode: Some(GrabberLayoutMode::FlatDirectory),
            queue_id: Some(grab_q.clone()),
        },
    )
    .await
    .body
    else {
        panic!("expected BatchDownloadResult");
    };
    wait_for_tasks_completed(&mut ws, &flat_ids, Duration::from_secs(12)).await;
    assert_eq!(std::fs::read(flat_dir.join("logo.png")).unwrap(), expected_files["logo.png"]);
    assert_eq!(std::fs::read(flat_dir.join("guide.pdf")).unwrap(), expected_files["guide.pdf"]);

    // 6. MIME prefix filter (`application/pdf`) + AllowExternalResources + StopGrabberProject.
    let mut cfg_mime = make_cfg("proj_mime", &start_url, &flat_dir, &grab_q);
    cfg_mime.max_depth = 2;
    cfg_mime.include_mime_prefixes = vec!["application/pdf".into()];
    let _ = send_req(&mut ws, 10, MessageBody::SaveGrabberProject { config: cfg_mime }).await;
    let _ = send_req(&mut ws, 11, MessageBody::StartGrabberProject { project_id: "proj_mime".into() }).await;
    let mime_done = wait_grabber_state(&mut ws, "proj_mime", "completed").await;
    assert!(
        !mime_done.resources.is_empty()
            && mime_done.resources.iter().all(|r| r.mime.as_deref() == Some("application/pdf")),
        "MIME filter mismatch: {:?}",
        mime_done.resources
    );

    let mut cfg_ext = make_cfg("proj_ext", &start_url, &flat_dir, &grab_q);
    cfg_ext.domain_scope = GrabberDomainScope::AllowExternalResources;
    cfg_ext.include_extensions = vec!["png".into()];
    cfg_ext.cookie_header = None;
    let _ = send_req(&mut ws, 12, MessageBody::SaveGrabberProject { config: cfg_ext }).await;
    let _ = send_req(&mut ws, 13, MessageBody::StartGrabberProject { project_id: "proj_ext".into() }).await;
    let ext_done = wait_grabber_state(&mut ws, "proj_ext", "completed").await;
    assert!(ext_done.resources.iter().any(|r| r.url == "http://external.example/cdn/ad.png"
        && r.relative_path == "external.example/cdn/ad.png"));

    let mut cfg_stop = make_cfg("proj_stop", &start_url, &flat_dir, &grab_q);
    cfg_stop.max_depth = 3;
    cfg_stop.max_concurrency = 1;
    cfg_stop.polite_delay_ms = 250;
    let _ = send_req(&mut ws, 14, MessageBody::SaveGrabberProject { config: cfg_stop }).await;
    let _ = send_req(&mut ws, 15, MessageBody::StartGrabberProject { project_id: "proj_stop".into() }).await;
    let stop_ack = send_req(&mut ws, 16, MessageBody::StopGrabberProject { project_id: "proj_stop".into() }).await;
    assert!(matches!(stop_ack.body, MessageBody::Ack { ok: true, .. }));
    let _ = wait_grabber_state(&mut ws, "proj_stop", "stopped").await;

    // 7. Persistence & DeleteGrabberProject.
    assert_eq!(store.list_grabber_projects().unwrap().len(), 4);
    let MessageBody::GrabberProjectsList { projects } = send_req(
        &mut ws,
        17,
        MessageBody::DeleteGrabberProject { project_id: "proj_ext".into() },
    )
    .await
    .body
    else {
        panic!("expected GrabberProjectsList");
    };
    assert_eq!(projects.len(), 3);
    assert!(!projects.iter().any(|p| p.config.project_id == "proj_ext"));
}
