use adm_core::auth::crypto::{base64_decode, base64_encode, sha256_hex};
use adm_core::{DownloadControl, DownloadEngine, DownloadRequest, HttpAuth, ProxyConfig};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::{sleep, timeout, Duration};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("adm_t04_{tag}_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Read an entire HTTP/1.1 request (headers + Content-Length body) from a TCP stream.
async fn read_http_request(
    sock: &mut tokio::net::TcpStream,
) -> Option<(String, HashMap<String, String>, Vec<u8>)> {
    let mut buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 2048];
    let header_end = loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
        let n = sock.read(&mut tmp).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
    };

    let head_str = String::from_utf8_lossy(&buf[..header_end - 4]);
    let mut lines = head_str.lines();
    let req_line = lines.next()?.to_string();
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    let content_len = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);

    let mut body = buf[header_end..].to_vec();
    while body.len() < content_len {
        let n = sock.read(&mut tmp).await.ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&tmp[..n]);
    }
    body.truncate(content_len);
    Some((req_line, headers, body))
}

fn parse_range_header(headers: &HashMap<String, String>, total: u64) -> Option<(u64, u64)> {
    let raw = headers.get("range")?.strip_prefix("bytes=")?;
    let (s, e) = raw.split_once('-')?;
    let start = s.parse::<u64>().ok()?;
    let end = if e.is_empty() {
        total - 1
    } else {
        e.parse::<u64>().ok()?.min(total - 1)
    };
    Some((start, end))
}

#[tokio::test]
async fn post_form_download_single_stream_does_not_repost_and_verifies_body() {
    let expected_form = b"token=one-time-xyz&file_id=42".to_vec();
    let payload: Vec<u8> = (0..64 * 1024).map(|i| ((i * 13 + 5) & 0xFF) as u8).collect();
    let hits = Arc::new(AtomicUsize::new(0));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let exp_form_srv = expected_form.clone();
    let payload_srv = payload.clone();
    let hits_srv = hits.clone();

    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let exp_form = exp_form_srv.clone();
            let data = payload_srv.clone();
            let hits = hits_srv.clone();
            tokio::spawn(async move {
                let Some((req_line, headers, body)) = read_http_request(&mut sock).await else {
                    return;
                };
                let count = hits.fetch_add(1, Ordering::SeqCst) + 1;
                if !req_line.starts_with("POST /export ")
                    || body != exp_form
                    || headers.get("content-type").map(String::as_str)
                        != Some("application/x-www-form-urlencoded")
                    || count > 1
                {
                    let _ = sock
                        .write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .await;
                    return;
                }
                // Non-Range 200 OK response (single-use POST download)
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Disposition: attachment; filename=\"export.bin\"\r\nConnection: close\r\n\r\n",
                    data.len()
                );
                let _ = sock.write_all(hdr.as_bytes()).await;
                let _ = sock.write_all(&data).await;
                let _ = sock.shutdown().await;
            });
        }
    });

    let dir = temp_dir("post_single");
    let out_path = dir.join("export.bin");
    let mut req = DownloadRequest::new(format!("http://{addr}/export"), &out_path);
    req.method = "POST".into();
    req.body = Some(expected_form);
    req.headers.insert(
        "Content-Type".into(),
        "application/x-www-form-urlencoded".into(),
    );

    let engine = DownloadEngine::with_proxy(&ProxyConfig::Direct).unwrap();
    let summary = engine
        .download(req, DownloadControl::new(None), None)
        .await
        .expect("single-stream POST download must succeed");

    assert!(!summary.used_dynamic_segmentation);
    assert_eq!(summary.total_bytes, payload.len() as u64);
    assert_eq!(
        hits.load(Ordering::SeqCst),
        1,
        "200 OK POST probe response must be consumed directly without re-POSTing"
    );
    assert_eq!(std::fs::read(&out_path).unwrap(), payload);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn http_401_basic_and_digest_sha256_and_ntlm_auth_download() {
    let payload: Vec<u8> = (0..48 * 1024).map(|i| ((i * 29 + 3) & 0xFF) as u8).collect();
    let engine = DownloadEngine::with_proxy(&ProxyConfig::Direct).unwrap();

    // ---- 1. HTTP Basic Auth ----
    {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let data = payload.clone();
        let expected_hdr = format!("Basic {}", base64_encode(b"alice:wonderland"));

        tokio::spawn(async move {
            while let Ok((mut sock, _)) = listener.accept().await {
                let data = data.clone();
                let exp = expected_hdr.clone();
                tokio::spawn(async move {
                    let Some((_, headers, _)) = read_http_request(&mut sock).await else {
                        return;
                    };
                    if headers.get("authorization").map(String::as_str) != Some(exp.as_str()) {
                        let _ = sock
                            .write_all(b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"ADM\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                            .await;
                        return;
                    }
                    let total = data.len() as u64;
                    let (start, end, status) = match parse_range_header(&headers, total) {
                        Some((s, e)) => (s, e, "HTTP/1.1 206 Partial Content"),
                        None => (0, total - 1, "HTTP/1.1 200 OK"),
                    };
                    let slice = &data[start as usize..=end as usize];
                    let hdr = format!(
                        "{status}\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        slice.len()
                    );
                    let _ = sock.write_all(hdr.as_bytes()).await;
                    let _ = sock.write_all(slice).await;
                });
            }
        });

        let dir = temp_dir("auth_basic");
        let out_path = dir.join("basic.bin");
        let mut req = DownloadRequest::new(format!("http://{addr}/basic.bin"), &out_path);
        req.auth = Some(HttpAuth::new("alice", "wonderland"));
        req.max_connections = 2;
        let summary = engine
            .download(req, DownloadControl::new(None), None)
            .await
            .expect("HTTP Basic 401 retry must succeed");
        assert_eq!(summary.total_bytes, payload.len() as u64);
        assert_eq!(std::fs::read(&out_path).unwrap(), payload);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- 2. HTTP Digest (RFC 7616 SHA-256 + qop=auth) ----
    {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let data = payload.clone();
        let realm = "adm-digest";
        let nonce = "dcd98b7102dd2f0e8b11d0f600bfb0c093";

        tokio::spawn(async move {
            while let Ok((mut sock, _)) = listener.accept().await {
                let data = data.clone();
                tokio::spawn(async move {
                    let Some((req_line, headers, _)) = read_http_request(&mut sock).await else {
                        return;
                    };
                    let method = req_line.split_whitespace().next().unwrap_or("GET");
                    let uri = req_line.split_whitespace().nth(1).unwrap_or("/");
                    let valid = headers
                        .get("authorization")
                        .and_then(|a| a.strip_prefix("Digest "))
                        .map(|params| {
                            let kv = parse_digest_params(params);
                            let ha1 = sha256_hex(format!("bob:{realm}:s3cr3t").as_bytes());
                            let ha2 = sha256_hex(format!("{method}:{uri}").as_bytes());
                            let nc = kv.get("nc").map(String::as_str).unwrap_or("");
                            let cnonce = kv.get("cnonce").map(String::as_str).unwrap_or("");
                            let expected = sha256_hex(
                                format!("{ha1}:{nonce}:{nc}:{cnonce}:auth:{ha2}").as_bytes(),
                            );
                            kv.get("username").map(String::as_str) == Some("bob")
                                && kv.get("response").map(String::as_str) == Some(expected.as_str())
                        })
                        .unwrap_or(false);

                    if !valid {
                        let resp = format!(
                            "HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Digest realm=\"{realm}\", qop=\"auth\", algorithm=SHA-256, nonce=\"{nonce}\", opaque=\"op123\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        );
                        let _ = sock.write_all(resp.as_bytes()).await;
                        return;
                    }
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        data.len()
                    );
                    let _ = sock.write_all(hdr.as_bytes()).await;
                    let _ = sock.write_all(&data).await;
                });
            }
        });

        let dir = temp_dir("auth_digest");
        let out_path = dir.join("digest.bin");
        let mut req = DownloadRequest::new(format!("http://{addr}/secret/digest.bin"), &out_path);
        req.auth = Some(HttpAuth::new("bob", "s3cr3t"));
        let summary = engine
            .download(req, DownloadControl::new(None), None)
            .await
            .expect("HTTP Digest SHA-256 401 retry must succeed");
        assert_eq!(summary.total_bytes, payload.len() as u64);
        assert_eq!(std::fs::read(&out_path).unwrap(), payload);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- 3. HTTP NTLM 3-step handshake (Type-1 -> Type-2 -> Type-3) ----
    {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let data = payload.clone();

        tokio::spawn(async move {
            while let Ok((mut sock, _)) = listener.accept().await {
                let data = data.clone();
                tokio::spawn(async move {
                    // Keep-alive loop to carry Type-1 -> Type-2 -> Type-3 handshake
                    loop {
                        let Some((_, headers, _)) = read_http_request(&mut sock).await else {
                            return;
                        };
                        let auth = headers.get("authorization").map(String::as_str);
                        match auth {
                            None => {
                                let _ = sock
                                    .write_all(b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: NTLM\r\nContent-Length: 0\r\nConnection: keep-alive\r\n\r\n")
                                    .await;
                            }
                            Some(a) if a.starts_with("NTLM ") => {
                                let raw = base64_decode(a.strip_prefix("NTLM ").unwrap()).unwrap();
                                let msg_type = u32::from_le_bytes(raw[8..12].try_into().unwrap());
                                if msg_type == 1 {
                                    let t2 = build_mock_ntlm_type2();
                                    let resp = format!(
                                        "HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: NTLM {t2}\r\nContent-Length: 0\r\nConnection: keep-alive\r\n\r\n"
                                    );
                                    let _ = sock.write_all(resp.as_bytes()).await;
                                } else if msg_type == 3 {
                                    let hdr = format!(
                                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                        data.len()
                                    );
                                    let _ = sock.write_all(hdr.as_bytes()).await;
                                    let _ = sock.write_all(&data).await;
                                    return;
                                } else {
                                    return;
                                }
                            }
                            _ => return,
                        }
                    }
                });
            }
        });

        let dir = temp_dir("auth_ntlm");
        let out_path = dir.join("ntlm.bin");
        let mut req = DownloadRequest::new(format!("http://{addr}/ntlm.bin"), &out_path);
        req.auth = Some(HttpAuth::new("carol", "ntlm-pass").with_domain("CORP"));
        let summary = engine
            .download(req, DownloadControl::new(None), None)
            .await
            .expect("HTTP NTLM 3-step handshake must succeed");
        assert_eq!(summary.total_bytes, payload.len() as u64);
        assert_eq!(std::fs::read(&out_path).unwrap(), payload);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[tokio::test]
async fn stalled_worker_releases_segment_for_healthy_worker_steal_and_completion() {
    let payload: Vec<u8> = (0..(384 * 1024))
        .map(|i| ((i * 37 + 11) & 0xFF) as u8)
        .collect();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let data_srv = Arc::new(payload.clone());
    let range_reqs = Arc::new(AtomicUsize::new(0));
    let stalled_hits = Arc::new(AtomicUsize::new(0));
    let stalled_hits_srv = stalled_hits.clone();

    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let data = data_srv.clone();
            let counter = range_reqs.clone();
            let stalled = stalled_hits_srv.clone();
            tokio::spawn(async move {
                let Some((_, headers, _)) = read_http_request(&mut sock).await else {
                    return;
                };
                let total = data.len() as u64;
                let (start, end, status) = match parse_range_header(&headers, total) {
                    Some((s, e)) => (s, e, "HTTP/1.1 206 Partial Content"),
                    None => (0, total - 1, "HTTP/1.1 200 OK"),
                };
                let slice = &data[start as usize..=end as usize];
                let is_probe = slice.len() == 1;
                let idx = if is_probe {
                    0
                } else {
                    counter.fetch_add(1, Ordering::SeqCst) + 1
                };

                let hdr = format!(
                    "{status}\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\nETag: \"stall-v1\"\r\nConnection: close\r\n\r\n",
                    slice.len()
                );
                if sock.write_all(hdr.as_bytes()).await.is_err() {
                    return;
                }

                if idx == 1 {
                    // Simulate a connection that sends 16 KiB then hangs indefinitely (zero bytes).
                    stalled.fetch_add(1, Ordering::SeqCst);
                    let first_part = slice.len().min(16 * 1024);
                    let _ = sock.write_all(&slice[..first_part]).await;
                    let _ = sock.flush().await;
                    sleep(Duration::from_secs(30)).await;
                    return;
                }

                for chunk in slice.chunks(16 * 1024) {
                    if sock.write_all(chunk).await.is_err() {
                        return;
                    }
                }
                let _ = sock.shutdown().await;
            });
        }
    });

    let dir = temp_dir("stall_recovery");
    let out_path = dir.join("recovered.bin");
    let mut req = DownloadRequest::new(format!("http://{addr}/recovered.bin"), &out_path);
    req.max_connections = 3;
    req.min_split_size = 32 * 1024;
    req.stall_timeout_ms = Some(250);

    let engine = DownloadEngine::with_proxy(&ProxyConfig::Direct).unwrap();
    let summary = timeout(
        Duration::from_secs(6),
        engine.download(req, DownloadControl::new(None), None),
    )
    .await
    .expect("download must recover from stalled worker well before the 30s hang")
    .expect("download should complete cleanly via healthy worker takeover");

    assert!(summary.used_dynamic_segmentation);
    assert_eq!(summary.total_bytes, payload.len() as u64);
    assert_eq!(stalled_hits.load(Ordering::SeqCst), 1);
    assert_eq!(std::fs::read(&out_path).unwrap(), payload);
    let _ = std::fs::remove_dir_all(&dir);
}

fn parse_digest_params(raw: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for part in raw.split(',') {
        if let Some((k, v)) = part.trim().split_once('=') {
            out.insert(
                k.trim().to_ascii_lowercase(),
                v.trim().trim_matches('"').to_string(),
            );
        }
    }
    out
}

fn build_mock_ntlm_type2() -> String {
    let target: Vec<u8> = "CORP".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut t2 = Vec::new();
    t2.extend_from_slice(b"NTLMSSP\0");
    t2.extend_from_slice(&2u32.to_le_bytes());
    let len = target.len() as u16;
    t2.extend_from_slice(&len.to_le_bytes());
    t2.extend_from_slice(&len.to_le_bytes());
    t2.extend_from_slice(&48u32.to_le_bytes());
    t2.extend_from_slice(&(0x0000_0201u32).to_le_bytes());
    t2.extend_from_slice(&[0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88]);
    t2.extend_from_slice(&[0u8; 8]);
    t2.extend_from_slice(&[0u8; 8]);
    t2.extend_from_slice(&target);
    base64_encode(&t2)
}
