#![allow(dead_code)]

use adm_ipc::{
    AppSettings, DownloadOfferDto, MessageBody, OfferAction, TaskStatusDto,
};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::{sleep, timeout, Duration};

use super::{list_tasks, send_req, WsClient};

#[derive(Debug, Clone)]
pub struct RecordedRequest {
    pub method: String,
    pub path: String,
    pub range: Option<(u64, u64)>,
    pub headers: HashMap<String, String>,
}

#[derive(Clone, Default)]
pub struct InspectableServerState {
    pub requests: Arc<Mutex<Vec<RecordedRequest>>>,
}

impl InspectableServerState {
    pub fn count(&self) -> usize {
        self.requests.lock().unwrap().len()
    }

    pub fn snapshot(&self) -> Vec<RecordedRequest> {
        self.requests.lock().unwrap().clone()
    }
}

pub async fn get_settings_ws(ws: &mut WsClient, seq: &mut u64) -> AppSettings {
    *seq += 1;
    match send_req(ws, *seq, MessageBody::GetSettings).await.body {
        MessageBody::SettingsSnapshot { settings, .. } => settings,
        other => panic!("expected SettingsSnapshot, got {other:?}"),
    }
}

pub async fn update_settings_ws(ws: &mut WsClient, seq: &mut u64, settings: AppSettings) {
    *seq += 1;
    let rep = send_req(ws, *seq, MessageBody::UpdateSettings { settings }).await;
    assert!(matches!(rep.body, MessageBody::SettingsUpdated { .. }));
}

pub async fn submit_file_ws(
    ws: &mut WsClient,
    seq: &mut u64,
    url: String,
    filename: &str,
    start_now: Option<bool>,
) -> String {
    *seq += 1;
    let rep = send_req(
        ws,
        *seq,
        MessageBody::DownloadFile {
            url,
            filename: Some(filename.into()),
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
            start_now,
            completion_action: None,
        },
    )
    .await;
    match rep.body {
        MessageBody::DownloadDecision {
            accepted: true,
            task_id: Some(id),
            ..
        } => id,
        other => panic!("expected DownloadDecision accepted, got {other:?}"),
    }
}

pub async fn offer_get_ws(
    ws: &mut WsClient,
    seq: &mut u64,
    browser_download_id: i64,
    url: String,
    filename: &str,
) -> String {
    *seq += 1;
    let dec = send_req(
        ws,
        *seq,
        MessageBody::OfferDownload(adm_ipc::OfferDownloadRequest {
            browser_download_id: Some(browser_download_id),
            url,
            final_url: None,
            filename: Some(filename.into()),
            mime: None,
            file_size: None,
            referer: None,
            cookies: None,
            user_agent: None,
            headers: HashMap::new(),
            method: Some("GET".into()),
            post_body_b64: None,
            proxy_override: None,
            media_selection: None,
            remux_backend: None,
            ..Default::default()
        }),
    )
    .await;
    match dec.body {
        MessageBody::DownloadDecision {
            offer_id: Some(oid),
            pending_confirmation: true,
            ..
        } => oid,
        other => panic!("expected pending offer, got {other:?}"),
    }
}

pub async fn respond_offer_ws(
    ws: &mut WsClient,
    seq: &mut u64,
    offer_id: String,
    action: OfferAction,
) {
    *seq += 1;
    let _ = send_req(
        ws,
        *seq,
        MessageBody::RespondDownloadOffer {
            offer_id,
            action,
            filename: None,
            category: None,
            save_dir: None,
            queue_id: None,
            conflict_policy: None,
            description: None,
            expected_checksum: None,
            open_publish_draft_on_complete: false,
        },
    )
    .await;
}

pub async fn wait_for_status(
    ws: &mut WsClient,
    seq: &mut u64,
    task_id: &str,
    expected: &str,
    max_wait: Duration,
) -> TaskStatusDto {
    timeout(max_wait, async {
        loop {
            let tasks = list_tasks(ws, seq).await;
            if let Some(t) = tasks.into_iter().find(|t| t.task_id == task_id) {
                if t.status == expected
                    || (expected == "completed" && t.status.starts_with("completed"))
                {
                    return t;
                }
            }
            sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out waiting for task {task_id} status '{expected}'"))
}

pub async fn wait_for_offer_prefetch(
    ws: &mut WsClient,
    seq: &mut u64,
    offer_id: &str,
    expected_status: &str,
    max_wait: Duration,
) -> DownloadOfferDto {
    timeout(max_wait, async {
        loop {
            *seq += 1;
            let rep = send_req(ws, *seq, MessageBody::ListPendingOffers).await;
            if let MessageBody::PendingOffersList { offers } = rep.body {
                if let Some(o) = offers.into_iter().find(|o| o.offer_id == offer_id) {
                    if o.prefetch_status.as_deref() == Some(expected_status) {
                        return o;
                    }
                }
            }
            sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .unwrap_or_else(|_| {
        panic!("timed out waiting for offer {offer_id} prefetch '{expected_status}'")
    })
}

pub fn count_prefetch_tmp_files(dir: &Path) -> usize {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| {
                    e.file_name()
                        .to_string_lossy()
                        .starts_with("adm-offer-prefetch-")
                })
                .count()
        })
        .unwrap_or(0)
}

/// Range-capable HTTP/1.1 mock server that records every request's method, path, Range, and headers.
pub async fn spawn_inspectable_range_server(
    routes: HashMap<String, Vec<u8>>,
    chunk_delay_ms: u64,
) -> (String, InspectableServerState) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let routes = Arc::new(routes);
    let state = InspectableServerState::default();
    let st_loop = state.clone();

    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let routes = routes.clone();
            let st = st_loop.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 8192];
                let Ok(n) = sock.read(&mut buf).await else {
                    return;
                };
                if n == 0 {
                    return;
                }
                let raw = String::from_utf8_lossy(&buf[..n]);
                let mut lines = raw.lines();
                let first = lines.next().unwrap_or("");
                let mut parts = first.split_whitespace();
                let method = parts.next().unwrap_or("GET").to_string();
                let path = parts.next().unwrap_or("/").to_string();
                let clean_path = path.split('?').next().unwrap_or(&path).to_string();

                let mut headers = HashMap::new();
                let mut parsed_range: Option<(u64, Option<u64>)> = None;
                for line in lines {
                    if line.trim().is_empty() {
                        break;
                    }
                    if let Some((k, v)) = line.split_once(':') {
                        let key = k.trim().to_ascii_lowercase();
                        let val = v.trim().to_string();
                        if key == "range" {
                            if let Some(rest) = val.strip_prefix("bytes=") {
                                if let Some((s, e)) = rest.split_once('-') {
                                    let start = s.parse::<u64>().unwrap_or(0);
                                    let end = (!e.is_empty()).then(|| e.parse::<u64>().unwrap_or(0));
                                    parsed_range = Some((start, end));
                                }
                            }
                        }
                        headers.insert(key, val);
                    }
                }

                let Some(body) = routes.get(&clean_path) else {
                    st.requests.lock().unwrap().push(RecordedRequest {
                        method,
                        path: clean_path,
                        range: None,
                        headers,
                    });
                    let _ = sock
                        .write_all(
                            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        )
                        .await;
                    return;
                };

                let total = body.len() as u64;
                let resolved_range = parsed_range.map(|(s, e)| {
                    let end = e.unwrap_or(total.saturating_sub(1)).min(total.saturating_sub(1));
                    (s.min(end), end)
                });
                st.requests.lock().unwrap().push(RecordedRequest {
                    method: method.clone(),
                    path: clean_path,
                    range: resolved_range,
                    headers,
                });

                let (start, end, status) = match resolved_range {
                    Some((s, e)) => (s, e, "HTTP/1.1 206 Partial Content"),
                    None => (0, total.saturating_sub(1), "HTTP/1.1 200 OK"),
                };
                let slice = if total == 0 {
                    &body[0..0]
                } else {
                    &body[start as usize..=end as usize]
                };
                let is_probe = slice.len() == 1;
                let hdr = format!(
                    "{status}\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\nETag: \"t08-v1\"\r\nConnection: close\r\n\r\n",
                    slice.len()
                );
                if sock.write_all(hdr.as_bytes()).await.is_err() {
                    return;
                }
                if method != "HEAD" {
                    for chunk in slice.chunks(16 * 1024) {
                        if !is_probe && chunk_delay_ms > 0 {
                            sleep(Duration::from_millis(chunk_delay_ms)).await;
                        }
                        if sock.write_all(chunk).await.is_err() {
                            return;
                        }
                    }
                }
                let _ = sock.shutdown().await;
            });
        }
    });

    (format!("http://{addr}"), state)
}
