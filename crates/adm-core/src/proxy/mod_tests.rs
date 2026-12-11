use super::system::{parse_kde_manual_proxy, parse_macos_scutil_proxy, parse_no_proxy_entries};
use super::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[test]
fn normalizes_windows_proxy_formats() {
    assert_eq!(
        normalize_proxy_url("127.0.0.1:7897"),
        Some("http://127.0.0.1:7897".into())
    );
    assert_eq!(
        normalize_proxy_url("http=127.0.0.1:7890;https=127.0.0.1:7897"),
        Some("http://127.0.0.1:7897".into())
    );
    assert_eq!(
        normalize_proxy_url("socks5h://127.0.0.1:1080"),
        Some("socks5h://127.0.0.1:1080".into())
    );
    assert_eq!(
        normalize_proxy_url("socks=127.0.0.1:1080"),
        Some("socks5h://127.0.0.1:1080".into())
    );
}

#[test]
fn bypass_list_matches_exact_subdomains_trailing_dots_and_ipv6_in_correct_arg_order() {
    let bypass = vec![
        "example.com".to_string(),
        "*.internal.corp".to_string(),
        "[fe80::1]".to_string(),
        ".corp.local".to_string(),
        "10.0.*".to_string(),
    ];

    assert!(is_host_bypassed("example.com", &bypass));
    assert!(is_host_bypassed("EXAMPLE.COM.", &bypass));
    assert!(!is_host_bypassed("sub.example.com", &bypass));

    assert!(is_host_bypassed("api.internal.corp", &bypass));
    assert!(is_host_bypassed("a.b.internal.corp.", &bypass));
    assert!(!is_host_bypassed("internal.corp", &bypass));
    assert!(!is_host_bypassed("notinternal.corp", &bypass));

    assert!(is_host_bypassed("fe80::1", &bypass));

    assert!(is_host_bypassed("git.corp.local", &bypass));
    assert!(is_host_bypassed("corp.local", &bypass));
    assert!(!is_host_bypassed("evilcorp.local", &bypass));

    assert!(is_host_bypassed("10.0.42.9", &bypass));
    assert!(is_host_bypassed("127.0.0.1", &[]));
    assert!(is_host_bypassed("localhost", &[]));
    assert!(is_host_bypassed("::1", &[]));

    assert!(is_host_bypassed("anything.example.org", &["*".to_string()]));
}

#[test]
fn select_proxy_for_url_routes_bypassed_direct_and_others_proxied_for_manual_and_system() {
    let manual = resolve_proxy(&ProxyConfig::Custom("http://127.0.0.1:8888".into()));
    let system_like = ResolvedProxy {
        url: Some("http://127.0.0.1:7897".into()),
        source: "macos-system-proxy",
        pac_script: None,
        per_protocol: None,
    };
    let bypass = vec!["direct.test".into(), "*.bypass.test".into()];

    for (resolved, expected_proxy) in [
        (&manual, "http://127.0.0.1:8888"),
        (&system_like, "http://127.0.0.1:7897"),
    ] {
        assert_eq!(
            select_proxy_for_url(
                resolved,
                &bypass,
                &Url::parse("https://direct.test/a.bin").unwrap()
            ),
            None
        );
        assert_eq!(
            select_proxy_for_url(
                resolved,
                &bypass,
                &Url::parse("https://cdn.bypass.test./file.zip").unwrap()
            ),
            None
        );
        assert_eq!(
            select_proxy_for_url(
                resolved,
                &bypass,
                &Url::parse("https://public.example.org/file.zip").unwrap()
            ),
            Some(expected_proxy.to_string())
        );
    }
}

async fn spawn_fixed_http_responder(body: &'static str) -> std::net::SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut buf = [0u8; 2048];
                let _ = sock.read(&mut buf).await;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = sock.write_all(resp.as_bytes()).await;
            });
        }
    });
    addr
}

#[tokio::test]
async fn apply_proxy_with_bypass_sends_bypassed_direct_and_non_bypassed_to_proxy() {
    let target_addr = spawn_fixed_http_responder("DIRECT_OK").await;
    let proxy_addr = spawn_fixed_http_responder("PROXY_OK").await;

    let builder = reqwest::Client::builder()
        .resolve("bypassed.test", target_addr)
        .resolve("sub.bypass.test", target_addr)
        .resolve("proxied.test", target_addr);
    let (builder, _) = apply_proxy_with_bypass(
        builder,
        &ProxyConfig::Custom(format!("http://{proxy_addr}")),
        &["bypassed.test".into(), "*.bypass.test".into()],
    );
    let client = builder.build().unwrap();

    let direct_exact = client
        .get("http://bypassed.test/file")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(direct_exact, "DIRECT_OK");

    let direct_sub = client
        .get("http://sub.bypass.test/file")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(direct_sub, "DIRECT_OK");

    let via_proxy = client
        .get("http://proxied.test/file")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(via_proxy, "PROXY_OK");
}

#[test]
fn parses_macos_scutil_kde_and_no_proxy_env_entries() {
    let scutil_https = r#"
<dictionary> {
  HTTPEnable : 1
  HTTPPort : 7890
  HTTPProxy : 127.0.0.1
  HTTPSEnable : 1
  HTTPSPort : 7897
  HTTPSProxy : 127.0.0.1
}
"#;
    assert_eq!(
        parse_macos_scutil_proxy(scutil_https),
        Some("http://127.0.0.1:7897".into())
    );

    let scutil_socks = r#"
<dictionary> {
  HTTPEnable : 0
  SOCKSEnable : 1
  SOCKSProxy : 127.0.0.1
  SOCKSPort : 1080
}
"#;
    assert_eq!(
        parse_macos_scutil_proxy(scutil_socks),
        Some("socks5h://127.0.0.1:1080".into())
    );
    assert_eq!(
        parse_macos_scutil_proxy("<dictionary> { HTTPEnable : 0 }"),
        None
    );

    let kde_cfg = "[Proxy Settings]\nProxyType=1\nhttpProxy=http://10.0.0.2 8080\n";
    assert_eq!(
        parse_kde_manual_proxy(kde_cfg),
        Some("http://10.0.0.2:8080".into())
    );
    assert_eq!(
        parse_kde_manual_proxy("ProxyType=0\nhttpProxy=10.0.0.2 8080\n"),
        None
    );

    let no_proxy = parse_no_proxy_entries("localhost, .internal.corp:8080; *.local, [::1]");
    assert_eq!(
        no_proxy,
        vec!["localhost", ".internal.corp", "*.local", "[::1]"]
    );
    assert!(is_host_bypassed("svc.internal.corp", &no_proxy));
}

#[test]
fn select_proxy_candidates_evaluates_inline_pac_data_override() {
    let resolved = resolve_proxy(&ProxyConfig::Direct);
    let url = Url::parse("https://cdn.example.com/pkg.bin").unwrap();
    let pac_override = r#"pac_data:function FindProxyForURL(url, host) { return host.endsWith("example.com") ? "PROXY 127.0.0.1:8899; DIRECT" : "DIRECT"; }"#;
    let dirs = select_proxy_candidates_for_url(&resolved, &[], &url, Some(pac_override));
    assert_eq!(
        dirs,
        vec![
            PacDirective::Proxy("http://127.0.0.1:8899".into()),
            PacDirective::Direct
        ]
    );
}

#[test]
fn debug_formatting_redacts_proxy_credentials_per_adr_0005() {
    let custom = ProxyConfig::Custom("http://alice:S3cr3tP@ss!@127.0.0.1:8080".into());
    let custom_dbg = format!("{custom:?}");
    assert!(!custom_dbg.contains("S3cr3tP"));
    assert!(!custom_dbg.contains("alice"));
    assert!(custom_dbg.contains("***@127.0.0.1:8080"));

    let pp = ProtocolProxies {
        http: Some("http://u1:HttpPass99@10.0.0.1:3128".into()),
        https: Some("https://u2:HttpsPass88@10.0.0.2:3129".into()),
        ftp: Some("http://u3:FtpPass77@10.0.0.3:2121".into()),
        socks5: Some("socks5h://u4:SocksPass66@127.0.0.1:1080".into()),
    };
    let pp_cfg = ProxyConfig::PerProtocol(pp.clone());
    let pp_dbg = format!("{pp_cfg:?}");
    for secret in ["HttpPass99", "HttpsPass88", "FtpPass77", "SocksPass66", "u1", "u2", "u3", "u4"] {
        assert!(!pp_dbg.contains(secret), "leaked secret {secret} in {pp_dbg}");
    }
    assert!(pp_dbg.contains("***@10.0.0.1:3128"));
    assert!(pp_dbg.contains("***@127.0.0.1:1080"));

    let pac = ProxyConfig::Pac {
        source: "https://pacuser:PacSecret55@pac.corp.local/proxy.pac".into(),
        script: Some("function FindProxyForURL() { return 'DIRECT'; }".into()),
    };
    let pac_dbg = format!("{pac:?}");
    assert!(!pac_dbg.contains("PacSecret55"));
    assert!(!pac_dbg.contains("pacuser"));
    assert!(pac_dbg.contains("***@pac.corp.local/proxy.pac"));

    let resolved = ResolvedProxy {
        url: Some("http://bob:ResolvedPass44@proxy.local:8888".into()),
        source: "custom",
        pac_script: None,
        per_protocol: Some(pp),
    };
    let res_dbg = format!("{resolved:?}");
    assert!(!res_dbg.contains("ResolvedPass44"));
    assert!(!res_dbg.contains("HttpPass99"));
    assert!(res_dbg.contains("***@proxy.local:8888"));
}
