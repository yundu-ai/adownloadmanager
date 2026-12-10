use super::*;
use adm_ipc::GrabberDomainScope;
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
fn html_and_css_extraction_handles_base_media_scripts_and_ignores_non_http() {
    let page = Url::parse("https://site.test/blog/index.html").unwrap();
    let html = r#"
        <!-- <a href="/commented.html">ignored</a> -->
        <base href="https://site.test/assets/">
        <a href="post.html#sec">Post</a>
        <a href="javascript:void(0)">JS</a>
        <a href="mailto:a@b.com">Mail</a>
        <img src="img/pic.webp">
        <video src="vid/demo.mp4"></video>
        <audio src="aud/song.mp3"></audio>
        <script src="js/app.js"></script>
        <link rel="stylesheet" href="css/main.css">
        <div style="background-image: url('img/inline.png')"></div>
    "#;
    let links = extract_html_links(html, &page);
    let urls: Vec<String> = links.iter().map(|l| l.url.to_string()).collect();
    assert!(urls.contains(&"https://site.test/assets/post.html".into()));
    assert!(urls.contains(&"https://site.test/assets/img/pic.webp".into()));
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
