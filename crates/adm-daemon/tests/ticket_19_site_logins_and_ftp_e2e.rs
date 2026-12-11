mod common;

use adm_ipc::{MessageBody, SiteLogin, REDACTED_SECRET};
use common::{connect_ws, make_payload, send_req, spawn_test_daemon, temp_test_dir, wait_for_tasks_completed};
use std::collections::HashMap;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::time::Duration;

async fn spawn_simple_auth_ftp(file_bytes: Vec<u8>, user: &str, pass: &str) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let expected_user = user.to_string();
    let expected_pass = pass.to_string();

    tokio::spawn(async move {
        loop {
            let Ok((sock, _)) = listener.accept().await else {
                break;
            };
            let data = file_bytes.clone();
            let eu = expected_user.clone();
            let ep = expected_pass.clone();
            tokio::spawn(async move {
                let (r, mut w) = sock.into_split();
                let mut reader = BufReader::new(r);
                let _ = w.write_all(b"220 Ready\r\n").await;
                let mut cur_u = String::new();
                let mut ok_auth = false;
                let mut rest_off = 0u64;
                let mut data_l: Option<TcpListener> = None;
                let mut line = String::new();
                while reader.read_line(&mut line).await.unwrap_or(0) > 0 {
                    let cmd = line.trim();
                    let (v, a) = cmd
                        .split_once(' ')
                        .map(|(x, y)| (x.to_ascii_uppercase(), y.trim()))
                        .unwrap_or_else(|| (cmd.to_ascii_uppercase(), ""));
                    match v.as_str() {
                        "USER" => {
                            cur_u = a.to_string();
                            let _ = w.write_all(b"331 Pass\r\n").await;
                        }
                        "PASS" => {
                            if cur_u == eu && a == ep {
                                ok_auth = true;
                                let _ = w.write_all(b"230 OK\r\n").await;
                            } else {
                                let _ = w.write_all(b"530 Denied\r\n").await;
                            }
                        }
                        "TYPE" => { let _ = w.write_all(b"200 Binary\r\n").await; }
                        "SIZE" if ok_auth => {
                            let _ = w.write_all(format!("213 {}\r\n", data.len()).as_bytes()).await;
                        }
                        "EPSV" => {
                            let dl = TcpListener::bind("127.0.0.1:0").await.unwrap();
                            let dp = dl.local_addr().unwrap().port();
                            data_l = Some(dl);
                            let _ = w.write_all(format!("229 (|||{dp}|)\r\n").as_bytes()).await;
                        }
                        "REST" => {
                            rest_off = a.parse().unwrap_or(0);
                            let _ = w.write_all(b"350 OK\r\n").await;
                        }
                        "RETR" if ok_auth => {
                            if let Some(dl) = data_l.take() {
                                let _ = w.write_all(b"150 Go\r\n").await;
                                let st = (rest_off as usize).min(data.len());
                                rest_off = 0;
                                if let Ok((mut ds, _)) = dl.accept().await {
                                    let _ = ds.write_all(&data[st..]).await;
                                    let _ = ds.shutdown().await;
                                }
                                let _ = w.write_all(b"226 Done\r\n").await;
                            }
                        }
                        "QUIT" => {
                            let _ = w.write_all(b"221 Bye\r\n").await;
                            break;
                        }
                        _ => { let _ = w.write_all(b"500 Err\r\n").await; }
                    }
                    line.clear();
                }
            });
        }
    });
    port
}

#[tokio::test]
async fn site_login_redacts_in_ipc_and_auto_authenticates_ftp_and_loads_pac() {
    let dir = temp_test_dir("t19_e2e");
    let token = "tok_t19_e2e";
    let (addr, _mgr, _store) = spawn_test_daemon(dir.clone(), token).await;
    let payload = make_payload(191, 40 * 1024);
    let ftp_port = spawn_simple_auth_ftp(payload.clone(), "ftpuser", "super_secret_ftp_pw").await;

    // Write a local PAC file and configure PAC mode + SiteLogin over WebSocket.
    let pac_file = dir.join("corp.pac");
    std::fs::write(
        &pac_file,
        "function FindProxyForURL(url, host) { return \"DIRECT\"; }\n",
    )
    .unwrap();

    let mut ws = connect_ws(addr, token).await;
    let snap = send_req(&mut ws, 1, MessageBody::GetSettings).await;
    let MessageBody::SettingsSnapshot { mut settings, .. } = snap.body else {
        panic!("expected SettingsSnapshot");
    };
    settings.proxy_mode = "pac".into();
    settings.proxy_pac_url = pac_file.display().to_string();
    settings.proxy_bypass_list = vec!["*.internal.local".into()];
    settings.site_logins.push(SiteLogin {
        pattern: "127.0.0.1".into(),
        path_prefix: String::new(),
        protocol: "http".into(),
        username: "ftpuser".into(),
        password: "different_http_pw".into(),
        domain: None,
    });
    settings.site_logins.push(SiteLogin {
        pattern: "127.0.0.1".into(),
        path_prefix: String::new(),
        protocol: "ftp".into(),
        username: "ftpuser".into(),
        password: "super_secret_ftp_pw".into(),
        domain: None,
    });

    // Also verify manual proxy password is redacted in SettingsUpdated.resolved_proxy (ADR-0005).
    let mut manual_check = settings.clone();
    manual_check.proxy_mode = "manual".into();
    manual_check.proxy_host = "127.0.0.1".into();
    manual_check.proxy_port = "7890".into();
    manual_check.proxy_username = "puser".into();
    manual_check.proxy_password = "proxy_plain_secret".into();
    let m_upd = send_req(&mut ws, 20, MessageBody::UpdateSettings { settings: manual_check }).await;
    let MessageBody::SettingsUpdated {
        resolved_proxy: m_label,
        ..
    } = m_upd.body
    else {
        panic!("expected SettingsUpdated for manual proxy check");
    };
    assert!(
        !m_label.contains("proxy_plain_secret"),
        "proxy password must be redacted in resolved_proxy label (ADR-0005): {m_label}"
    );

    // Send back redacted SiteLogin placeholders in PAC mode to verify protocol-aware secret preservation.
    settings.site_logins[0].password = REDACTED_SECRET.into();
    settings.site_logins[1].password = REDACTED_SECRET.into();

    let upd = send_req(&mut ws, 2, MessageBody::UpdateSettings { settings }).await;
    let MessageBody::SettingsUpdated {
        settings: safe_settings,
        resolved_proxy,
    } = upd.body
    else {
        panic!("expected SettingsUpdated");
    };
    assert!(resolved_proxy.contains("pac"), "expected pac proxy label, got {resolved_proxy}");
    assert_eq!(
        safe_settings.site_logins[0].password, REDACTED_SECRET,
        "SiteLogin password must be redacted in SettingsUpdated (ADR-0005)"
    );

    // Download via ftp:// WITHOUT credentials in URL -> daemon auto-injects stored SiteLogin!
    let dec = send_req(
        &mut ws,
        3,
        MessageBody::DownloadFile {
            url: format!("ftp://127.0.0.1:{ftp_port}/pub/archive.zip"),
            filename: Some("ftp_archive.zip".into()),
            headers: HashMap::new(),
            max_connections: Some(2),
            speed_limit_bps: None,
            conflict_policy: None,
            method: None,
            post_body_b64: None,
            expected_checksum: None,
            proxy_override: None,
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
        panic!("expected accepted FTP task");
    };

    wait_for_tasks_completed(&mut ws, &[tid], Duration::from_secs(10)).await;
    assert_eq!(
        std::fs::read(dir.join("Compressed").join("ftp_archive.zip")).unwrap(),
        payload
    );

    let _ = std::fs::remove_dir_all(&dir);
}
