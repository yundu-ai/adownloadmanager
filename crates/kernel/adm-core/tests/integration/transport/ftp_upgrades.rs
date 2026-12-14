
use adm_core::{
    save_checkpoint_atomic, DownloadCheckpoint, DownloadControl, DownloadEngine, DownloadRequest,
    FtpDataMode, ProtocolProxies, ProxyConfig, Segment, SegmentState,
};
use crate::mock_net::ftp::{spawn_mock_ftp, spawn_mock_ftp_gateway, FtpServerMode};
use crate::mock_net::proxy::{spawn_mock_http_proxy, spawn_mock_socks5_proxy, MockProxyAuth};
use crate::mock_net::{make_payload, temp_dir};
use std::collections::HashMap;
use std::sync::atomic::Ordering;

#[tokio::test]
async fn ftp_percent_decoded_credentials_active_port_eprt_proxies_and_control_reuse() {
    let payload = make_payload(88, 128 * 1024);
    let dir = temp_dir("ftp_upgrades");

    // 1. FTP URL percent-decoded credentials + path
    {
        let mut files = HashMap::new();
        files.insert("/dir/my file.bin".into(), payload.clone());
        let (port, stats) = spawn_mock_ftp(
            files,
            Some(("user@corp".into(), "p:ss/1%".into())),
            FtpServerMode::PassiveOnly,
            0,
        )
        .await;
        let engine = DownloadEngine::with_proxy(&ProxyConfig::Direct).unwrap();
        let out = dir.join("decoded.bin");
        let url = format!("ftp://user%40corp:p%3Ass%2F1%25@127.0.0.1:{port}/dir/my%20file.bin");
        engine
            .download(DownloadRequest::new(url, &out), DownloadControl::new(None), None)
            .await
            .expect("percent-decoded FTP URL credentials must authenticate cleanly");
        assert_eq!(std::fs::read(&out).unwrap(), payload);
        assert_eq!(stats.last_user.lock().unwrap().as_str(), "user@corp");
        assert_eq!(stats.last_pass.lock().unwrap().as_str(), "p:ss/1%");
        assert_eq!(stats.last_path.lock().unwrap().as_str(), "/dir/my file.bin");
    }

    // 2. FTP Active mode: Auto fallback to PORT, and Active fallback from PORT to EPRT
    for (tag, srv_mode, req_mode) in [
        ("active_port_auto", FtpServerMode::ActivePortOnly, FtpDataMode::Auto),
        ("active_eprt_only", FtpServerMode::ActiveEprtOnly, FtpDataMode::Active),
    ] {
        let mut files = HashMap::new();
        files.insert("/active.bin".into(), payload.clone());
        let (port, stats) = spawn_mock_ftp(files, None, srv_mode, 0).await;
        let engine = DownloadEngine::with_proxy(&ProxyConfig::Direct).unwrap();
        let out = dir.join(format!("{tag}.bin"));
        let mut req = DownloadRequest::new(format!("ftp://127.0.0.1:{port}/active.bin"), &out)
            .with_ftp_mode(req_mode);
        req.max_connections = 2;
        req.min_split_size = 32 * 1024;
        engine
            .download(req, DownloadControl::new(None), None)
            .await
            .unwrap_or_else(|e| panic!("FTP {tag} failed: {e}"));
        assert_eq!(std::fs::read(&out).unwrap(), payload);
        if srv_mode == FtpServerMode::ActivePortOnly {
            assert!(stats.port_cmds.load(Ordering::SeqCst) >= 1);
        } else {
            assert!(stats.eprt_cmds.load(Ordering::SeqCst) >= 1);
        }
    }

    // 3. FTP proxies: (a) HTTP CONNECT with 407 Digest, (b) SOCKS5 with RFC 1929 auth, (c) FTP Gateway
    {
        let mut files = HashMap::new();
        files.insert("/proxied.bin".into(), payload.clone());
        let (ftp_port, _) = spawn_mock_ftp(files.clone(), None, FtpServerMode::PassiveOnly, 0).await;

        // (a) HTTP CONNECT 407 Digest -> FTP server
        let (http_proxy, p_stats) = spawn_mock_http_proxy(
            MockProxyAuth::DigestSha256 {
                realm: "ftp-connect".into(),
                nonce: "ftpnonce407".into(),
                user: "cuser".into(),
                pass: "cpass".into(),
            },
            None,
            None,
        )
        .await;
        let engine_c = DownloadEngine::with_proxy(&ProxyConfig::PerProtocol(ProtocolProxies {
            ftp: Some(format!("http://cuser:cpass@{http_proxy}")),
            ..ProtocolProxies::default()
        }))
        .unwrap();
        let out_c = dir.join("ftp_via_connect.bin");
        engine_c
            .download(
                DownloadRequest::new(format!("ftp://origin.test:{ftp_port}/proxied.bin"), &out_c),
                DownloadControl::new(None),
                None,
            )
            .await
            .expect("FTP via HTTP CONNECT 407 Digest proxy must succeed");
        assert_eq!(std::fs::read(&out_c).unwrap(), payload);
        assert!(p_stats.challenges_407.load(Ordering::SeqCst) >= 2);
        assert!(p_stats.authed_requests.load(Ordering::SeqCst) >= 2);

        // (b) SOCKS5 with RFC 1929 username/password auth -> FTP server
        let (socks_addr, socks_cnt) = spawn_mock_socks5_proxy(
            Some(("suser".into(), "spass".into())),
            Some("127.0.0.1".into()),
        )
        .await;
        let engine_s = DownloadEngine::with_proxy(&ProxyConfig::PerProtocol(ProtocolProxies {
            ftp: Some(format!("socks5h://suser:spass@{socks_addr}")),
            ..ProtocolProxies::default()
        }))
        .unwrap();
        let out_s = dir.join("ftp_via_socks5.bin");
        engine_s
            .download(
                DownloadRequest::new(format!("ftp://origin.test:{ftp_port}/proxied.bin"), &out_s),
                DownloadControl::new(None),
                None,
            )
            .await
            .expect("FTP via authenticated SOCKS5 proxy must succeed");
        assert_eq!(std::fs::read(&out_s).unwrap(), payload);
        assert!(socks_cnt.load(Ordering::SeqCst) >= 2);

        // (c) FTP Gateway Proxy (`ftp://gwuser:gwpass@127.0.0.1:<gw_port>`)
        let (gw_port, gw_hits) = spawn_mock_ftp_gateway(
            ("gwuser".into(), "gwpass".into()),
            format!("targetuser@origin.test:{ftp_port}"),
            "targetpass".into(),
            files,
        )
        .await;
        let engine_gw = DownloadEngine::with_proxy(&ProxyConfig::PerProtocol(ProtocolProxies {
            ftp: Some(format!("ftp://gwuser:gwpass@127.0.0.1:{gw_port}")),
            ..ProtocolProxies::default()
        }))
        .unwrap();
        let out_gw = dir.join("ftp_via_gateway.bin");
        let mut req_gw = DownloadRequest::new(
            format!("ftp://targetuser:targetpass@origin.test:{ftp_port}/proxied.bin"),
            &out_gw,
        );
        req_gw.max_connections = 2;
        engine_gw
            .download(req_gw, DownloadControl::new(None), None)
            .await
            .expect("FTP via authenticated FTP Gateway proxy must succeed");
        assert_eq!(std::fs::read(&out_gw).unwrap(), payload);
        assert!(gw_hits.load(Ordering::SeqCst) >= 1);
    }

    // 4. Cross-segment FTP control connection reuse:
    // Pre-seed a 4-segment checkpoint and download with `max_connections = 1`:
    // Worker 0 MUST execute all 4 RETR segments while performing ONLY 1 login (reusing probe_ctrl)!
    {
        let mut files = HashMap::new();
        files.insert("/reused.bin".into(), payload.clone());
        let (port, stats) = spawn_mock_ftp(files, None, FtpServerMode::PassiveOnly, 0).await;

        let out = dir.join("reused.bin");
        let part = adm_core::part_path_for(&out);
        std::fs::write(&part, vec![0u8; payload.len()]).unwrap();
        let chunk = (payload.len() / 4) as u64;
        let cp = DownloadCheckpoint {
            version: 1,
            url: format!("ftp://127.0.0.1:{port}/reused.bin"),
            final_url: format!("ftp://127.0.0.1:{port}/reused.bin"),
            total_size: payload.len() as u64,
            etag: None,
            last_modified: None,
            segments: vec![
                Segment { id: 1, start: 0, current: 0, end: chunk, state: SegmentState::Pending, stolen_from: None, worker_id: None },
                Segment { id: 2, start: chunk, current: chunk, end: chunk * 2, state: SegmentState::Pending, stolen_from: None, worker_id: None },
                Segment { id: 3, start: chunk * 2, current: chunk * 2, end: chunk * 3, state: SegmentState::Pending, stolen_from: None, worker_id: None },
                Segment { id: 4, start: chunk * 3, current: chunk * 3, end: payload.len() as u64, state: SegmentState::Pending, stolen_from: None, worker_id: None },
            ],
        };
        save_checkpoint_atomic(&out, &cp).unwrap();

        let engine = DownloadEngine::with_proxy(&ProxyConfig::Direct).unwrap();
        let mut req = DownloadRequest::new(format!("ftp://127.0.0.1:{port}/reused.bin"), &out);
        req.max_connections = 1;
        req.resume = true;
        engine
            .download(req, DownloadControl::new(None), None)
            .await
            .expect("multi-segment FTP control reuse must succeed");

        assert_eq!(std::fs::read(&out).unwrap(), payload);
        assert_eq!(
            stats.retrs.load(Ordering::SeqCst),
            4,
            "all 4 segments must have been retrieved"
        );
        assert_eq!(
            stats.logins.load(Ordering::SeqCst),
            1,
            "worker must reuse the single authenticated control connection across all 4 segments"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}
