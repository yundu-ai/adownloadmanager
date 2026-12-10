use super::*;

#[test]
fn matches_exact_and_wildcard_excluded_domains() {
    let excluded = vec![
        "*.update.microsoft.com".to_string(),
        "download.windowsupdate.com".to_string(),
    ];
    assert!(is_excluded_domain("a.update.microsoft.com", &excluded));
    assert!(is_excluded_domain("sub.a.update.microsoft.com", &excluded));
    assert!(is_excluded_domain("download.windowsupdate.com", &excluded));
    assert!(!is_excluded_domain("update.microsoft.com", &excluded));
    assert!(!is_excluded_domain("evil-update.microsoft.com", &excluded));
    assert!(!is_excluded_domain("cdn.example.org", &excluded));
}

#[test]
fn clipboard_monitor_filters_extensions_domains_and_deduplicates() {
    let exts = vec!["zip".into(), "iso".into(), "mp4".into()];
    let excluded = vec!["*.blocked.example".into()];
    let mut mon = ClipboardMonitorState::default();

    // Matching HTTP + FTP URLs trigger once.
    let first = mon.evaluate_clipboard_text(
        "https://cdn.example.com/release.zip?token=1",
        &exts,
        &excluded,
    );
    assert_eq!(first, vec!["https://cdn.example.com/release.zip?token=1"]);

    // Repeating identical clipboard content produces nothing.
    assert!(mon
        .evaluate_clipboard_text("https://cdn.example.com/release.zip?token=1", &exts, &excluded)
        .is_empty());

    // Copying something else, then copying the SAME URL again is still deduplicated!
    assert!(mon
        .evaluate_clipboard_text("plain note", &exts, &excluded)
        .is_empty());
    assert!(mon
        .evaluate_clipboard_text("https://cdn.example.com/release.zip?token=1", &exts, &excluded)
        .is_empty());

    // Excluded domain is skipped even with matching extension.
    assert!(mon
        .evaluate_clipboard_text("https://dl.blocked.example/app.iso", &exts, &excluded)
        .is_empty());

    // Non-matching extension is skipped.
    assert!(mon
        .evaluate_clipboard_text("https://cdn.example.com/index.html", &exts, &excluded)
        .is_empty());

    // FTP URL with matching extension is accepted.
    let ftp = mon.evaluate_clipboard_text("ftp://mirror.example.org/pub/disk.iso", &exts, &excluded);
    assert_eq!(ftp, vec!["ftp://mirror.example.org/pub/disk.iso"]);
}

#[test]
fn extracts_deduplicated_urls_from_dropped_text_and_url_shortcuts() {
    let text = r#"
        [InternetShortcut]
        URL=https://files.example.com/archive.zip
        Check out (https://files.example.com/archive.zip), and <ftp://ftp.example.org/pub/a.tar.gz>.
        Also "https://cdn.example.net/video.mp4?hd=1"!
    "#;
    let urls = extract_urls_from_text(text);
    assert_eq!(
        urls,
        vec![
            "https://files.example.com/archive.zip",
            "ftp://ftp.example.org/pub/a.tar.gz",
            "https://cdn.example.net/video.mp4?hd=1",
        ]
    );

    let shortcut = "[InternetShortcut]\r\nURL=https://shortcut.example.com/installer.msi\r\n";
    assert_eq!(
        extract_urls_from_text(shortcut),
        vec!["https://shortcut.example.com/installer.msi"]
    );
}
