use super::*;

#[test]
fn expands_numeric_letter_step_and_multi_group_patterns() {
    let padded = expand_batch_pattern("https://cdn.example/img_[001-004].jpg", 100).unwrap();
    assert_eq!(
        padded,
        vec![
            "https://cdn.example/img_001.jpg",
            "https://cdn.example/img_002.jpg",
            "https://cdn.example/img_003.jpg",
            "https://cdn.example/img_004.jpg",
        ]
    );

    let stepped = expand_batch_pattern("https://ex/p_[01-07:3].png", 100).unwrap();
    assert_eq!(
        stepped,
        vec![
            "https://ex/p_01.png",
            "https://ex/p_04.png",
            "https://ex/p_07.png",
        ]
    );

    let cartesian = expand_batch_pattern("https://ex/[a-b]_[1-2].zip", 100).unwrap();
    assert_eq!(
        cartesian,
        vec![
            "https://ex/a_1.zip",
            "https://ex/a_2.zip",
            "https://ex/b_1.zip",
            "https://ex/b_2.zip",
        ]
    );

    let upper = expand_batch_pattern("https://ex/vol_[A-C].pdf", 100).unwrap();
    assert_eq!(
        upper,
        vec![
            "https://ex/vol_A.pdf",
            "https://ex/vol_B.pdf",
            "https://ex/vol_C.pdf",
        ]
    );
}

#[test]
fn rejects_reversed_invalid_and_oversized_batch_patterns() {
    assert!(expand_batch_pattern("https://ex/[10-1].bin", 100).is_err());
    assert!(expand_batch_pattern("https://ex/[z-a].bin", 100).is_err());
    assert!(expand_batch_pattern("https://ex/[a-Z].bin", 100).is_err());
    assert!(expand_batch_pattern("https://ex/[1-5:0].bin", 100).is_err());
    assert!(expand_batch_pattern("https://ex/[001-100.bin", 100).is_err());
    assert!(expand_batch_pattern("https://ex/[].bin", 100).is_err());
    // Cartesian cap protection: 100 * 100 = 10_000 > 500
    assert!(expand_batch_pattern("https://ex/[001-100]/[001-100].bin", 500).is_err());
}

#[test]
fn roundtrips_ef2_and_txt_formats_with_full_metadata() {
    let entries = vec![
        BatchTransferEntry {
            url: "https://files.example.com/release.zip".into(),
            filename: Some("release.zip".into()),
            referer: Some("https://files.example.com/downloads".into()),
            cookies: Some("sid=xyz123; theme=dark".into()),
            user_agent: Some("ADM/1.0".into()),
            username: Some("alice".into()),
            password: Some("s3cr3t".into()),
            description: Some("Main release archive".into()),
            headers: HashMap::new(),
        },
        BatchTransferEntry {
            url: "ftp://mirror.example.org/pub/readme.txt".into(),
            filename: None,
            referer: None,
            cookies: None,
            user_agent: None,
            username: None,
            password: None,
            description: Some("Mirror readme".into()),
            headers: HashMap::new(),
        },
    ];

    let ef2 = serialize_ef2(&entries);
    let parsed_ef2 = parse_import_file(&ef2, Some("backup.ef2")).unwrap();
    assert_eq!(parsed_ef2, entries);

    let txt = serialize_txt_urls(&entries);
    let parsed_txt = parse_import_file(&txt, Some("links.txt")).unwrap();
    assert_eq!(parsed_txt.len(), 2);
    assert_eq!(parsed_txt[0].url, entries[0].url);
    assert_eq!(parsed_txt[1].url, entries[1].url);

    assert!(parse_ef2("<\nhttps://broken.example/file.bin\n").is_err());

    // ADR-0005: BatchTransferEntry Debug must redact password & cookies.
    let dbg = format!("{:?}", entries[0]);
    assert!(!dbg.contains("s3cr3t"), "password leaked in Debug: {dbg}");
    assert!(!dbg.contains("xyz123"), "cookies leaked in Debug: {dbg}");
}

#[test]
fn handles_large_letter_step_and_u64_max_numeric_overflow_safely() {
    // Regression: step=256 previously truncated to u8=0 causing an infinite loop.
    let stepped = expand_batch_pattern("https://ex.com/[a-z:256].bin", 100).unwrap();
    assert_eq!(stepped, vec!["https://ex.com/a.bin"]);

    // Regression: u64::MAX range must return a clean limit error rather than overflowing.
    assert!(expand_batch_pattern("https://ex.com/[0-18446744073709551615].bin", 100).is_err());
}

#[test]
fn normalizes_urls_and_extracts_deduped_clipboard_entries() {
    assert_eq!(
        normalize_url_for_dedup("HTTPS://Example.COM:443/dl/app.zip#section"),
        normalize_url_for_dedup("https://example.com/dl/app.zip")
    );
    assert_ne!(
        normalize_url_for_dedup("https://example.com/dl?id=1"),
        normalize_url_for_dedup("https://example.com/dl?id=2")
    );

    let mixed = r#"
        Check [release](https://cdn.example.com/a.zip),
        also <a href="http://cdn.example.com:80/b.tar.gz">mirror</a>!
        Duplicate: https://CDN.EXAMPLE.COM:443/a.zip#top
        FTP: ftp://files.example.org/pub/doc.pdf.
        Ignored: mailto:user@example.com file:///etc/passwd
    "#;
    let extracted = extract_clipboard_entries(mixed);
    let urls: Vec<&str> = extracted.iter().map(|e| e.url.as_str()).collect();
    assert_eq!(
        urls,
        vec![
            "https://cdn.example.com/a.zip",
            "http://cdn.example.com/b.tar.gz",
            "ftp://files.example.org/pub/doc.pdf",
        ]
    );

    let ef2 = "<\nhttps://example.com/v1.zip\nreferer: https://example.com/page\n>\n<\nhttps://example.com/v1.zip#dup\n>\n";
    let from_ef2 = extract_clipboard_entries(ef2);
    assert_eq!(from_ef2.len(), 1);
    assert_eq!(from_ef2[0].referer.as_deref(), Some("https://example.com/page"));
}

#[test]
fn ef2_blocks_newline_injection_and_roundtrips_custom_headers() {
    let injected = BatchTransferEntry {
        url: "https://safe.example.com/file.zip".into(),
        filename: Some("safe.zip\r\n>\r\n<\r\nhttps://evil.example/a.exe".into()),
        description: Some("Legit\n>\n<\nhttps://evil.example/payload.exe\n".into()),
        headers: HashMap::from([
            ("X-Custom-Header".into(), "val1\r\n>\n<\nhttps://evil.example/b.exe".into()),
            ("Accept-Language".into(), "en-US".into()),
            ("Authorization".into(), "Bearer secret-token".into()),
            ("Referer".into(), "https://should-be-skipped.example".into()),
            ("Cookie".into(), "skip=1".into()),
            ("User-Agent".into(), "skip-ua".into()),
            ("Username".into(), "skip-user".into()),
            ("Password".into(), "skip-pass".into()),
            ("Description".into(), "skip-desc".into()),
        ]),
        ..Default::default()
    };

    let serialized = serialize_ef2(&[injected]);
    assert!(
        !serialized.contains("Bearer secret-token"),
        "Authorization header must not be serialized: {serialized}"
    );

    let parsed = parse_ef2(&serialized).unwrap();
    assert_eq!(parsed.len(), 1, "forged entry must not be injected: {parsed:?}");
    assert_eq!(parsed[0].url, "https://safe.example.com/file.zip");
    assert_eq!(
        parsed[0].headers.get("Accept-Language").map(String::as_str),
        Some("en-US")
    );
    assert!(parsed[0].headers.contains_key("X-Custom-Header"));
    assert!(!parsed[0].headers.contains_key("Authorization"));
    assert!(!parsed[0].headers.contains_key("Referer"));
    assert!(parsed[0].referer.is_none());
    assert!(parsed[0].cookies.is_none());
}
