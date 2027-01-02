use super::native_ops::*;
use std::path::Path;

#[test]
fn extracts_urls_from_uri_list_html_anchors_and_plain_text() {
    let uri_list = "\
# Browser bookmark drop\r\n\
https://cdn.example.com/app-v1.zip\r\n\
ftp://files.example.org/pub/manual.pdf\r\n\
mailto:ignored@example.com\r\n\
https://cdn.example.com/app-v1.zip\r\n";
    assert_eq!(
        extract_urls_from_drop_text(uri_list),
        vec![
            "https://cdn.example.com/app-v1.zip".to_string(),
            "ftp://files.example.org/pub/manual.pdf".to_string(),
        ]
    );

    let html = r#"<div class="dl"><a href="https://dl.example.com/get?id=1&amp;sig=abc">Download</a> <img src='http://img.example.com/pic.png'></div>"#;
    assert_eq!(
        extract_urls_from_drop_text(html),
        vec![
            "https://dl.example.com/get?id=1&sig=abc".to_string(),
            "http://img.example.com/pic.png".to_string(),
        ]
    );

    let parts = extract_urls_from_drop_parts(
        Some("https://a.example.com/one.iso\n"),
        Some(r#"<a href="https://b.example.com/two.zip?x=1&amp;y=2">Two</a>"#),
        Some("Also check https://a.example.com/one.iso and https://c.example.com/three.tar.gz!"),
    );
    assert_eq!(
        parts,
        vec![
            "https://a.example.com/one.iso".to_string(),
            "https://b.example.com/two.zip?x=1&y=2".to_string(),
            "https://c.example.com/three.tar.gz".to_string(),
        ]
    );
}

#[test]
fn extracts_urls_from_windows_url_mac_webloc_xml_binary_plist_and_txt_files() {
    let dir = std::env::temp_dir().join(format!("adm_native_ops_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();

    // 1. Windows .url shortcut
    let win_url = dir.join("release.url");
    std::fs::write(
        &win_url,
        "[InternetShortcut]\r\nURL=https://releases.example.com/v2.0/setup.exe\r\nIconIndex=0\r\n",
    )
    .unwrap();
    assert_eq!(
        extract_urls_from_link_file(&win_url).unwrap(),
        vec!["https://releases.example.com/v2.0/setup.exe".to_string()]
    );

    // 2. macOS .webloc XML plist
    let xml_webloc = dir.join("mac_xml.webloc");
    std::fs::write(
        &xml_webloc,
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>URL</key>
    <string>https://downloads.example.com/archive.dmg?token=a&amp;v=3</string>
</dict>
</plist>"#,
    )
    .unwrap();
    assert_eq!(
        extract_urls_from_link_file(&xml_webloc).unwrap(),
        vec!["https://downloads.example.com/archive.dmg?token=a&v=3".to_string()]
    );

    // 3. macOS .webloc binary plist (`bplist00...`)
    let bin_webloc = dir.join("mac_bin.webloc");
    let mut bplist_bytes = b"bplist00\xd1\x01\x02SURL\x5f\x10\x27".to_vec();
    bplist_bytes.extend_from_slice(b"https://mirror.example.net/pkg/tool.pkg");
    bplist_bytes.extend_from_slice(&[0x00, 0x08, 0x0b, 0x0f, 0x00, 0x00, 0x00, 0x00]);
    std::fs::write(&bin_webloc, &bplist_bytes).unwrap();
    assert_eq!(
        extract_urls_from_link_file(&bin_webloc).unwrap(),
        vec!["https://mirror.example.net/pkg/tool.pkg".to_string()]
    );

    // 4. Plain .txt list with comments and mixed prose
    let txt_file = dir.join("batch.txt");
    std::fs::write(
        &txt_file,
        "# Batch links\nhttps://a.example.org/file1.zip\nVisit https://b.example.org/file2.mp4 now\n",
    )
    .unwrap();
    assert_eq!(
        extract_urls_from_link_file(&txt_file).unwrap(),
        vec![
            "https://a.example.org/file1.zip".to_string(),
            "https://b.example.org/file2.mp4".to_string(),
        ]
    );

    // 5. Large file > 256 KiB is capped safely without reading tail past limit
    let oversized = dir.join("oversized.txt");
    let mut big = String::from("https://head.example.com/first.zip\n");
    big.push_str(&"x".repeat(MAX_LINK_FILE_BYTES + 1024));
    big.push_str("\nhttps://tail.example.com/ignored.zip\n");
    std::fs::write(&oversized, &big).unwrap();
    let capped = extract_urls_from_link_file(&oversized).unwrap();
    assert_eq!(
        capped,
        vec!["https://head.example.com/first.zip".to_string()]
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn builds_download_url_and_file_uri_drag_payloads_for_unix_and_windows_paths() {
    let unix = file_drag_payload(Path::new("/Users/alice/Downloads/my video (1).mp4"));
    assert_eq!(unix.mime, "video/mp4");
    assert_eq!(unix.filename, "my video (1).mp4");
    assert_eq!(
        unix.file_uri,
        "file:///Users/alice/Downloads/my%20video%20(1).mp4"
    );
    assert_eq!(
        unix.download_url,
        "video/mp4:my video (1).mp4:file:///Users/alice/Downloads/my%20video%20(1).mp4"
    );

    let win = build_local_file_uri(r"C:\Users\Bob\Downloads\archive #1.zip");
    assert_eq!(win, "file:///C:/Users/Bob/Downloads/archive%20%231.zip");

    let zip_payload = file_drag_payload(Path::new("/tmp/release.zip"));
    assert_eq!(zip_payload.mime, "application/zip");
    assert!(
        zip_payload
            .download_url
            .starts_with("application/zip:release.zip:file:///tmp/release.zip")
    );
}

#[test]
fn open_file_with_system_rejects_missing_or_empty_path() {
    let err = open_file_with_system(Path::new("")).unwrap_err();
    assert!(!err.is_empty());
    let missing = std::env::temp_dir().join(format!("adm_missing_{}.bin", uuid::Uuid::new_v4()));
    let err2 = open_file_with_system(&missing).unwrap_err();
    assert!(!err2.is_empty());
}
