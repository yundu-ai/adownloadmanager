use adm_core::{
    evaluate_pac_script, ftp::download_ftp_with_tls, redact_proxy_url, resolve_proxy,
    select_proxy_for_url, DownloadControl, DownloadEngine, DownloadRequest, HttpAuth, ProxyConfig,
    TokenBucketLimiter,
};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::{ClientConfig, RootCertStore, ServerConfig};
use tokio_rustls::TlsAcceptor;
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

    // UTF-8 comments + string concatenation (`"PROXY " + "10.0.0.2" + ":3128"`) regression check.
    let utf8_pac = r#"
    // 中文注释验证 UTF-8 不被破坏
    function FindProxyForURL(url, host) {
        return "PROXY " + "10.0.0.2" + ":3128";
    }
    "#;
    assert_eq!(
        evaluate_pac_script(utf8_pac, "https://example.com/中文.zip", "example.com"),
        Some("http://10.0.0.2:3128".into())
    );

    // ADR-0005: proxy URL redaction masks embedded password.
    let redacted = redact_proxy_url("http://alice:SuperSecret@127.0.0.1:8080");
    assert!(!redacted.contains("SuperSecret"));
    assert!(redacted.contains("127.0.0.1:8080"));
}

const TEST_CERT_DER: &[u8] = &[48, 130, 1, 49, 48, 129, 216, 160, 3, 2, 1, 2, 2, 9, 0, 154, 129, 222, 149, 88, 160, 10, 52, 48, 10, 6, 8, 42, 134, 72, 206, 61, 4, 3, 2, 48, 20, 49, 18, 48, 16, 6, 3, 85, 4, 3, 12, 9, 49, 50, 55, 46, 48, 46, 48, 46, 49, 48, 30, 23, 13, 50, 54, 49, 50, 49, 48, 48, 52, 51, 53, 50, 50, 90, 23, 13, 51, 54, 49, 50, 48, 55, 48, 52, 51, 53, 50, 50, 90, 48, 20, 49, 18, 48, 16, 6, 3, 85, 4, 3, 12, 9, 49, 50, 55, 46, 48, 46, 48, 46, 49, 48, 89, 48, 19, 6, 7, 42, 134, 72, 206, 61, 2, 1, 6, 8, 42, 134, 72, 206, 61, 3, 1, 7, 3, 66, 0, 4, 162, 85, 1, 7, 52, 92, 184, 46, 108, 27, 168, 209, 139, 176, 217, 115, 16, 33, 207, 171, 30, 12, 204, 147, 85, 20, 41, 138, 152, 103, 244, 190, 220, 41, 189, 193, 120, 28, 223, 131, 120, 111, 25, 59, 235, 98, 167, 11, 90, 240, 88, 87, 9, 38, 169, 155, 27, 87, 169, 217, 84, 138, 54, 34, 163, 19, 48, 17, 48, 15, 6, 3, 85, 29, 17, 4, 8, 48, 6, 135, 4, 127, 0, 0, 1, 48, 10, 6, 8, 42, 134, 72, 206, 61, 4, 3, 2, 3, 72, 0, 48, 69, 2, 32, 2, 146, 52, 157, 116, 108, 24, 62, 87, 132, 131, 49, 168, 104, 190, 56, 114, 53, 14, 181, 224, 84, 32, 157, 244, 14, 156, 84, 238, 227, 156, 164, 2, 33, 0, 152, 89, 179, 74, 248, 2, 51, 6, 88, 250, 49, 150, 131, 225, 68, 13, 9, 176, 17, 216, 182, 233, 17, 4, 119, 227, 39, 124, 76, 78, 224, 131];
const TEST_KEY_DER: &[u8] = &[48, 129, 135, 2, 1, 0, 48, 19, 6, 7, 42, 134, 72, 206, 61, 2, 1, 6, 8, 42, 134, 72, 206, 61, 3, 1, 7, 4, 109, 48, 107, 2, 1, 1, 4, 32, 101, 70, 110, 169, 81, 194, 249, 220, 119, 57, 180, 136, 229, 217, 182, 47, 186, 95, 205, 101, 5, 107, 209, 198, 247, 35, 219, 90, 252, 101, 97, 51, 161, 68, 3, 66, 0, 4, 162, 85, 1, 7, 52, 92, 184, 46, 108, 27, 168, 209, 139, 176, 217, 115, 16, 33, 207, 171, 30, 12, 204, 147, 85, 20, 41, 138, 152, 103, 244, 190, 220, 41, 189, 193, 120, 28, 223, 131, 120, 111, 25, 59, 235, 98, 167, 11, 90, 240, 88, 87, 9, 38, 169, 155, 27, 87, 169, 217, 84, 138, 54, 34];

#[tokio::test]
async fn ftps_explicit_auth_tls_and_rfc4217_post_retr_data_tls_download() {
    let cert = CertificateDer::from(TEST_CERT_DER.to_vec());
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(TEST_KEY_DER.to_vec()));
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let srv_cfg = Arc::new(
        ServerConfig::builder_with_provider(provider.clone())
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![cert.clone()], key)
            .unwrap(),
    );
    let mut roots = RootCertStore::empty();
    roots.add(cert).unwrap();
    let cli_cfg = Arc::new(
        ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth(),
    );

    let payload: Vec<u8> = (0..(128 * 1024)).map(|i| ((i * 19 + 3) % 241) as u8).collect();
    let payload_srv = Arc::new(payload.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let acceptor = TlsAcceptor::from(srv_cfg);

    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let acceptor = acceptor.clone();
            let data = payload_srv.clone();
            tokio::spawn(async move {
                let _ = sock.write_all(b"220 FTPS Ready\r\n").await;
                let mut r = BufReader::new(sock);
                let mut line = String::new();
                if r.read_line(&mut line).await.unwrap_or(0) == 0 || !line.trim().eq_ignore_ascii_case("AUTH TLS") {
                    return;
                }
                let _ = r.get_mut().write_all(b"234 Proceed with TLS\r\n").await;
                let Ok(tls) = acceptor.accept(r.into_inner()).await else { return };
                let (tr, mut tw) = tokio::io::split(tls);
                let mut tr = BufReader::new(tr);
                let mut rest_offset = 0u64;
                let mut pasv_dl: Option<TcpListener> = None;
                let mut cmd_line = String::new();
                while tr.read_line(&mut cmd_line).await.unwrap_or(0) > 0 {
                    let c = cmd_line.trim();
                    let (verb, arg) = c.split_once(' ').map(|(v, a)| (v.to_ascii_uppercase(), a.trim())).unwrap_or((c.to_ascii_uppercase(), ""));
                    match verb.as_str() {
                        "PBSZ" | "PROT" | "TYPE" => { let _ = tw.write_all(b"200 OK\r\n").await; }
                        "USER" => { let _ = tw.write_all(b"331 Pass\r\n").await; }
                        "PASS" => { let _ = tw.write_all(b"230 Logged in\r\n").await; }
                        "SIZE" => { let _ = tw.write_all(format!("213 {}\r\n", data.len()).as_bytes()).await; }
                        "EPSV" => {
                            let dl = TcpListener::bind("127.0.0.1:0").await.unwrap();
                            let dp = dl.local_addr().unwrap().port();
                            pasv_dl = Some(dl);
                            let _ = tw.write_all(format!("229 Extended Passive (|||{dp}|)\r\n").as_bytes()).await;
                        }
                        "REST" => {
                            rest_offset = arg.parse::<u64>().unwrap_or(0);
                            let _ = tw.write_all(b"350 Restart OK\r\n").await;
                        }
                        "RETR" => {
                            // RFC 4217: send 150 first, then accept & TLS-upgrade the data socket!
                            let _ = tw.write_all(b"150 Opening TLS data connection\r\n").await;
                            let start = (rest_offset as usize).min(data.len());
                            rest_offset = 0;
                            if let Some(dl) = pasv_dl.take() {
                                if let Ok((ds_tcp, _)) = dl.accept().await {
                                    if let Ok(mut ds_tls) = acceptor.accept(ds_tcp).await {
                                        let _ = ds_tls.write_all(&data[start..]).await;
                                        let _ = ds_tls.shutdown().await;
                                    }
                                }
                            }
                            let _ = tw.write_all(b"226 Transfer complete\r\n").await;
                        }
                        "QUIT" => { let _ = tw.write_all(b"221 Bye\r\n").await; break; }
                        _ => { let _ = tw.write_all(b"502 Unsupported\r\n").await; }
                    }
                    cmd_line.clear();
                }
            });
        }
    });

    let tmp_dir = std::env::temp_dir().join(format!("adm_t19_ftps_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let out_path = tmp_dir.join("secure.bin");
    let mut req = DownloadRequest::new(format!("ftps://127.0.0.1:{port}/secure.bin"), out_path.clone());
    req.auth = Some(HttpAuth::new("tlsuser", "tlspass"));
    req.max_connections = 3;
    req.min_split_size = 32 * 1024;
    let summary = download_ftp_with_tls(req, DownloadControl::new(None), None, Some(cli_cfg))
        .await
        .unwrap();
    assert_eq!(summary.total_bytes, payload.len() as u64);
    assert_eq!(std::fs::read(&out_path).unwrap(), payload);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}
