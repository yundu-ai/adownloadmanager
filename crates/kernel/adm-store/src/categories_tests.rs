use super::*;
use crate::TaskStore;

#[test]
fn seeds_defaults_and_supports_crud_and_matching() {
    let store = TaskStore::open_in_memory().unwrap();
    let cats = store.list_categories().unwrap();
    assert_eq!(cats.len(), 6);
    assert_eq!(cats[0].id, "video");
    assert_eq!(cats.last().unwrap().id, "general");

    let matched = match_category(&cats, "https://example.org/movie.MKV", "movie.MKV", "file")
        .unwrap();
    assert_eq!(matched.name, "Video");

    let media = match_category(&cats, "https://example.org/live.m3u8", "stream.bin", "media")
        .unwrap();
    assert_eq!(media.name, "Video");

    let fallback = match_category(&cats, "https://example.org/unknown.xyz", "unknown.xyz", "file")
        .unwrap();
    assert_eq!(fallback.name, "General");

    store
        .upsert_category(&CategoryRule {
            id: "iso".into(),
            name: "ISO".into(),
            extensions: vec![".ISO".into(), "img".into(), "iso".into()],
            domain_patterns: vec!["*.Ubuntu.com.".into(), "*.ubuntu.com".into(), " ".into()],
            save_dir: "Images".into(),
            sort_order: 5,
        })
        .unwrap();
    let cats2 = store.list_categories().unwrap();
    assert_eq!(cats2[0].id, "iso");
    assert_eq!(cats2[0].extensions, vec!["iso", "img"]);
    assert_eq!(cats2[0].domain_patterns, vec!["*.ubuntu.com"]);

    let iso_match = match_category(
        &cats2,
        "https://releases.ubuntu.com/24.04/ubuntu.iso",
        "ubuntu.iso",
        "file",
    )
    .unwrap();
    assert_eq!(iso_match.id, "iso");
    assert_eq!(
        resolve_category_dir(Path::new("/dl"), Some(iso_match), "General"),
        PathBuf::from("/dl").join("Images")
    );

    assert!(store.delete_category("iso").unwrap());
    assert!(!store.delete_category("iso").unwrap());
}

#[test]
fn domain_only_category_takes_precedence_over_pure_extension_and_media_fallback() {
    let mut cats = default_categories();
    // Higher sort_order (500) than Video (10) and Compressed (30), yet domain tier MUST win.
    cats.push(CategoryRule {
        id: "youtube".into(),
        name: "YouTube".into(),
        extensions: vec![],
        domain_patterns: vec!["*.googlevideo.com".into()],
        save_dir: "YouTube".into(),
        sort_order: 500,
    });

    let mp4 = match_category(
        &cats,
        "https://rr1---sn-a5mlrn7z.googlevideo.com/videoplayback.mp4",
        "videoplayback.mp4",
        "file",
    )
    .unwrap();
    assert_eq!(mp4.id, "youtube");

    let media_stream = match_category(
        &cats,
        "https://rr2.googlevideo.com/hls/master.m3u8",
        "clip.mp4",
        "media",
    )
    .unwrap();
    assert_eq!(media_stream.id, "youtube");

    let zip_on_yt = match_category(
        &cats,
        "https://cdn.sub.googlevideo.com/bundle.zip",
        "bundle.zip",
        "file",
    )
    .unwrap();
    assert_eq!(zip_on_yt.id, "youtube");

    // Non-matching host falls back normally to Video / Compressed.
    let other_mp4 = match_category(
        &cats,
        "https://googlevideo.com/bare.mp4",
        "bare.mp4",
        "file",
    )
    .unwrap();
    assert_eq!(other_mp4.id, "video");

    let fake_suffix = match_category(
        &cats,
        "https://evilgooglevideo.com/video.mp4",
        "video.mp4",
        "file",
    )
    .unwrap();
    assert_eq!(fake_suffix.id, "video");
}

#[test]
fn domain_plus_extensions_category_requires_both_and_does_not_leak_to_other_hosts() {
    let mut cats = default_categories();
    cats.push(CategoryRule {
        id: "github_archives".into(),
        name: "GitHub Archives".into(),
        extensions: vec!["zip".into(), "tar".into()],
        domain_patterns: vec!["objects.githubusercontent.com".into(), "*.github.com".into()],
        save_dir: "GitHubZips".into(),
        sort_order: 200,
    });

    // Host matches AND extension matches -> domain-qualified category wins over Compressed.
    let hit = match_category(
        &cats,
        "https://objects.githubusercontent.com/releases/app.zip",
        "app.zip",
        "file",
    )
    .unwrap();
    assert_eq!(hit.id, "github_archives");

    // Host matches via subdomain wildcard AND extension matches.
    let hit_sub = match_category(
        &cats,
        "https://codeload.github.com/org/repo/source.tar",
        "source.tar",
        "file",
    )
    .unwrap();
    assert_eq!(hit_sub.id, "github_archives");

    // Host matches BUT extension does NOT match -> falls back to Documents.
    let wrong_ext = match_category(
        &cats,
        "https://objects.githubusercontent.com/docs/manual.pdf",
        "manual.pdf",
        "file",
    )
    .unwrap();
    assert_eq!(wrong_ext.id, "documents");

    // Extension matches BUT host does NOT match -> MUST NOT match domain-qualified rule; falls back to Compressed.
    let wrong_host = match_category(
        &cats,
        "https://cdn.example.net/releases/app.zip",
        "app.zip",
        "file",
    )
    .unwrap();
    assert_eq!(wrong_host.id, "compressed");
}

#[test]
fn sort_order_ascending_breaks_ties_within_same_priority_tier() {
    // Deliberately unsorted slice to verify sort_order is respected independently of input order.
    let cats = vec![
        CategoryRule {
            id: "dom_late".into(),
            name: "Late Domain".into(),
            extensions: vec![],
            domain_patterns: vec!["*".into()],
            save_dir: "Late".into(),
            sort_order: 50,
        },
        CategoryRule {
            id: "dom_early".into(),
            name: "Early Domain".into(),
            extensions: vec![],
            domain_patterns: vec!["*.cdn.example.com".into()],
            save_dir: "Early".into(),
            sort_order: 10,
        },
        CategoryRule {
            id: "ext_late".into(),
            name: "Late Ext".into(),
            extensions: vec!["bin".into()],
            domain_patterns: vec![],
            save_dir: "LateExt".into(),
            sort_order: 40,
        },
        CategoryRule {
            id: "ext_early".into(),
            name: "Early Ext".into(),
            extensions: vec!["bin".into()],
            domain_patterns: vec![],
            save_dir: "EarlyExt".into(),
            sort_order: 5,
        },
    ];

    let dom = match_category(&cats, "https://a.cdn.example.com/file.bin", "file.bin", "file")
        .unwrap();
    assert_eq!(dom.id, "dom_early");

    let wild = match_category(&cats, "https://other.org/file.bin", "file.bin", "file").unwrap();
    assert_eq!(wild.id, "dom_late");

    // Empty URL -> no host -> falls through to pure extension tier ordered by sort_order ASC.
    let ext = match_category(&cats, "", "file.bin", "file").unwrap();
    assert_eq!(ext.id, "ext_early");
}

#[test]
fn matches_exact_ip_and_port_urls_and_persists_domain_patterns_roundtrip() {
    let store = TaskStore::open_in_memory().unwrap();
    store
        .upsert_category(&CategoryRule {
            id: "local_mirror".into(),
            name: "Local Mirror".into(),
            extensions: vec![],
            domain_patterns: vec!["127.0.0.1".into()],
            save_dir: "LocalMirror".into(),
            sort_order: 90,
        })
        .unwrap();

    let cats = store.list_categories().unwrap();
    let local = match_category(&cats, "http://127.0.0.1:8080/archive.zip", "archive.zip", "file")
        .unwrap();
    assert_eq!(local.id, "local_mirror");
}
