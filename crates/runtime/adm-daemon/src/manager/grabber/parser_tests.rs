use super::*;
use crate::manager::grabber::filters::{
    dedup_resources_by_name_and_size, is_link_allowed, is_within_start_directory,
    resource_matches_filters, should_dedup_duplicates, start_directory_prefix, wildcard_match,
};
use adm_ipc::{
    GrabberDomainScope, GrabberLayoutMode, GrabberProjectConfigDto, GrabberResourceDto,
};
use url::Url;

#[test]
fn domain_scope_handles_same_host_subdomains_and_external_resources() {
    let start = Url::parse("https://example.com/start/").unwrap();
    let same = Url::parse("https://example.com/a.png").unwrap();
    let sub = Url::parse("https://cdn.example.com/a.png").unwrap();
    let lookalike = Url::parse("https://evil-example.com/a.png").unwrap();
    let ext = Url::parse("https://other.org/a.png").unwrap();

    assert!(is_within_domain_scope(&same, &start, GrabberDomainScope::SameHost, true));
    assert!(!is_within_domain_scope(&sub, &start, GrabberDomainScope::SameHost, false));

    assert!(is_within_domain_scope(&sub, &start, GrabberDomainScope::IncludeSubdomains, true));
    assert!(!is_within_domain_scope(&lookalike, &start, GrabberDomainScope::IncludeSubdomains, false));
    assert!(!is_within_domain_scope(&ext, &start, GrabberDomainScope::IncludeSubdomains, false));

    // AllowExternalResources allows external asset downloads but blocks recursive page crawling on external hosts.
    assert!(is_within_domain_scope(&ext, &start, GrabberDomainScope::AllowExternalResources, false));
    assert!(!is_within_domain_scope(&ext, &start, GrabberDomainScope::AllowExternalResources, true));
    assert!(is_within_domain_scope(&sub, &start, GrabberDomainScope::AllowExternalResources, true));
}

#[test]
fn html_and_css_extraction_handles_base_media_poster_srcset_and_ignores_non_http() {
    let page = Url::parse("https://site.test/blog/index.html").unwrap();
    let html = r#"
        <!-- <a href="/commented.html">ignored</a> -->
        <base href="https://site.test/assets/">
        <a href="post.html#sec">Post</a>
        <a href="javascript:void(0)">JS</a>
        <a href="mailto:a@b.com">Mail</a>
        <img src="img/pic.webp" srcset="img/pic-1x.webp 1x, img/pic-2x.webp 2x">
        <video src="vid/demo.mp4" poster="img/poster.jpg"></video>
        <audio src="aud/song.mp3"></audio>
        <script src="js/app.js"></script>
        <link rel="stylesheet" href="css/main.css">
        <div style="background-image: url('img/inline.png')"></div>
    "#;
    let links = extract_html_links(html, &page);
    let urls: Vec<String> = links.iter().map(|l| l.url.to_string()).collect();
    assert!(urls.contains(&"https://site.test/assets/post.html".into()));
    assert!(urls.contains(&"https://site.test/assets/img/pic.webp".into()));
    assert!(urls.contains(&"https://site.test/assets/img/pic-1x.webp".into()));
    assert!(urls.contains(&"https://site.test/assets/img/pic-2x.webp".into()));
    assert!(urls.contains(&"https://site.test/assets/img/poster.jpg".into()));
    assert!(urls.contains(&"https://site.test/assets/vid/demo.mp4".into()));
    assert!(urls.contains(&"https://site.test/assets/aud/song.mp3".into()));
    assert!(urls.contains(&"https://site.test/assets/js/app.js".into()));
    assert!(urls.contains(&"https://site.test/assets/css/main.css".into()));
    assert!(urls.contains(&"https://site.test/assets/img/inline.png".into()));
    assert!(!urls.iter().any(|u| u.contains("commented")));
}

#[test]
fn safe_relative_path_prevents_traversal_and_isolates_external_hosts() {
    let start = Url::parse("https://site.test/").unwrap();
    let nested = Url::parse("https://site.test/a/b/../c/file.pdf").unwrap();
    let (rel, fname) = safe_relative_path_and_filename(&nested, &start, false);
    assert_eq!(rel, "a/c/file.pdf");
    assert_eq!(fname, "file.pdf");

    let ext_root = Url::parse("https://cdn.other.org/").unwrap();
    let (ext_rel, ext_fname) = safe_relative_path_and_filename(&ext_root, &start, true);
    assert_eq!(ext_rel, "cdn.other.org/index.html");
    assert_eq!(ext_fname, "index.html");
}

#[test]
fn wildcard_matching_supports_case_insensitive_star_patterns() {
    assert!(wildcard_match("image*.jpg", "Image_042.JPG"));
    assert!(wildcard_match("*.example.com", "cdn.example.com"));
    assert!(!wildcard_match("*.example.com", "example.com"));
    assert!(wildcard_match("*cdn*", "my-cdn.other.org"));
    assert!(wildcard_match("*/private/*", "/site/private/secret.pdf"));
    assert!(!wildcard_match("*/private/*", "/site/public/guide.pdf"));
    assert!(wildcard_match("**a**b**", "xxAyyBzz"));
    assert!(!wildcard_match("photo-*.png", "photo_1.png"));
}

#[test]
fn forbid_parent_directory_blocks_parent_and_sibling_paths_on_same_host() {
    let start = Url::parse("https://site.test/docs/v2/index.html").unwrap();
    assert_eq!(start_directory_prefix(&start), "/docs/v2/");

    assert!(is_within_start_directory(
        &Url::parse("https://site.test/docs/v2/guide.pdf").unwrap(),
        &start
    ));
    assert!(is_within_start_directory(
        &Url::parse("https://site.test/docs/v2/sub/page.html").unwrap(),
        &start
    ));
    assert!(!is_within_start_directory(
        &Url::parse("https://site.test/docs/index.html").unwrap(),
        &start
    ));
    assert!(!is_within_start_directory(
        &Url::parse("https://site.test/docs/v2_other/file.png").unwrap(),
        &start
    ));
    assert!(!is_within_start_directory(
        &Url::parse("https://site.test/images/logo.png").unwrap(),
        &start
    ));
    // External host is governed by domain scope / external_max_depth, not start_directory_prefix.
    assert!(is_within_start_directory(
        &Url::parse("https://cdn.other.org/a.png").unwrap(),
        &start
    ));
}

#[test]
fn advanced_filters_apply_domain_path_ext_filename_and_duplicate_hiding_rules() {
    let start = Url::parse("https://site.test/gallery/index.html").unwrap();
    let cfg = GrabberProjectConfigDto {
        start_url: start.to_string(),
        forbid_parent_directory: true,
        external_max_depth: 1,
        domain_scope: GrabberDomainScope::AllowExternalResources,
        include_domain_patterns: vec!["site.test".into(), "*.cdn.org".into()],
        exclude_domain_patterns: vec!["ads.cdn.org".into()],
        include_path_patterns: vec!["/gallery/*".into(), "/media/*".into()],
        exclude_path_patterns: vec!["*/thumb/*".into()],
        exclude_extensions: vec!["gif".into()],
        filename_patterns: vec!["image*.jpg".into(), "photo*.png".into()],
        hide_duplicate_files: true,
        layout_mode: GrabberLayoutMode::FlatDirectory,
        ..Default::default()
    };

    let make_res = |url: &str, rel: &str, name: &str, sz: Option<u64>| GrabberResourceDto {
        url: url.into(),
        relative_path: rel.into(),
        filename: name.into(),
        resource_kind: "image".into(),
        mime: Some("image/jpeg".into()),
        size_bytes: sz,
        depth: 1,
    };

    let ok_url = Url::parse("https://site.test/gallery/image01.jpg").unwrap();
    let ok_res = make_res(ok_url.as_str(), "gallery/image01.jpg", "image01.jpg", Some(2048));
    assert!(is_link_allowed(&ok_url, &start, &cfg, false));
    assert!(resource_matches_filters(&ok_res, &ok_url, &start, &cfg));

    let blocked_ads = Url::parse("https://ads.cdn.org/media/image02.jpg").unwrap();
    assert!(!is_link_allowed(&blocked_ads, &start, &cfg, false));

    let blocked_thumb = Url::parse("https://site.test/gallery/thumb/image03.jpg").unwrap();
    assert!(!is_link_allowed(&blocked_thumb, &start, &cfg, false));

    let excluded_gif = Url::parse("https://site.test/gallery/image04.gif").unwrap();
    let gif_res = make_res(excluded_gif.as_str(), "gallery/image04.gif", "image04.gif", Some(500));
    assert!(!resource_matches_filters(&gif_res, &excluded_gif, &start, &cfg));

    let wrong_name = Url::parse("https://site.test/gallery/banner.jpg").unwrap();
    let banner_res = make_res(wrong_name.as_str(), "gallery/banner.jpg", "banner.jpg", Some(500));
    assert!(!resource_matches_filters(&banner_res, &wrong_name, &start, &cfg));

    // Duplicate hiding in FlatDirectory removes identical (filename.to_lowercase(), size_bytes).
    assert!(should_dedup_duplicates(&cfg));
    let list = vec![
        make_res("https://site.test/a/Photo.PNG", "a/Photo.PNG", "Photo.PNG", Some(1024)),
        make_res("https://site.test/b/photo.png", "b/photo.png", "photo.png", Some(1024)),
        make_res("https://site.test/c/photo.png", "c/photo.png", "photo.png", Some(2048)),
        make_res("https://site.test/d/photo.png", "d/photo.png", "photo.png", None),
    ];
    let deduped = dedup_resources_by_name_and_size(list.clone(), &cfg);
    assert_eq!(deduped.len(), 3);
    assert!(!deduped.iter().any(|r| r.url == "https://site.test/b/photo.png"));

    // Duplicate hiding is automatically disabled in MirrorDirectory mode!
    let mut mirror_cfg = cfg.clone();
    mirror_cfg.layout_mode = GrabberLayoutMode::MirrorDirectory;
    assert!(!should_dedup_duplicates(&mirror_cfg));
    let kept_all = dedup_resources_by_name_and_size(list, &mirror_cfg);
    assert_eq!(kept_all.len(), 4);
}
