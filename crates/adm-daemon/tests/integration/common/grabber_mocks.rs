use adm_ipc::{Envelope, GrabberProjectStatusDto, MessageBody, REDACTED_SECRET};
use futures_util::StreamExt;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::{timeout, Duration};
use tokio_tungstenite::tungstenite::Message;

use super::WsClient;

pub struct GrabberMockRoute {
    pub content_type: &'static str,
    pub body: Vec<u8>,
    pub required_cookie: Option<&'static str>,
}

pub async fn spawn_grabber_mock_server(
    bind_addr: &str,
    routes: HashMap<String, GrabberMockRoute>,
) -> SocketAddr {
    let listener = TcpListener::bind(bind_addr).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let routes = Arc::new(routes);

    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let routes = routes.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 8192];
                let Ok(n) = sock.read(&mut buf).await else {
                    return;
                };
                if n == 0 {
                    return;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                let mut lines = req.lines();
                let mut first = lines.next().unwrap_or("").split_whitespace();
                let method = first.next().unwrap_or("GET");
                let path = first.next().unwrap_or("/");
                let mut cookie = String::new();
                for line in lines {
                    if let Some((k, v)) = line.split_once(':') {
                        if k.eq_ignore_ascii_case("cookie") {
                            cookie = v.trim().to_string();
                        }
                    }
                }
                let Some(route) = routes.get(path) else {
                    let _ = sock
                        .write_all(
                            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        )
                        .await;
                    return;
                };
                if let Some(req_cookie) = route.required_cookie {
                    if !cookie.contains(req_cookie) {
                        let _ = sock
                            .write_all(
                                b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                            )
                            .await;
                        return;
                    }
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
    addr
}

pub fn route(content_type: &'static str, body: impl Into<Vec<u8>>) -> GrabberMockRoute {
    GrabberMockRoute {
        content_type,
        body: body.into(),
        required_cookie: None,
    }
}

pub fn cookie_route(
    content_type: &'static str,
    body: impl Into<Vec<u8>>,
    required_cookie: &'static str,
) -> GrabberMockRoute {
    GrabberMockRoute {
        content_type,
        body: body.into(),
        required_cookie: Some(required_cookie),
    }
}

/// Spawn primary (`127.0.0.1`) + external (`[::1]`) multi-page sites for depth/filter/dedup tests.
pub async fn spawn_filter_and_external_sites() -> (SocketAddr, SocketAddr) {
    let ext_addr = spawn_grabber_mock_server(
        "[::1]:0",
        HashMap::from([
            (
                "/ext1.html".into(),
                route(
                    "text/html",
                    "<html><body><img src=\"/ext1.png\"><a href=\"/ext2.html\">E2</a></body></html>",
                ),
            ),
            ("/ext1.png".into(), route("image/png", vec![1u8; 180])),
            (
                "/ext2.html".into(),
                route(
                    "text/html",
                    "<html><body><img src=\"/ext2.png\"><a href=\"/ext3.html\">E3</a></body></html>",
                ),
            ),
            ("/ext2.png".into(), route("image/png", vec![2u8; 190])),
            (
                "/ext3.html".into(),
                route("text/html", "<html><body><img src=\"/ext3.png\"></body></html>"),
            ),
            ("/ext3.png".into(), route("image/png", vec![3u8; 200])),
        ]),
    )
    .await;

    let start_html = format!(
        concat!(
            "<html><body>",
            "<a href=\"/parent.html\">Parent</a>",
            "<img src=\"/parent_img.png\">",
            "<a href=\"/docs/v2/sub/page1.html\">Sub</a>",
            "<a href=\"http://{ext_addr}/ext1.html\">Ext1</a>",
            "<img src=\"/docs/v2/gallery/photo_01.png\">",
            "<img src=\"/docs/v2/gallery/photo_02.gif\">",
            "<img src=\"/docs/v2/gallery/banner.png\">",
            "<img src=\"/docs/v2/gallery/thumb/photo_03.png\">",
            "<img src=\"/docs/v2/dup1/photo_dup.png\">",
            "<img src=\"/docs/v2/dup2/photo_dup.png\">",
            "<img src=\"/docs/v2/dup3/photo_dup.png\">",
            "</body></html>"
        ),
        ext_addr = ext_addr
    );
    let site_addr = spawn_grabber_mock_server(
        "127.0.0.1:0",
        HashMap::from([
            ("/docs/v2/index.html".into(), route("text/html", start_html)),
            ("/parent.html".into(), route("text/html", "<html><body>parent</body></html>")),
            ("/parent_img.png".into(), route("image/png", vec![4u8; 120])),
            (
                "/docs/v2/sub/page1.html".into(),
                route("text/html", "<html><body><img src=\"/docs/v2/sub/deep.png\"></body></html>"),
            ),
            ("/docs/v2/sub/deep.png".into(), route("image/png", vec![5u8; 140])),
            ("/docs/v2/gallery/photo_01.png".into(), route("image/png", vec![6u8; 220])),
            ("/docs/v2/gallery/photo_02.gif".into(), route("image/gif", vec![7u8; 220])),
            ("/docs/v2/gallery/banner.png".into(), route("image/png", vec![8u8; 220])),
            ("/docs/v2/gallery/thumb/photo_03.png".into(), route("image/png", vec![9u8; 220])),
            ("/docs/v2/dup1/photo_dup.png".into(), route("image/png", vec![10u8; 300])),
            ("/docs/v2/dup2/photo_dup.png".into(), route("image/png", vec![10u8; 300])),
            ("/docs/v2/dup3/photo_dup.png".into(), route("image/png", vec![11u8; 500])),
        ]),
    )
    .await;
    (site_addr, ext_addr)
}

/// Spawn a multi-page site with CSS, media/doc assets, and a Cookie-protected vault for mirror/layout tests.
pub async fn spawn_mirror_and_vault_site(secret_cookie: &'static str) -> SocketAddr {
    spawn_grabber_mock_server(
        "127.0.0.1:0",
        HashMap::from([
            (
                "/index.html".into(),
                route(
                    "text/html; charset=utf-8",
                    concat!(
                        "<!doctype html><html><head><link rel=\"stylesheet\" href=\"/styles/main.css\"></head>",
                        "<body><img src=\"/images/logo.png\">",
                        "<a href=\"/docs/guide.html#sec1\">Guide</a>",
                        "<a href=\"/docs/manual.pdf\">PDF</a>",
                        "<a href=\"/audio/theme.mp3\">MP3</a>",
                        "<a href=\"/ungrabbed/live.html\">LiveOnly</a></body></html>"
                    ),
                ),
            ),
            (
                "/docs/guide.html".into(),
                route(
                    "text/html; charset=utf-8",
                    concat!(
                        "<html><head><link rel=\"stylesheet\" href=\"/styles/main.css\"></head><body>",
                        "<a href=\"/index.html#top\">Home</a>",
                        "<img src=\"/images/logo.png\" srcset=\"/images/logo.png 1x, /images/missing.png 2x\">",
                        "<a href=\"/ungrabbed/live.html\">Live</a></body></html>"
                    ),
                ),
            ),
            (
                "/styles/main.css".into(),
                route(
                    "text/css",
                    "body{background:url('/images/bg.png')} .miss{background:url('/images/missing.png')}",
                ),
            ),
            ("/images/logo.png".into(), route("image/png", b"PNG-LOGO-DATA".to_vec())),
            ("/images/bg.png".into(), route("image/png", b"PNG-BG-DATA".to_vec())),
            ("/docs/manual.pdf".into(), route("application/pdf", b"%PDF-1.4 MANUAL".to_vec())),
            ("/audio/theme.mp3".into(), route("audio/mpeg", b"ID3-MP3-DATA".to_vec())),
            (
                "/private/vault.html".into(),
                cookie_route(
                    "text/html",
                    "<html><body><a href=\"/private/secret.txt\">S</a></body></html>",
                    secret_cookie,
                ),
            ),
            (
                "/private/secret.txt".into(),
                cookie_route("text/plain", b"TOP-SECRET".to_vec(), secret_cookie),
            ),
        ]),
    )
    .await
}

/// Wait for a `GrabberProjectUpdate` matching `project_id` and `wanted_state`, while asserting
/// that no raw `forbidden_secret` ever appears in any WS broadcast (ADR-0005).
pub async fn wait_grabber_project_state(
    ws: &mut WsClient,
    project_id: &str,
    wanted_state: &str,
    forbidden_secret: Option<&str>,
) -> GrabberProjectStatusDto {
    timeout(Duration::from_secs(12), async {
        while let Some(Ok(Message::Text(txt))) = ws.next().await {
            if let Some(secret) = forbidden_secret {
                assert!(
                    !txt.contains(secret),
                    "ADR-0005 violation: raw secret leaked in WS frame: {txt}"
                );
            }
            if let Ok(env) = serde_json::from_str::<Envelope>(&txt) {
                if let MessageBody::GrabberProjectUpdate { project } = env.body {
                    if let Some(secret) = forbidden_secret {
                        assert_ne!(project.config.cookie_header.as_deref(), Some(secret));
                        if project.config.cookie_header.is_some() {
                            assert_eq!(
                                project.config.cookie_header.as_deref(),
                                Some(REDACTED_SECRET)
                            );
                        }
                    }
                    if project.config.project_id == project_id && project.state == wanted_state {
                        return project;
                    }
                }
            }
        }
        panic!("WS closed before grabber '{project_id}' reached '{wanted_state}'");
    })
    .await
    .expect("timed out waiting for grabber project state")
}
