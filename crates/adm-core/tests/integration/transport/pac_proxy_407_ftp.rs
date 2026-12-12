
use adm_core::pac::{
    dns_resolve, evaluate_pac_directives, evaluate_pac_directives_with_dns, my_ip_address,
    DnsOverrideGuard, PacDirective,
};
use adm_core::{
    DownloadControl, DownloadEngine, DownloadRequest, HttpAuth, ProtocolProxies, ProxyConfig,
};
use crate::mock_net::ftp::{spawn_mock_ftp, FtpServerMode};
use crate::mock_net::proxy::{spawn_mock_http_proxy, spawn_mock_socks5_proxy, MockProxyAuth};
use crate::mock_net::{
    make_payload, reserve_dead_port, spawn_range_http_server, spawn_range_https_server,
    spawn_utf8_digest_server, temp_dir, test_root_certificate,
};
use std::collections::HashMap;
use std::sync::atomic::Ordering;

#[tokio::test]
async fn js_pac_engine_evaluates_complex_scripts_dns_resolve_and_multi_directive_failover() {
    let complex_pac = r#"
        const DOMAIN_MAP = {
            "corp.example": "PROXY 10.10.0.1:8080; DIRECT",
            "media.example": "SOCKS5 10.10.0.2:1080; PROXY 10.10.0.3:8080"
        };
        var DIRECT_CIDRS = [
            ["10.0.0.0", "255.0.0.0"],
            ["192.168.0.0", "255.255.0.0"]
        ];
        function lookupBySuffix(host) {
            var keys = Object.keys(DOMAIN_MAP);
            for (var i = 0; i < keys.length; i++) {
                var k = keys[i];
                if (host === k || dnsDomainIs(host, "." + k)) {
                    return DOMAIN_MAP[k];
                }
            }
            return null;
        }
        function isPrivateIp(ip) {
            if (!ip) return false;
            for (var i = 0; i < DIRECT_CIDRS.length; i++) {
                if (isInNet(ip, DIRECT_CIDRS[i][0], DIRECT_CIDRS[i][1])) {
                    return true;
                }
            }
            return false;
        }
        function FindProxyForURL(url, host) {
            if (!myIpAddress() || isPlainHostName(host)) return "DIRECT";
            var ip = dnsResolve(host);
            if (isPrivateIp(ip)) return "DIRECT";
            var mapped = lookupBySuffix(host);
            if (mapped) return mapped;
            if (/\.cdn\d+\.test$/i.test(host) && dnsDomainLevels(host) >= 2 && isResolvable(host)) {
                return "PROXY 127.0.0.1:3128; DIRECT";
            }
            return "PROXY 127.0.0.1:9999; DIRECT";
        }
    "#;

    let mut dns_map = HashMap::new();
    dns_map.insert("intranet.app.test".into(), Some("10.42.0.5".into()));
    dns_map.insert("dl.corp.example".into(), Some("203.0.113.10".into()));
    dns_map.insert("edge.cdn7.test".into(), Some("198.51.100.7".into()));
    dns_map.insert("nxdomain.test".into(), None);

    assert_eq!(
        evaluate_pac_directives_with_dns(
            complex_pac,
            "http://intranet.app.test/a.bin",
            "intranet.app.test",
            dns_map.clone(),
        ),
        vec![PacDirective::Direct]
    );
    assert_eq!(
        evaluate_pac_directives_with_dns(
            complex_pac,
            "https://dl.corp.example/f.zip",
            "dl.corp.example",
            dns_map.clone(),
        ),
        vec![
            PacDirective::Proxy("http://10.10.0.1:8080".into()),
            PacDirective::Direct,
        ]
    );
    assert_eq!(
        evaluate_pac_directives_with_dns(
            complex_pac,
            "https://edge.cdn7.test/v.mp4",
            "edge.cdn7.test",
            dns_map.clone(),
        ),
        vec![
            PacDirective::Proxy("http://127.0.0.1:3128".into()),
            PacDirective::Direct,
        ]
    );
    assert_eq!(
        evaluate_pac_directives_with_dns(
            complex_pac,
            "https://nxdomain.test/x",
            "nxdomain.test",
            dns_map,
        ),
        vec![
            PacDirective::Proxy("http://127.0.0.1:9999".into()),
            PacDirective::Direct,
        ]
    );
    assert_eq!(dns_resolve("127.0.0.1"), Some("127.0.0.1".into()));
    assert!(!my_ip_address().is_empty());

    // End-to-end PAC multi-directive sequential failover:
    // 1) Dead primary proxy -> live secondary proxy
    let payload = make_payload(17, 96 * 1024);
    let dead_port = reserve_dead_port().await;
    let (live_proxy_addr, proxy_stats) =
        spawn_mock_http_proxy(MockProxyAuth::None, Some(payload.clone()), None).await;
    let origin_addr = spawn_range_http_server(payload.clone()).await;

    let failover_pac = format!(
        r#"
        function FindProxyForURL(url, host) {{
            if (dnsResolve(host) === "198.51.100.50") {{
                return "PROXY 127.0.0.1:{dead_port}; PROXY {live_proxy_addr}; DIRECT";
            }}
            return "PROXY 127.0.0.1:{dead_port}; DIRECT";
        }}
        "#
    );
    let _dns_guard = DnsOverrideGuard::register([
        ("pac-proxy.test", Some("198.51.100.50")),
        ("pac-direct.test", Some("198.51.100.51")),
    ]);

    let engine = DownloadEngine::with_proxy(&ProxyConfig::Pac {
        source: "inline.pac".into(),
        script: Some(failover_pac),
    })
    .unwrap()
    .with_dns_resolve("pac-direct.test", origin_addr)
    .unwrap();

    let dir = temp_dir("pac_failover");
    let out1 = dir.join("via_secondary.bin");
    let mut req1 = DownloadRequest::new("http://pac-proxy.test/file.bin", &out1);
    req1.max_connections = 3;
    req1.min_split_size = 24 * 1024;
    let sum1 = engine
        .download(req1, DownloadControl::new(None), None)
        .await
        .expect("PAC failover from dead proxy to secondary proxy must succeed");
    assert_eq!(sum1.total_bytes, payload.len() as u64);
    assert_eq!(std::fs::read(&out1).unwrap(), payload);
    assert!(proxy_stats.authed_requests.load(Ordering::SeqCst) >= 2);

    // 2) Dead primary proxy -> DIRECT fallback
    let out2 = dir.join("via_direct.bin");
    let req2 = DownloadRequest::new(
        format!("http://pac-direct.test:{}/file.bin", origin_addr.port()),
        &out2,
    );
    let sum2 = engine
        .download(req2, DownloadControl::new(None), None)
        .await
        .expect("PAC failover from dead proxy to DIRECT must succeed");
    assert_eq!(sum2.total_bytes, payload.len() as u64);
    assert_eq!(std::fs::read(&out2).unwrap(), payload);

    // Verify helper parses multi-directive ordering cleanly.
    assert_eq!(
        evaluate_pac_directives(
            "function FindProxyForURL(u,h){ return 'PROXY 1.1.1.1:80; SOCKS5 2.2.2.2:1080; DIRECT'; }",
            "http://example.com/",
            "example.com"
        ),
        vec![
            PacDirective::Proxy("http://1.1.1.1:80".into()),
            PacDirective::Proxy("socks5h://2.2.2.2:1080".into()),
            PacDirective::Direct,
        ]
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn per_protocol_proxies_and_task_proxy_override_with_bypass() {
    let http_payload = make_payload(21, 32 * 1024);
    let https_payload = make_payload(22, 32 * 1024);
    let override_payload = make_payload(23, 32 * 1024);
    let bypass_payload = make_payload(24, 32 * 1024);
    let ftp_payload = make_payload(25, 32 * 1024);

    let (http_proxy_addr, http_stats) =
        spawn_mock_http_proxy(MockProxyAuth::None, Some(http_payload.clone()), None).await;
    let https_origin = spawn_range_https_server(https_payload.clone()).await;
    let (https_proxy_addr, https_stats) =
        spawn_mock_http_proxy(MockProxyAuth::None, None, Some(https_origin)).await;
    let (override_proxy_addr, override_stats) =
        spawn_mock_http_proxy(MockProxyAuth::None, Some(override_payload.clone()), None).await;
    let direct_origin = spawn_range_http_server(bypass_payload.clone()).await;

    let mut ftp_files = HashMap::new();
    ftp_files.insert("/pub/item.bin".into(), ftp_payload.clone());
    let (ftp_port, _) = spawn_mock_ftp(ftp_files, None, FtpServerMode::PassiveOnly, 0).await;
    let (socks_addr, socks_tunnels) =
        spawn_mock_socks5_proxy(None, Some("127.0.0.1".into())).await;

    let engine = DownloadEngine::with_proxy_bypass_and_ua(
        &ProxyConfig::PerProtocol(ProtocolProxies {
            http: Some(format!("http://{http_proxy_addr}")),
            https: Some(format!("http://{https_proxy_addr}")),
            ftp: None, // falls back to socks5
            socks5: Some(format!("socks5h://{socks_addr}")),
        }),
        &["*.bypass.test".into()],
        "ADM-Test/1.0",
    )
    .unwrap()
    .with_root_certificate(test_root_certificate())
    .unwrap()
    .with_dns_resolve("direct.bypass.test", direct_origin)
    .unwrap();

    let dir = temp_dir("per_proto");

    // 1. HTTP hits http_proxy only
    let p_http = dir.join("http.bin");
    engine
        .download(
            DownloadRequest::new("http://origin.test/a.bin", &p_http),
            DownloadControl::new(None),
            None,
        )
        .await
        .unwrap();
    assert_eq!(std::fs::read(&p_http).unwrap(), http_payload);
    assert!(http_stats.authed_requests.load(Ordering::SeqCst) >= 1);
    assert_eq!(https_stats.requests.load(Ordering::SeqCst), 0);

    // 2. HTTPS hits https_proxy CONNECT tunnel only
    let p_https = dir.join("https.bin");
    let http_before = http_stats.requests.load(Ordering::SeqCst);
    engine
        .download(
            DownloadRequest::new("https://https.test/b.bin", &p_https),
            DownloadControl::new(None),
            None,
        )
        .await
        .unwrap();
    assert_eq!(std::fs::read(&p_https).unwrap(), https_payload);
    assert!(https_stats.authed_requests.load(Ordering::SeqCst) >= 1);
    assert_eq!(http_stats.requests.load(Ordering::SeqCst), http_before);

    // 3. FTP falls back to socks5 proxy
    let p_ftp = dir.join("ftp.bin");
    engine
        .download(
            DownloadRequest::new(format!("ftp://origin.test:{ftp_port}/pub/item.bin"), &p_ftp),
            DownloadControl::new(None),
            None,
        )
        .await
        .unwrap();
    assert_eq!(std::fs::read(&p_ftp).unwrap(), ftp_payload);
    assert!(socks_tunnels.load(Ordering::SeqCst) >= 2);

    // 4. Per-task proxy_override routes to override_proxy instead of per-protocol http_proxy
    let p_ov = dir.join("override.bin");
    let req_ov = DownloadRequest::new("http://origin.test/ov.bin", &p_ov)
        .with_proxy_override(format!("http://{override_proxy_addr}"));
    engine
        .download(req_ov, DownloadControl::new(None), None)
        .await
        .unwrap();
    assert_eq!(std::fs::read(&p_ov).unwrap(), override_payload);
    assert!(override_stats.authed_requests.load(Ordering::SeqCst) >= 1);

    // 5. Bypass list still takes precedence over proxy_override
    let p_bypass = dir.join("bypass.bin");
    let ov_before = override_stats.requests.load(Ordering::SeqCst);
    let req_bypass = DownloadRequest::new(
        format!("http://direct.bypass.test:{}/b.bin", direct_origin.port()),
        &p_bypass,
    )
    .with_proxy_override(format!("http://{override_proxy_addr}"));
    engine
        .download(req_bypass, DownloadControl::new(None), None)
        .await
        .unwrap();
    assert_eq!(std::fs::read(&p_bypass).unwrap(), bypass_payload);
    assert_eq!(override_stats.requests.load(Ordering::SeqCst), ov_before);

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn proxy_407_digest_and_ntlmv2_for_http_and_https_connect_plus_utf8_digest() {
    let payload = make_payload(47, 48 * 1024);
    let dir = temp_dir("proxy_407");

    // 1. Plain HTTP via proxy requiring 407 Digest SHA-256
    {
        let (proxy_addr, stats) = spawn_mock_http_proxy(
            MockProxyAuth::DigestSha256 {
                realm: "corp-digest".into(),
                nonce: "proxynonce407".into(),
                user: "puser".into(),
                pass: "ppass@123".into(),
            },
            Some(payload.clone()),
            None,
        )
        .await;
        let engine = DownloadEngine::with_proxy(&ProxyConfig::Custom(format!(
            "http://puser:ppass%40123@{proxy_addr}"
        )))
        .unwrap();
        let out = dir.join("http_407_digest.bin");
        let mut req = DownloadRequest::new("http://origin.test/digest.bin", &out);
        req.max_connections = 2;
        req.min_split_size = 16 * 1024;
        engine
            .download(req, DownloadControl::new(None), None)
            .await
            .expect("HTTP 407 Digest proxy download must succeed");
        assert_eq!(std::fs::read(&out).unwrap(), payload);
        assert!(stats.challenges_407.load(Ordering::SeqCst) >= 1);
        assert!(stats.authed_requests.load(Ordering::SeqCst) >= 2);
    }

    // 2. Plain HTTP via proxy requiring 407 NTLMv2
    {
        let (proxy_addr, stats) = spawn_mock_http_proxy(
            MockProxyAuth::NtlmV2 {
                user: "ntlmuser".into(),
                pass: "NtlmP@ss99".into(),
                domain: "CORP".into(),
            },
            Some(payload.clone()),
            None,
        )
        .await;
        let engine = DownloadEngine::with_proxy(&ProxyConfig::Custom(format!(
            "http://ntlmuser:NtlmP%40ss99@{proxy_addr}"
        )))
        .unwrap();
        let out = dir.join("http_407_ntlm.bin");
        let mut req = DownloadRequest::new("http://origin.test/ntlm.bin", &out);
        req.max_connections = 2;
        engine
            .download(req, DownloadControl::new(None), None)
            .await
            .expect("HTTP 407 NTLMv2 proxy download must succeed");
        assert_eq!(std::fs::read(&out).unwrap(), payload);
        assert!(stats.challenges_407.load(Ordering::SeqCst) >= 2);
        assert!(stats.authed_requests.load(Ordering::SeqCst) >= 2);
    }

    // 3. HTTPS CONNECT tunnel via proxy requiring 407 Digest SHA-256 and 407 NTLMv2
    let https_origin = spawn_range_https_server(payload.clone()).await;
    for (name, auth) in [
        (
            "https_407_digest.bin",
            MockProxyAuth::DigestSha256 {
                realm: "tls-proxy".into(),
                nonce: "tlsnonce407".into(),
                user: "tuser".into(),
                pass: "tpass".into(),
            },
        ),
        (
            "https_407_ntlm.bin",
            MockProxyAuth::NtlmV2 {
                user: "tuser".into(),
                pass: "tpass".into(),
                domain: "CORP".into(),
            },
        ),
    ] {
        let (proxy_addr, stats) =
            spawn_mock_http_proxy(auth, None, Some(https_origin)).await;
        let engine = DownloadEngine::with_proxy(&ProxyConfig::Custom(format!(
            "http://tuser:tpass@{proxy_addr}"
        )))
        .unwrap()
        .with_root_certificate(test_root_certificate())
        .unwrap();
        let out = dir.join(name);
        let mut req = DownloadRequest::new("https://origin.test/secure.bin", &out);
        req.max_connections = 2;
        engine
            .download(req, DownloadControl::new(None), None)
            .await
            .unwrap_or_else(|e| panic!("HTTPS CONNECT 407 {name} failed: {e}"));
        assert_eq!(std::fs::read(&out).unwrap(), payload);
        assert!(stats.challenges_407.load(Ordering::SeqCst) >= 1);
        assert!(stats.authed_requests.load(Ordering::SeqCst) >= 1);
    }

    // 4. HTTP 401 Digest with UTF-8 username* (RFC 5987 / RFC 7616 §3.4)
    {
        let origin = spawn_utf8_digest_server(
            payload.clone(),
            "用户@测试",
            "秘密pw",
            "UTF-8''%E7%94%A8%E6%88%B7%40%E6%B5%8B%E8%AF%95",
        )
        .await;
        let engine = DownloadEngine::with_proxy(&ProxyConfig::Direct).unwrap();
        let out = dir.join("utf8_digest.bin");
        let mut req = DownloadRequest::new(format!("http://{origin}/utf8.bin"), &out);
        req.auth = Some(HttpAuth::new("用户@测试", "秘密pw"));
        engine
            .download(req, DownloadControl::new(None), None)
            .await
            .expect("UTF-8 Digest username* download must succeed");
        assert_eq!(std::fs::read(&out).unwrap(), payload);
    }

    let _ = std::fs::remove_dir_all(&dir);
}

