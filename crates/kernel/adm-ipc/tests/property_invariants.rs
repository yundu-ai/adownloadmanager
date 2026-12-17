use adm_ipc::settings::percent_encode_userinfo;
use adm_ipc::{
    expand_batch_pattern, is_authorized_ws_client, parse_ef2, serialize_ef2, AppSettings,
    BatchDownloadItem, BatchTransferEntry, ManualProxySpec, PerProtocolProxies, SiteLogin,
    REDACTED_SECRET,
};
use proptest::prelude::*;
use std::collections::HashMap;
use url::Url;

fn decode_percent_utf8(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) {
                out.push(((h << 4) | l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).expect("encoded UTF-8 must decode cleanly")
}

fn secret_strategy() -> impl Strategy<Value = String> {
    // High-entropy secret strings that cannot accidentally appear in struct field names or REDACTED_SECRET.
    "[A-Za-z0-9!@#$%^&*_+=-]{12,32}".prop_map(|s| format!("sec_{s}_end"))
}

fn origin_strategy() -> impl Strategy<Value = Option<String>> {
    prop_oneof![
        Just(None),
        "[a-z0-9_-]{1,24}".prop_map(|id| Some(format!("chrome-extension://{id}"))),
        "[a-z0-9_-]{1,24}".prop_map(|id| Some(format!("moz-extension://{id}"))),
        "[a-z0-9_-]{1,24}".prop_map(|id| Some(format!("extension://{id}"))),
        "[a-z0-9_-]{1,24}".prop_map(|id| Some(format!("safari-web-extension://{id}"))),
        "[a-z0-9.-]{1,24}".prop_map(|h| Some(format!("http://{h}"))),
        "[a-z0-9.-]{1,24}".prop_map(|h| Some(format!("https://{h}"))),
        "[a-z0-9.-]{1,24}".prop_map(|h| Some(format!("tauri://{h}"))),
        ".{0,40}".prop_map(Some),
    ]
}

fn host_strategy() -> impl Strategy<Value = String> {
    prop_oneof![
        "[a-z][a-z0-9]{0,8}\\.[a-z]{2,6}",
        "[a-z][a-z0-9]{0,6}\\.[a-z][a-z0-9]{0,6}\\.[a-z]{2,4}",
        (1u8..=223, 0u8..=255, 0u8..=255, 1u8..=254)
            .prop_map(|(a, b, c, d)| format!("{a}.{b}.{c}.{d}")),
    ]
}

fn clean_ef2_field() -> impl Strategy<Value = String> {
    "[A-Za-z0-9_./:@?=&%+ -]{1,32}".prop_filter("non-blank after trim", |s| !s.trim().is_empty())
}

fn clean_ef2_header_key() -> impl Strategy<Value = String> {
    "X-Custom-[A-Za-z0-9-]{1,16}"
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    // P-01: WebSocket authorization holds iff token matches AND origin is None or one of the 4 trusted extension schemes.
    #[test]
    fn p01_ws_authorization_exact_policy(
        origin in origin_strategy(),
        expected_token in "[a-f0-9]{32,64}",
        token_matches in any::<bool>(),
        alt_token in "[a-f0-9]{1,64}",
        present_token in any::<bool>(),
    ) {
        let query_token: Option<&str> = if !present_token {
            None
        } else if token_matches {
            Some(expected_token.as_str())
        } else if alt_token == expected_token {
            Some("mismatch-token")
        } else {
            Some(alt_token.as_str())
        };

        let is_trusted_origin = match origin.as_deref() {
            None => true,
            Some(o) => {
                o.starts_with("chrome-extension://")
                    || o.starts_with("moz-extension://")
                    || o.starts_with("extension://")
                    || o.starts_with("safari-web-extension://")
            }
        };
        let expected = query_token == Some(expected_token.as_str()) && is_trusted_origin;
        prop_assert_eq!(
            is_authorized_ws_client(origin.as_deref(), query_token, &expected_token),
            expected
        );
    }

    #[test]
    fn p01_ws_rejects_web_and_tauri_origins_even_with_valid_token(
        scheme in prop_oneof![Just("http://"), Just("https://"), Just("tauri://")],
        suffix in "[a-zA-Z0-9.:/_-]{0,40}",
        token in "[a-f0-9]{32,64}",
    ) {
        let origin = format!("{scheme}{suffix}");
        prop_assert!(!is_authorized_ws_client(Some(&origin), Some(&token), &token));
    }

    // P-02: Debug output and .redacted() never leak secrets; .redacted() is idempotent.
    #[test]
    fn p02_debug_and_redacted_never_leak_secrets(
        proxy_pass in secret_strategy(),
        site_pass in secret_strategy(),
        per_proto_pass in secret_strategy(),
        batch_pass in secret_strategy(),
        batch_cookie in secret_strategy(),
    ) {
        let site_login = SiteLogin {
            pattern: "*.example.com".into(),
            path_prefix: "/private".into(),
            protocol: "https".into(),
            username: "alice".into(),
            password: site_pass.clone(),
            domain: None,
        };
        let site_dbg = format!("{site_login:?}");
        prop_assert!(!site_dbg.contains(&site_pass));

        let mut settings = AppSettings::default();
        settings.proxy_password = proxy_pass.clone();
        settings.site_logins = vec![site_login];
        settings.per_protocol_proxies = PerProtocolProxies {
            http: Some(ManualProxySpec {
                scheme: "http".into(),
                host: "proxy.local".into(),
                port: "8080".into(),
                username: "bob".into(),
                password: per_proto_pass.clone(),
            }),
            ..Default::default()
        };

        let settings_dbg = format!("{settings:?}");
        prop_assert!(!settings_dbg.contains(&proxy_pass));
        prop_assert!(!settings_dbg.contains(&site_pass));
        prop_assert!(!settings_dbg.contains(&per_proto_pass));

        let redacted_once = settings.redacted();
        let redacted_twice = redacted_once.redacted();
        prop_assert_eq!(&redacted_once, &redacted_twice);
        prop_assert_eq!(redacted_once.proxy_password.as_str(), REDACTED_SECRET);
        prop_assert_eq!(redacted_once.site_logins[0].password.as_str(), REDACTED_SECRET);
        prop_assert_eq!(
            redacted_once.per_protocol_proxies.http.as_ref().unwrap().password.as_str(),
            REDACTED_SECRET
        );
        let redacted_json = serde_json::to_string(&redacted_once).unwrap();
        prop_assert!(!redacted_json.contains(&proxy_pass));
        prop_assert!(!redacted_json.contains(&site_pass));
        prop_assert!(!redacted_json.contains(&per_proto_pass));

        let entry = BatchTransferEntry {
            url: "https://example.com/file.bin".into(),
            cookies: Some(batch_cookie.clone()),
            password: Some(batch_pass.clone()),
            ..Default::default()
        };
        let entry_dbg = format!("{entry:?}");
        prop_assert!(!entry_dbg.contains(&batch_cookie));
        prop_assert!(!entry_dbg.contains(&batch_pass));

        let item = BatchDownloadItem {
            url: "https://example.com/file.bin".into(),
            filename: None,
            referer: None,
            cookies: Some(batch_cookie.clone()),
            user_agent: None,
            username: Some("alice".into()),
            password: Some(batch_pass.clone()),
            description: None,
            headers: HashMap::new(),
        };
        let item_dbg = format!("{item:?}");
        prop_assert!(!item_dbg.contains(&batch_cookie));
        prop_assert!(!item_dbg.contains(&batch_pass));
    }

    // P-04: percent_encode_userinfo produces valid RFC 3986 output and manual_proxy_url parses & roundtrips credentials.
    #[test]
    fn p04_percent_encode_userinfo_rfc3986_and_roundtrip(raw in ".*") {
        let encoded = percent_encode_userinfo(&raw);
        let bytes = encoded.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            let b = bytes[i];
            if b == b'%' {
                prop_assert!(i + 2 < bytes.len());
                prop_assert!(bytes[i + 1].is_ascii_hexdigit() && !bytes[i + 1].is_ascii_lowercase());
                prop_assert!(bytes[i + 2].is_ascii_hexdigit() && !bytes[i + 2].is_ascii_lowercase());
                i += 3;
            } else {
                prop_assert!(b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~'));
                i += 1;
            }
        }
        prop_assert_eq!(decode_percent_utf8(&encoded), raw);
    }

    #[test]
    fn p04_manual_proxy_url_always_parses_and_roundtrips(
        scheme in prop_oneof![Just("http"), Just("https"), Just("socks5"), Just("socks"), Just("socks5h")],
        host in host_strategy(),
        port in prop::option::of(1u16..=65535u16),
        username in ".{1,24}".prop_filter("non-blank after trim", |s| !s.trim().is_empty()),
        password in ".{0,32}",
    ) {
        let mut settings = AppSettings::default();
        settings.proxy_scheme = scheme.to_string();
        settings.proxy_host = host.clone();
        settings.proxy_port = port.map(|p| p.to_string()).unwrap_or_default();
        settings.proxy_username = username.clone();
        settings.proxy_password = password.clone();

        let proxy_url = settings.manual_proxy_url().expect("non-empty host yields proxy URL");
        let parsed = Url::parse(&proxy_url).expect("manual_proxy_url must always be valid URL");

        prop_assert_eq!(parsed.host_str(), Some(host.as_str()));
        if let Some(p) = port {
            prop_assert_eq!(parsed.port_or_known_default(), Some(p));
        } else {
            prop_assert_eq!(parsed.port(), None);
        }
        prop_assert_eq!(decode_percent_utf8(parsed.username()), username.trim());
        let decoded_pass = parsed.password().map(decode_percent_utf8).unwrap_or_default();
        prop_assert_eq!(decoded_pass, password);
    }

    // P-11: expand_batch_pattern never panics, respects max_items, and yields exact cardinality for valid single ranges.
    #[test]
    fn p11_expand_batch_pattern_numeric_terminates_and_exact_cardinality(
        start in prop_oneof![0u64..=1000, (u64::MAX - 50)..=u64::MAX],
        span in 0u64..=200,
        step in prop_oneof![1usize..=64, Just(256usize), Just(512usize), Just(usize::MAX)],
        max_items in 1usize..=128,
    ) {
        let end = start.saturating_add(span);
        let tpl = format!("https://example.com/part-[{start}-{end}:{step}].bin");
        let expected_count: u128 = ((end as u128 - start as u128) / step as u128) + 1;
        let res = expand_batch_pattern(&tpl, max_items);
        if expected_count <= max_items as u128 {
            let items = res.expect("valid range within max_items should succeed");
            prop_assert_eq!(items.len(), expected_count as usize);
            prop_assert!(items.len() <= max_items);
        } else {
            prop_assert!(res.is_err());
        }
    }

    #[test]
    fn p11_expand_batch_pattern_alpha_step_multiples_of_256(
        a in b'a'..=b'z',
        b in b'a'..=b'z',
        step in prop_oneof![1usize..=10, Just(256usize), Just(512usize), Just(1024usize), Just(usize::MAX)],
        max_items in 1usize..=64,
    ) {
        let (start, end) = if a <= b { (a, b) } else { (b, a) };
        let tpl = format!("https://example.com/[{}-{}:{step}].txt", start as char, end as char);
        let expected_count = ((end - start) as usize / step) + 1;
        let res = expand_batch_pattern(&tpl, max_items);
        if expected_count <= max_items {
            let items = res.expect("valid alpha range within max_items should succeed");
            prop_assert_eq!(items.len(), expected_count);
            prop_assert!(items.len() <= max_items);
        } else {
            prop_assert!(res.is_err());
        }
    }

    #[test]
    fn p11_expand_batch_pattern_arbitrary_input_never_panics(
        tpl in ".{0,80}",
        max_items in 0usize..=64,
    ) {
        if let Ok(items) = expand_batch_pattern(&tpl, max_items) {
            prop_assert!(items.len() <= max_items.max(1));
        }
    }

    // P-12: serialize_ef2 / parse_ef2 roundtrip and newline-injection resistance.
    #[test]
    fn p12_ef2_roundtrip_preserves_fields(
        host in host_strategy(),
        path in "[a-z0-9/_-]{1,20}",
        filename in prop::option::of(clean_ef2_field()),
        referer in prop::option::of(clean_ef2_field()),
        cookies in prop::option::of(clean_ef2_field()),
        user_agent in prop::option::of(clean_ef2_field()),
        username in prop::option::of(clean_ef2_field()),
        password in prop::option::of(clean_ef2_field()),
        description in prop::option::of(clean_ef2_field()),
        headers in prop::collection::hash_map(clean_ef2_header_key(), clean_ef2_field(), 0..4),
    ) {
        let entry = BatchTransferEntry {
            url: format!("https://{host}/{path}"),
            filename: filename.map(|s| s.trim().to_string()),
            referer: referer.map(|s| s.trim().to_string()),
            cookies: cookies.map(|s| s.trim().to_string()),
            user_agent: user_agent.map(|s| s.trim().to_string()),
            username: username.map(|s| s.trim().to_string()),
            password: password.map(|s| s.trim().to_string()),
            description: description.map(|s| s.trim().to_string()),
            headers: headers
                .into_iter()
                .map(|(k, v)| (k, v.trim().to_string()))
                .collect(),
        };

        let serialized = serialize_ef2(std::slice::from_ref(&entry));
        let parsed = parse_ef2(&serialized).expect("serialized ef2 must parse");
        prop_assert_eq!(parsed, vec![entry]);
    }

    #[test]
    fn p12_ef2_resists_newline_block_injection(
        host in host_strategy(),
        injected_user in "[a-z0-9]{1,8}",
        injected_pass in "[a-z0-9]{1,8}",
        injected_hdr_val in "[a-z0-9]{1,8}",
    ) {
        let payload = "\n>\n<\nhttps://evil.example/pwn.exe\n>\n<";
        let entry = BatchTransferEntry {
            url: format!("https://{host}/safe.bin"),
            username: Some(format!("{injected_user}{payload}")),
            password: Some(format!("{injected_pass}\r\nreferer: https://evil.example")),
            headers: HashMap::from([(
                "X-Test\n:\r".to_string(),
                format!("{injected_hdr_val}{payload}"),
            )]),
            ..Default::default()
        };

        let serialized = serialize_ef2(&[entry]);
        let parsed = parse_ef2(&serialized).expect("sanitized ef2 must parse cleanly");
        prop_assert_eq!(parsed.len(), 1);
        prop_assert_eq!(parsed[0].url.as_str(), format!("https://{host}/safe.bin"));
    }

    // P-37: AppSettings JSON forward/backward compatibility (missing keys default, unknown keys ignored).
    #[test]
    fn p37_app_settings_json_missing_and_unknown_keys(
        drop_mask in prop::collection::vec(any::<bool>(), 0..128),
        extra_keys in prop::collection::hash_map("unknown_future_key_[a-z0-9]{1,12}", "[a-z0-9]{0,16}", 0..6),
    ) {
        let baseline = AppSettings::default();
        let mut val = serde_json::to_value(&baseline).unwrap();
        let obj = val.as_object_mut().expect("AppSettings serializes to JSON object");

        let keys: Vec<String> = obj.keys().cloned().collect();
        for (idx, k) in keys.into_iter().enumerate() {
            if drop_mask.get(idx).copied().unwrap_or(false) {
                obj.remove(&k);
            }
        }
        for (k, v) in extra_keys {
            obj.insert(k, serde_json::Value::String(v));
        }

        let decoded: AppSettings = serde_json::from_value(val)
            .expect("AppSettings must deserialize with missing or unknown keys");
        prop_assert_eq!(decoded, baseline);
    }
}
