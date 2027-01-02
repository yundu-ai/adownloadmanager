use super::clipboard_monitor::*;

#[test]
fn suppresses_initial_clipboard_baseline_and_fires_only_on_new_matching_urls() {
    let mut filter = ClipboardFilter::new(DEFAULT_MAX_SEEN_CLIPBOARD_URLS);
    let exts = vec!["zip".into(), "iso".into(), "mp4".into()];
    let excluded = vec!["*.update.microsoft.com".into()];

    // Pre-existing clipboard URL when monitor is enabled must NEVER trigger an offer.
    let initial = filter.observe(
        true,
        Some("https://cdn.example.com/preexisting.zip"),
        &exts,
        &excluded,
    );
    assert!(initial.is_empty());

    // Identical unchanged clipboard remains silent.
    let same = filter.observe(
        true,
        Some("https://cdn.example.com/preexisting.zip"),
        &exts,
        &excluded,
    );
    assert!(same.is_empty());

    // Newly copied matching URL triggers once.
    let first = filter.observe(
        true,
        Some("https://releases.example.org/ubuntu-24.04.iso"),
        &exts,
        &excluded,
    );
    assert_eq!(
        first,
        vec!["https://releases.example.org/ubuntu-24.04.iso".to_string()]
    );

    // Copying a different text then copying the same URL again is deduplicated.
    assert!(
        filter
            .observe(true, Some("unrelated text"), &exts, &excluded)
            .is_empty()
    );
    assert!(
        filter
            .observe(
                true,
                Some("https://releases.example.org/ubuntu-24.04.iso"),
                &exts,
                &excluded,
            )
            .is_empty()
    );

    // Toggling off resets baseline so content copied while off does NOT fire upon re-enable.
    assert!(filter.observe(false, None, &exts, &excluded).is_empty());
    assert!(
        filter
            .observe(
                true,
                Some("https://mirror.example.org/copied-while-off.mp4"),
                &exts,
                &excluded,
            )
            .is_empty()
    );
}

#[test]
fn filters_by_capture_extensions_and_excludes_domain_and_url_path_wildcards() {
    let mut filter = ClipboardFilter::new(DEFAULT_MAX_SEEN_CLIPBOARD_URLS);
    let exts = vec![".ZIP".into(), "bin".into(), "mp4".into()];
    let excluded = vec![
        "*.corp.local".into(),
        "blocked.example.com".into(),
        "https://host.example.org/path/*.bin".into(),
        "*.cdn.net/private/*".into(),
        "/secret/*".into(),
        "*/ads/*.mp4".into(),
    ];

    // Seed empty baseline
    filter.observe(true, Some(""), &exts, &excluded);

    let batch = "\
https://sub.corp.local/files/a.zip
https://blocked.example.com/files/b.zip
https://host.example.org/path/firmware-v2.bin
https://host.example.org/other/firmware-v2.bin
https://edge.cdn.net/private/video.mp4
https://edge.cdn.net/public/video.mp4
https://any.example.com/secret/data.zip
https://media.example.com/ads/promo.mp4
https://good.example.com/page.html
https://good.example.com/archive.zip?token=123
";

    let matched = filter.observe(true, Some(batch), &exts, &excluded);
    assert_eq!(
        matched,
        vec![
            "https://host.example.org/other/firmware-v2.bin".to_string(),
            "https://edge.cdn.net/public/video.mp4".to_string(),
            "https://good.example.com/archive.zip?token=123".to_string(),
        ]
    );

    // Wildcard '*' extension allows URLs without matching known extensions.
    let all_exts = vec!["*".into()];
    let any_matched = filter.observe(
        true,
        Some("https://good.example.com/download/item"),
        &all_exts,
        &excluded,
    );
    assert_eq!(
        any_matched,
        vec!["https://good.example.com/download/item".to_string()]
    );
}

#[test]
fn deduplicates_with_bounded_512_entry_fifo_eviction() {
    assert_eq!(DEFAULT_MAX_SEEN_CLIPBOARD_URLS, 512);
    let mut filter = ClipboardFilter::new(512);
    let exts = vec!["zip".into()];
    filter.observe(true, Some("init"), &exts, &[]);

    for i in 0..512 {
        let url = format!("https://fifo.example.com/file_{i}.zip");
        let res = filter.observe(true, Some(&url), &exts, &[]);
        assert_eq!(res, vec![url]);
    }
    assert_eq!(filter.seen_len(), 512);

    // file_0 is still inside the 512-entry window -> suppressed.
    let still_seen = filter.observe(
        true,
        Some("https://fifo.example.com/file_0.zip"),
        &exts,
        &[],
    );
    assert!(still_seen.is_empty());

    // Inserting the 513th distinct URL evicts file_0 (oldest FIFO entry).
    let url_512 = "https://fifo.example.com/file_512.zip";
    assert_eq!(
        filter.observe(true, Some(url_512), &exts, &[]),
        vec![url_512.to_string()]
    );
    assert_eq!(filter.seen_len(), 512);

    // Now file_0 was evicted so it can be captured again, while file_1 is still remembered.
    assert!(
        filter
            .observe(
                true,
                Some("https://fifo.example.com/file_1.zip"),
                &exts,
                &[],
            )
            .is_empty()
    );
    assert_eq!(
        filter.observe(
            true,
            Some("https://fifo.example.com/file_0.zip"),
            &exts,
            &[],
        ),
        vec!["https://fifo.example.com/file_0.zip".to_string()]
    );
}

#[test]
fn matches_url_wildcards_precisely_across_host_and_path_patterns() {
    assert!(matches_url_wildcard(
        "https://a.example.com/x.zip",
        "*.example.com"
    ));
    assert!(!matches_url_wildcard(
        "https://example.com/x.zip",
        "*.example.com"
    ));
    assert!(!matches_url_wildcard(
        "https://badexample.com/x.zip",
        "*.example.com"
    ));
    assert!(matches_url_wildcard(
        "https://host.com/path/test.bin?v=1",
        "https://host.com/path/*.bin"
    ));
    assert!(!matches_url_wildcard(
        "https://host.com/other/test.bin",
        "https://host.com/path/*.bin"
    ));
    assert!(matches_url_wildcard("https://dl.site.io/v1/item.zip", "*"));
}
