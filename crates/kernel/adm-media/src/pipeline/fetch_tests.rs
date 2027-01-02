use super::*;
use reqwest::header::{HeaderValue, REFERER, USER_AGENT};
use std::net::SocketAddr;
use std::sync::Mutex;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

#[derive(Clone, Debug)]
struct RecordedRequest {
    path: String,
    headers: HashMap<String, String>,
}

async fn spawn_server(
    handler: impl Fn(&str, &HashMap<String, String>) -> (u16, Vec<u8>) + Send + Sync + 'static,
) -> (SocketAddr, Arc<Mutex<Vec<RecordedRequest>>>, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let recorded = Arc::new(Mutex::new(Vec::new()));
    let recorded_by_server = Arc::clone(&recorded);
    let handler = Arc::new(handler);
    let task = tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let recorded = Arc::clone(&recorded_by_server);
            let handler = Arc::clone(&handler);
            tokio::spawn(async move {
                let mut raw = Vec::new();
                let mut buf = [0u8; 2048];
                while !raw.windows(4).any(|window| window == b"\r\n\r\n") {
                    let n = stream.read(&mut buf).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    raw.extend_from_slice(&buf[..n]);
                    if raw.len() > 64 * 1024 {
                        break;
                    }
                }
                let text = String::from_utf8_lossy(&raw);
                let mut lines = text.split("\r\n");
                let path = lines
                    .next()
                    .and_then(|line| line.split_whitespace().nth(1))
                    .unwrap_or("")
                    .to_string();
                let headers: HashMap<String, String> = lines
                    .filter_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        Some((name.trim().to_ascii_lowercase(), value.trim().to_string()))
                    })
                    .collect();
                recorded.lock().unwrap().push(RecordedRequest {
                    path: path.clone(),
                    headers: headers.clone(),
                });
                let (status, body) = handler(&path, &headers);
                let reason = if status == 200 { "OK" } else { "Forbidden" };
                let head = format!(
                    "HTTP/1.1 {status} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes()).await;
                let _ = stream.write_all(&body).await;
                let _ = stream.shutdown().await;
            });
        }
    });
    (addr, recorded, task)
}

fn test_headers(referer: Option<&str>) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(USER_AGENT, HeaderValue::from_static("adm-test-agent"));
    headers.insert("x-test", HeaderValue::from_static("keep-me"));
    if let Some(referer) = referer {
        headers.insert(REFERER, HeaderValue::from_str(referer).unwrap());
    }
    headers
}

fn test_client() -> Client {
    Client::builder().no_proxy().build().unwrap()
}

#[test]
fn referer_fallback_is_only_built_for_cross_origin_targets() {
    let headers = test_headers(Some("https://cableav.video/play/kanav/128601.m3u8"));
    let fallback = cross_origin_referer_fallback(
        "https://cdn16.11yun.space/GAV2/344822/344822_0000.ts",
        &headers,
    )
    .unwrap();
    assert!(!fallback.contains_key(REFERER));
    assert_eq!(
        fallback.get(USER_AGENT).unwrap().to_str().unwrap(),
        "adm-test-agent"
    );
    assert_eq!(fallback.get("x-test").unwrap().to_str().unwrap(), "keep-me");

    assert!(
        cross_origin_referer_fallback("https://cableav.video/play/kanav/next.m3u8", &headers)
            .is_none()
    );
    assert!(
        cross_origin_referer_fallback("http://cableav.video/manifest.m3u8", &headers).is_some()
    );

    let explicit_default_port = test_headers(Some("https://cableav.video:443/page"));
    assert!(
        cross_origin_referer_fallback(
            "https://cableav.video/manifest.m3u8",
            &explicit_default_port
        )
        .is_none()
    );
    assert!(
        cross_origin_referer_fallback("https://cdn16.11yun.space/segment.ts", &test_headers(None))
            .is_none()
    );
}

#[tokio::test]
async fn manifest_403_retries_once_without_cross_origin_referer() {
    let (addr, recorded, server) = spawn_server(|_, headers| {
        if headers.contains_key("referer") {
            (403, Vec::new())
        } else {
            (200, b"#EXTM3U\n".to_vec())
        }
    })
    .await;
    let url = format!("http://{addr}/master.m3u8");
    let headers = test_headers(Some("https://cableav.video/play/kanav/128601.m3u8"));

    let body = fetch_text_retry(&test_client(), &url, &headers, 0)
        .await
        .unwrap();
    assert_eq!(body, "#EXTM3U\n");

    let seen = recorded.lock().unwrap().clone();
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[1].path, "/master.m3u8");
    assert_eq!(
        seen[0].headers.get("referer").map(String::as_str),
        Some("https://cableav.video/play/kanav/128601.m3u8")
    );
    assert!(!seen[1].headers.contains_key("referer"));
    assert_eq!(
        seen[1].headers.get("user-agent").map(String::as_str),
        Some("adm-test-agent")
    );
    assert_eq!(
        seen[1].headers.get("x-test").map(String::as_str),
        Some("keep-me")
    );
    server.abort();
}

#[tokio::test]
async fn segment_403_retries_once_without_referer_and_keeps_range() {
    let (addr, recorded, server) = spawn_server(|_, headers| {
        if headers.contains_key("referer") {
            (403, Vec::new())
        } else {
            (200, b"segment".to_vec())
        }
    })
    .await;
    let url = format!("http://{addr}/344822_0000.ts");
    let headers = test_headers(Some("https://cableav.video/play/kanav/128601.m3u8"));

    let body = fetch_bytes_retry(
        &test_client(),
        &url,
        &headers,
        Some((2, 3)),
        0,
        None,
        None,
        None,
    )
    .await
    .unwrap();
    assert_eq!(body, b"segment");

    let seen = recorded.lock().unwrap().clone();
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[1].path, "/344822_0000.ts");
    assert_eq!(
        seen[0].headers.get("range").map(String::as_str),
        Some("bytes=2-4")
    );
    assert_eq!(
        seen[1].headers.get("range").map(String::as_str),
        Some("bytes=2-4")
    );
    assert!(seen[0].headers.contains_key("referer"));
    assert!(!seen[1].headers.contains_key("referer"));
    assert_eq!(
        seen[1].headers.get("user-agent").map(String::as_str),
        Some("adm-test-agent")
    );
    assert_eq!(
        seen[1].headers.get("x-test").map(String::as_str),
        Some("keep-me")
    );
    server.abort();
}

#[tokio::test]
async fn same_origin_403_is_not_retried_without_referer() {
    let (addr, recorded, server) = spawn_server(|_, _| (403, Vec::new())).await;
    let url = format!("http://{addr}/segment.ts");
    let headers = test_headers(Some(&format!("http://{addr}/watch")));

    let result = fetch_bytes_retry(&test_client(), &url, &headers, None, 3, None, None, None).await;
    assert!(result.is_err());

    let seen = recorded.lock().unwrap().clone();
    assert_eq!(seen.len(), 1);
    assert!(seen[0].headers.contains_key("referer"));
    server.abort();
}

#[tokio::test]
async fn failed_referer_fallback_is_not_retried_again_by_regular_retries() {
    let (addr, recorded, server) = spawn_server(|_, _| (403, Vec::new())).await;
    let url = format!("http://{addr}/segment.ts");
    let headers = test_headers(Some("https://cableav.video/play/kanav/128601.m3u8"));

    let result = fetch_bytes_retry(&test_client(), &url, &headers, None, 3, None, None, None).await;
    assert!(result.is_err());

    let seen = recorded.lock().unwrap().clone();
    assert_eq!(seen.len(), 2);
    assert!(seen[0].headers.contains_key("referer"));
    assert!(!seen[1].headers.contains_key("referer"));
    server.abort();
}
