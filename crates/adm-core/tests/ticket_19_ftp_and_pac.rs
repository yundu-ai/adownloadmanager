use adm_core::{
    evaluate_pac_script, resolve_proxy, select_proxy_for_url, DownloadControl, DownloadEngine,
    DownloadRequest, HttpAuth, ProxyConfig, TokenBucketLimiter,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::time::{sleep, Duration, Instant};
use url::Url;

struct MockFtpStats {
    rest_offsets: Mutex<Vec<u64>>,
    retr_count: AtomicUsize,
}

async fn spawn_mock_ftp_server(
    files: HashMap<String, Vec<u8>>,
    required_auth: Option<(String, String)>,
    chunk_delay_ms: u64,
) -> (u16, Arc<MockFtpStats>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let files = Arc::new(files);
    let required_auth = Arc::new(required_auth);
    let stats = Arc::new(MockFtpStats {
        rest_offsets: Mutex::new(Vec::new()),
        retr_count: AtomicUsize::new(0),
    });

    let srv_stats = stats.clone();
    tokio::spawn(async move {
        loop {
            let Ok((sock, _)) = listener.accept().await else {
                break;
            };
            let files = files.clone();
            let req_auth = required_auth.clone();
            let stats = srv_stats.clone();
            tokio::spawn(async move {
                let (r, mut w) = sock.into_split();
                let mut reader = BufReader::new(r);
                let _ = w.write_all(b"220 ADM Mock FTP Ready\r\n").await;
                let mut current_user = String::new();
                let mut authed = false;
                let mut rest_offset = 0u64;
                let mut pasv_listener: Option<TcpListener> = None;

                let mut line = String::new();
                while reader.read_line(&mut line).await.unwrap_or(0) > 0 {
                    let cmd = line.trim();
                    let (verb, arg) = cmd
                        .split_once(' ')
                        .map(|(v, a)| (v.to_ascii_uppercase(), a.trim()))
                        .unwrap_or_else(|| (cmd.to_ascii_uppercase(), ""));

                    match verb.as_str() {
                        "USER" => {
                            current_user = arg.to_string();
                            let _ = w.write_all(b"331 Password required\r\n").await;
                        }
                        "PASS" => {
                            let ok = match req_auth.as_ref() {
                                Some((u, p)) => current_user == *u && arg == *p,
                                None => true,
                            };
                            if ok {
                                authed = true;
                                let _ = w.write_all(b"230 Login successful\r\n").await;
                            } else {
                                let _ = w.write_all(b"530 Login incorrect\r\n").await;
                            }
                        }
                        "TYPE" => {
                            let _ = w.write_all(b"200 Switching to Binary mode\r\n").await;
                        }
                        "SIZE" => {
                            if !authed {
                                let _ = w.write_all(b"530 Please login first\r\n").await;
                            } else if let Some(data) = files.get(arg) {
                                let _ = w
                                    .write_all(format!("213 {}\r\n", data.len()).as_bytes())
                                    .await;
                            } else {
                                let _ = w.write_all(b"550 File not found\r\n").await;
                            }
                        }
                        "EPSV" => {
                            let dl = TcpListener::bind("127.0.0.1:0").await.unwrap();
                            let dport = dl.local_addr().unwrap().port();
                            pasv_listener = Some(dl);
                            let _ = w
                                .write_all(
                                    format!("229 Entering Extended Passive Mode (|||{dport}|)\r\n")
                                        .as_bytes(),
                                )
                                .await;
                        }
                        "REST" => {
                            rest_offset = arg.parse::<u64>().unwrap_or(0);
                            let _ = w
                                .write_all(
                                    format!("350 Restart position accepted ({rest_offset})\r\n")
                                        .as_bytes(),
                                )
                                .await;
                        }
                        "RETR" => {
                            if !authed {
                                let _ = w.write_all(b"530 Please login first\r\n").await;
                            } else if let (Some(data), Some(dl)) =
                                (files.get(arg).cloned(), pasv_listener.take())
                            {
                                stats.retr_count.fetch_add(1, Ordering::SeqCst);
                                stats.rest_offsets.lock().unwrap().push(rest_offset);
                                let _ = w.write_all(b"150 Opening BINARY data connection\r\n").await;
                                let start = (rest_offset as usize).min(data.len());
                                rest_offset = 0;
                                if let Ok((mut ds, _)) = dl.accept().await {
                                    for chunk in data[start..].chunks(16 * 1024) {
                                        if chunk_delay_ms > 0 {
                                            sleep(Duration::from_millis(chunk_delay_ms)).await;
                                        }
                                        if ds.write_all(chunk).await.is_err() {
                                            break;
                                        }
                                    }
                                    let _ = ds.shutdown().await;
                                }
                                let _ = w.write_all(b"226 Transfer complete\r\n").await;
                            } else {
                                let _ = w.write_all(b"550 File not found\r\n").await;
                            }
                        }
                        "QUIT" => {
                            let _ = w.write_all(b"221 Goodbye\r\n").await;
                            break;
                        }
                        _ => {
                            let _ = w.write_all(b"502 Command not implemented\r\n").await;
                        }
                    }
                    line.clear();
                }
            });
        }
    });

    (port, stats)
}

#[tokio::test]
async fn ftp_multi_connection_segmented_download_with_auth_resume_and_speed_limiter() {
    let payload: Vec<u8> = (0..(256 * 1024))
        .map(|i| ((i * 31 + 7) % 251) as u8)
        .collect();
    let mut files = HashMap::new();
    files.insert("/pub/release.bin".into(), payload.clone());

    let (port, stats) = spawn_mock_ftp_server(
        files,
        Some(("bob".into(), "secret_ftp_pw".into())),
        10,
    )
    .await;

    let tmp_dir = std::env::temp_dir().join(format!("adm_t19_ftp_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let out_path = tmp_dir.join("release.bin");

    let engine = DownloadEngine::new().unwrap();
    let mut req = DownloadRequest::new(
        format!("ftp://127.0.0.1:{port}/pub/release.bin"),
        out_path.clone(),
    );
    req.auth = Some(HttpAuth::new("bob", "secret_ftp_pw"));
    req.max_connections = 4;
    req.min_split_size = 32 * 1024;

    // Enforce global Speed Limiter cap (384 KiB/s) on FTP workers.
    let global_limiter = TokenBucketLimiter::with_enabled(Some(384 * 1024), true);
    let ctrl = DownloadControl::with_global_limiter(Some(global_limiter), None);

    let t0 = Instant::now();
    let summary = engine.download(req, ctrl, None).await.unwrap();
    let elapsed = t0.elapsed();

    assert_eq!(summary.total_bytes, payload.len() as u64);
    assert!(summary.used_dynamic_segmentation);
    assert_eq!(std::fs::read(&out_path).unwrap(), payload);
    assert!(
        stats.retr_count.load(Ordering::SeqCst) >= 2,
        "multi-connection FTP should issue multiple segmented RETR streams"
    );
    assert!(
        stats.rest_offsets.lock().unwrap().iter().any(|&o| o > 0),
        "segmented FTP must issue REST > 0 offsets"
    );
    assert!(
        elapsed >= Duration::from_millis(350),
        "global Speed Limiter must pace FTP download (elapsed={elapsed:?})"
    );

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn pac_evaluator_and_bypass_list_route_urls_correctly() {
    let pac_script = r#"
    function FindProxyForURL(url, host) {
        if (isPlainHostName(host) || dnsDomainIs(host, ".local")) {
            return "DIRECT";
        }
        if (isInNet(host, "10.0.0.0", "255.0.0.0")) {
            return "DIRECT";
        }
        if (shExpMatch(host, "*.cdn.example.org")) {
            return "SOCKS5 127.0.0.1:1080; DIRECT";
        }
        return "PROXY 192.168.1.5:8080; DIRECT";
    }
    "#;

    assert_eq!(
        evaluate_pac_script(pac_script, "http://intranet/file.zip", "intranet"),
        None
    );
    assert_eq!(
        evaluate_pac_script(pac_script, "http://nas.local/a.iso", "nas.local"),
        None
    );
    assert_eq!(
        evaluate_pac_script(pac_script, "http://10.2.3.4/pkg.tar", "10.2.3.4"),
        None
    );
    assert_eq!(
        evaluate_pac_script(pac_script, "https://dl.cdn.example.org/app.zip", "dl.cdn.example.org"),
        Some("socks5h://127.0.0.1:1080".into())
    );
    assert_eq!(
        evaluate_pac_script(pac_script, "https://public.example.com/a.bin", "public.example.com"),
        Some("http://192.168.1.5:8080".into())
    );

    // Bypass list overrides PAC and manual proxy cleanly.
    let resolved = resolve_proxy(&ProxyConfig::Pac {
        source: "inline.pac".into(),
        script: Some(pac_script.into()),
    });
    let bypass = vec!["*.bypassed.example.com".into()];
    assert_eq!(
        select_proxy_for_url(
            &resolved,
            &bypass,
            &Url::parse("https://files.bypassed.example.com/x.bin").unwrap()
        ),
        None
    );
    assert_eq!(
        select_proxy_for_url(
            &resolved,
            &bypass,
            &Url::parse("https://other.example.com/x.bin").unwrap()
        ),
        Some("http://192.168.1.5:8080".into())
    );
}
