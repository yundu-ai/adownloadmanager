use adm_core::build_basic_header;
use adm_ipc::{ManualProxySpec, MessageBody, PerProtocolProxies, SiteLogin, TaskStatusDto, REDACTED_SECRET};
use crate::common::{connect_ws, list_tasks, make_payload, send_req, spawn_test_daemon, temp_test_dir, WsClient};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{sleep, Duration, Instant};

async fn wait_all_completed(ws: &mut WsClient, seq: &mut u64, task_ids: &[String]) -> Vec<TaskStatusDto> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let tasks = list_tasks(ws, seq).await;
        let mut done = 0usize;
        for tid in task_ids {
            if let Some(t) = tasks.iter().find(|x| &x.task_id == tid) {
                if t.status.starts_with("failed") {
                    panic!("task {tid} ({}) failed unexpectedly: {}", t.filename, t.status);
                }
                if t.status.starts_with("completed") {
                    done += 1;
                }
            }
        }
        if done == task_ids.len() {
            return tasks;
        }
        assert!(Instant::now() < deadline, "timed out waiting for tasks: {tasks:?}");
        sleep(Duration::from_millis(25)).await;
    }
}

async fn submit_file_req(
    ws: &mut WsClient,
    seq: u64,
    url: String,
    filename: &str,
    proxy_override: Option<String>,
) -> String {
    let dec = send_req(
        ws,
        seq,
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
            proxy_override,
            save_dir: None, queue_id: None, start_now: None, completion_action: None,
        },
    )
    .await;
    let MessageBody::DownloadDecision {
        accepted: true,
        task_id: Some(tid),
        ..
    } = dec.body
    else {
        panic!("expected accepted DownloadFile task for {filename}");
    };
    tid
}

async fn read_head(sock: &mut TcpStream) -> Option<(String, HashMap<String, String>)> {
    let mut raw = Vec::with_capacity(1024);
    let mut b = [0u8; 1];
    while raw.len() < 16 * 1024 {
        let n = sock.read(&mut b).await.ok()?;
        if n == 0 {
            return None;
        }
        raw.push(b[0]);
        if raw.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    let text = String::from_utf8_lossy(&raw[..raw.len().saturating_sub(4)]);
    let mut lines = text.split("\r\n");
    let req_line = lines.next()?.to_string();
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    Some((req_line, headers))
}

async fn spawn_path_auth_http_server(
    routes: HashMap<String, (String, Vec<u8>)>,
) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let routes = Arc::new(routes);

    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let routes = routes.clone();
            tokio::spawn(async move {
                let Some((req_line, headers)) = read_head(&mut sock).await else {
                    return;
                };
                let path = req_line.split_whitespace().nth(1).unwrap_or("/");
                let Some((expected_auth, body)) = routes.get(path) else {
                    let _ = sock
                        .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .await;
                    return;
                };
                if headers.get("authorization").map(String::as_str) != Some(expected_auth.as_str()) {
                    let _ = sock
                        .write_all(b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"DirRealm\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .await;
                    return;
                }
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = sock.write_all(hdr.as_bytes()).await;
                let _ = sock.write_all(body).await;
            });
        }
    });
    addr
}

async fn spawn_counting_http_proxy(payload: Vec<u8>) -> (SocketAddr, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let hits = Arc::new(AtomicUsize::new(0));
    let payload = Arc::new(payload);
    let srv_hits = hits.clone();

    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let data = payload.clone();
            let hits = srv_hits.clone();
            tokio::spawn(async move {
                if read_head(&mut sock).await.is_some() {
                    hits.fetch_add(1, Ordering::SeqCst);
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        data.len()
                    );
                    let _ = sock.write_all(hdr.as_bytes()).await;
                    let _ = sock.write_all(&data).await;
                }
            });
        }
    });
    (addr, hits)
}

async fn spawn_active_only_ftp_server(payload: Vec<u8>) -> (u16, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let payload = Arc::new(payload);
    let port_hits = Arc::new(AtomicUsize::new(0));
    let srv_hits = port_hits.clone();

    tokio::spawn(async move {
        while let Ok((sock, _)) = listener.accept().await {
            let data = payload.clone();
            let hits = srv_hits.clone();
            tokio::spawn(async move {
                let (r, mut w) = sock.into_split();
                let mut reader = BufReader::new(r);
                let _ = w.write_all(b"220 Active-Only FTP\r\n").await;
                let mut rest_off = 0u64;
                let mut active_target: Option<SocketAddr> = None;
                let mut line = String::new();
                while reader.read_line(&mut line).await.unwrap_or(0) > 0 {
                    let cmd = line.trim();
                    let (v, a) = cmd
                        .split_once(' ')
                        .map(|(x, y)| (x.to_ascii_uppercase(), y.trim()))
                        .unwrap_or_else(|| (cmd.to_ascii_uppercase(), ""));
                    match v.as_str() {
                        "USER" => { let _ = w.write_all(b"331 Pass\r\n").await; }
                        "PASS" => { let _ = w.write_all(b"230 OK\r\n").await; }
                        "TYPE" => { let _ = w.write_all(b"200 Binary\r\n").await; }
                        "SIZE" => {
                            let _ = w.write_all(format!("213 {}\r\n", data.len()).as_bytes()).await;
                        }
                        "EPSV" | "PASV" => {
                            let _ = w.write_all(b"502 Passive forbidden\r\n").await;
                        }
                        "PORT" => {
                            let nums: Vec<u16> = a
                                .split(',')
                                .filter_map(|s| s.parse::<u16>().ok())
                                .collect();
                            if nums.len() == 6 {
                                let ip = std::net::Ipv4Addr::new(
                                    nums[0] as u8,
                                    nums[1] as u8,
                                    nums[2] as u8,
                                    nums[3] as u8,
                                );
                                active_target = Some(SocketAddr::from((ip, (nums[4] << 8) | nums[5])));
                                hits.fetch_add(1, Ordering::SeqCst);
                                let _ = w.write_all(b"200 PORT OK\r\n").await;
                            } else {
                                let _ = w.write_all(b"501 Bad PORT\r\n").await;
                            }
                        }
                        "REST" => {
                            rest_off = a.parse().unwrap_or(0);
                            let _ = w.write_all(b"350 OK\r\n").await;
                        }
                        "RETR" => {
                            if let Some(target) = active_target.take() {
                                let _ = w.write_all(b"150 Active data\r\n").await;
                                let st = (rest_off as usize).min(data.len());
                                rest_off = 0;
                                if let Ok(mut ds) = TcpStream::connect(target).await {
                                    let _ = ds.write_all(&data[st..]).await;
                                    let _ = ds.shutdown().await;
                                }
                                let _ = w.write_all(b"226 Done\r\n").await;
                            } else {
                                let _ = w.write_all(b"425 No PORT\r\n").await;
                            }
                        }
                        "QUIT" => { let _ = w.write_all(b"221 Bye\r\n").await; break; }
                        _ => { let _ = w.write_all(b"502 Unimplemented\r\n").await; }
                    }
                    line.clear();
                }
            });
        }
    });
    (port, port_hits)
}

#[tokio::test]
async fn directory_prefix_site_login_specificity_and_redacted_secret_preservation_e2e() {
    let dir = temp_test_dir("v2_05_sitelogin");
    let token = "tok_v2_05_sitelogin";
    let (daemon_addr, _mgr, _store) = spawn_test_daemon(dir.clone(), token).await;

    let pay_team = make_payload(11, 16 * 1024);
    let pay_priv = make_payload(22, 16 * 1024);
    let pay_root = make_payload(33, 16 * 1024);

    let mut routes = HashMap::new();
    routes.insert(
        "/private/team/deep/a.bin".into(),
        (build_basic_header("team_u", "team_pw"), pay_team.clone()),
    );
    routes.insert(
        "/private/b.bin".into(),
        (build_basic_header("priv_u", "priv_pw"), pay_priv.clone()),
    );
    routes.insert(
        "/private2/c.bin".into(),
        (build_basic_header("root_u", "root_pw"), pay_root.clone()),
    );
    let http_addr = spawn_path_auth_http_server(routes).await;

    let mut ws = connect_ws(daemon_addr, token).await;
    let MessageBody::SettingsSnapshot { mut settings, .. } =
        send_req(&mut ws, 1, MessageBody::GetSettings).await.body
    else {
        panic!("expected SettingsSnapshot");
    };

    settings.proxy_mode = "direct".into();
    settings.site_logins = vec![
        // Global wildcard with longer path MUST lose to exact host `127.0.0.1`
        SiteLogin {
            pattern: "*".into(),
            path_prefix: "/private/team/deep".into(),
            protocol: "http".into(),
            username: "wild_u".into(),
            password: "wild_pw".into(),
            domain: None,
        },
        SiteLogin {
            pattern: "127.0.0.1".into(),
            path_prefix: String::new(),
            protocol: "http".into(),
            username: "root_u".into(),
            password: "root_pw".into(),
            domain: None,
        },
        SiteLogin {
            pattern: "127.0.0.1".into(),
            path_prefix: "/private".into(),
            protocol: "http".into(),
            username: "priv_u".into(),
            password: "priv_pw".into(),
            domain: None,
        },
        SiteLogin {
            pattern: "127.0.0.1".into(),
            path_prefix: "private/team/".into(),
            protocol: "http".into(),
            username: "team_u".into(),
            password: "team_pw".into(),
            domain: None,
        },
    ];
    let MessageBody::SettingsUpdated { settings: redacted_back, .. } =
        send_req(&mut ws, 2, MessageBody::UpdateSettings { settings }).await.body
    else {
        panic!("expected SettingsUpdated");
    };
    assert!(redacted_back
        .site_logins
        .iter()
        .all(|l| l.password == REDACTED_SECRET));

    // Re-send redacted settings back to verify path_prefix-aware secret preservation.
    let _ = send_req(
        &mut ws,
        3,
        MessageBody::UpdateSettings {
            settings: redacted_back,
        },
    )
    .await;

    let mut tids = Vec::new();
    for (seq, (path, fname)) in [
        ("/private/team/deep/a.bin", "team_a.bin"),
        ("/private/b.bin", "priv_b.bin"),
        ("/private2/c.bin", "root_c.bin"),
    ]
    .into_iter()
    .enumerate()
    {
        tids.push(
            submit_file_req(&mut ws, 10 + seq as u64, format!("http://{http_addr}{path}"), fname, None)
                .await,
        );
    }

    let mut seq = 20u64;
    let tasks = wait_all_completed(&mut ws, &mut seq, &tids).await;
    let path_of = |tid: &str| {
        tasks
            .iter()
            .find(|t| t.task_id == tid)
            .map(|t| t.output_path.clone())
            .unwrap()
    };
    assert_eq!(std::fs::read(path_of(&tids[0])).unwrap(), pay_team);
    assert_eq!(std::fs::read(path_of(&tids[1])).unwrap(), pay_priv);
    assert_eq!(std::fs::read(path_of(&tids[2])).unwrap(), pay_root);

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn per_protocol_proxies_task_proxy_override_and_active_ftp_mode_e2e() {
    let dir = temp_test_dir("v2_05_routing");
    let token = "tok_v2_05_routing";
    let (daemon_addr, _mgr, _store) = spawn_test_daemon(dir.clone(), token).await;

    let pay_default_proxy = make_payload(51, 20 * 1024);
    let pay_override_proxy = make_payload(52, 20 * 1024);
    let pay_active_ftp = make_payload(53, 32 * 1024);

    let (http_proxy_addr, http_proxy_hits) =
        spawn_counting_http_proxy(pay_default_proxy.clone()).await;
    let (override_proxy_addr, override_proxy_hits) =
        spawn_counting_http_proxy(pay_override_proxy.clone()).await;
    let (ftp_port, ftp_port_hits) = spawn_active_only_ftp_server(pay_active_ftp.clone()).await;

    let mut ws = connect_ws(daemon_addr, token).await;
    let MessageBody::SettingsSnapshot { mut settings, .. } =
        send_req(&mut ws, 1, MessageBody::GetSettings).await.body
    else {
        panic!("expected SettingsSnapshot");
    };
    settings.proxy_mode = "manual".into();
    settings.ftp_data_mode = "active".into();
    settings.silent_download_mode = true;
    settings.per_protocol_proxies = PerProtocolProxies {
        http: Some(ManualProxySpec {
            scheme: "http".into(),
            host: "127.0.0.1".into(),
            port: http_proxy_addr.port().to_string(),
            username: "puser".into(),
            password: "secret_http_proxy_pw".into(),
        }),
        https: None,
        ftp: None,
        socks5: None,
    };

    let MessageBody::SettingsUpdated {
        settings: safe_settings,
        resolved_proxy,
    } = send_req(&mut ws, 2, MessageBody::UpdateSettings { settings }).await.body
    else {
        panic!("expected SettingsUpdated");
    };
    assert!(!resolved_proxy.contains("secret_http_proxy_pw"));
    assert_eq!(
        safe_settings.per_protocol_proxies.http.as_ref().unwrap().password,
        REDACTED_SECRET
    );

    // 1. DownloadFile without override -> uses per-protocol HTTP proxy
    let t1 = submit_file_req(&mut ws, 3, "http://per-proto.test/a.bin".into(), "via_per_proto.bin", None).await;

    // 2. DownloadFile with per-task proxy_override -> routes to override proxy
    let t2 = submit_file_req(
        &mut ws,
        4,
        "http://per-proto.test/b.bin".into(),
        "via_override.bin",
        Some(format!("http://{override_proxy_addr}")),
    )
    .await;

    // 3. OfferDownload (browser extension passthrough) with proxy_override
    let dec3 = send_req(
        &mut ws,
        5,
        MessageBody::OfferDownload(adm_ipc::OfferDownloadRequest {
            browser_download_id: Some(99),
            url: "http://per-proto.test/c.bin".into(),
            final_url: None,
            filename: Some("via_offer_override.bin".into()),
            mime: None,
            file_size: None,
            referer: None,
            cookies: None,
            user_agent: None,
            headers: HashMap::new(),
            method: None,
            post_body_b64: None,
            proxy_override: Some(format!("http://{override_proxy_addr}")),
            media_selection: None,
            remux_backend: None,
            ..Default::default()
        }),
    )
    .await;
    let MessageBody::DownloadDecision { task_id: Some(t3), .. } = dec3.body else {
        panic!("expected t3");
    };

    // 4. FTP download using daemon `ftp_data_mode = "active"` against Active-only FTP server
    let t4 = submit_file_req(
        &mut ws,
        6,
        format!("ftp://127.0.0.1:{ftp_port}/active.bin"),
        "via_active_ftp.bin",
        None,
    )
    .await;

    let mut seq = 10u64;
    let tasks = wait_all_completed(&mut ws, &mut seq, &[t1.clone(), t2.clone(), t3.clone(), t4.clone()]).await;
    let path_of = |tid: &str| {
        tasks
            .iter()
            .find(|t| t.task_id == tid)
            .map(|t| t.output_path.clone())
            .unwrap()
    };
    assert_eq!(std::fs::read(path_of(&t1)).unwrap(), pay_default_proxy);
    assert_eq!(std::fs::read(path_of(&t2)).unwrap(), pay_override_proxy);
    assert_eq!(std::fs::read(path_of(&t3)).unwrap(), pay_override_proxy);
    assert_eq!(std::fs::read(path_of(&t4)).unwrap(), pay_active_ftp);
    assert!(http_proxy_hits.load(Ordering::SeqCst) >= 1);
    assert!(override_proxy_hits.load(Ordering::SeqCst) >= 2);
    assert!(ftp_port_hits.load(Ordering::SeqCst) >= 1);

    let _ = std::fs::remove_dir_all(&dir);
}
