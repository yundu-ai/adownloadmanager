use super::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use url::Url;

#[test]
fn relative_path_between_handles_same_nested_and_parent_directories() {
    assert_eq!(
        relative_path_between(Path::new("index.html"), Path::new("images/logo.png")),
        "images/logo.png"
    );
    assert_eq!(
        relative_path_between(Path::new("docs/page1.html"), Path::new("images/logo.png")),
        "../images/logo.png"
    );
    assert_eq!(
        relative_path_between(Path::new("docs/sub/page2.html"), Path::new("index.html")),
        "../../index.html"
    );
    assert_eq!(
        relative_path_between(Path::new("styles/site.css"), Path::new("styles/extra.css")),
        "extra.css"
    );
    assert_eq!(
        relative_path_between(
            Path::new("/tmp/mirror/docs/p1.html"),
            Path::new("/tmp/mirror/assets/img/hero.webp")
        ),
        "../assets/img/hero.webp"
    );
}

#[test]
fn rewrite_html_links_converts_downloaded_to_relative_and_missing_to_absolute() {
    let page_url = Url::parse("https://site.test/docs/page1.html").unwrap();
    let local_page = Path::new("/mirror/docs/page1.html");
    let map = HashMap::from([
        (
            "https://site.test/index.html".into(),
            PathBuf::from("/mirror/index.html"),
        ),
        (
            "https://site.test/styles/site.css".into(),
            PathBuf::from("/mirror/styles/site.css"),
        ),
        (
            "https://site.test/images/logo.png".into(),
            PathBuf::from("/mirror/images/logo.png"),
        ),
        (
            "https://site.test/images/logo@2x.png".into(),
            PathBuf::from("/mirror/images/logo@2x.png"),
        ),
        (
            "https://site.test/media/poster.jpg".into(),
            PathBuf::from("/mirror/media/poster.jpg"),
        ),
        (
            "https://site.test/images/inline-bg.png".into(),
            PathBuf::from("/mirror/images/inline-bg.png"),
        ),
    ]);

    let html = concat!(
        "<!doctype html><html><head>",
        "<link rel=\"stylesheet\" href=\"/styles/site.css\">",
        "<style>.hero{background:url('/images/inline-bg.png')}</style>",
        "</head><body>",
        "<!-- <a href=\"/styles/site.css\">comment untouched</a> -->",
        "<a href=\"/index.html#top\">Home</a>",
        "<a href=\"/ungrabbed/about.html#team\">About</a>",
        "<a href=\"#local-anchor\">Anchor</a>",
        "<a href=\"mailto:hi@site.test\">Mail</a>",
        "<img src=\"/images/logo.png\" srcset=\"/images/logo.png 1x, /images/logo@2x.png 2x, /images/missing.png 3x\">",
        "<video poster=\"../media/poster.jpg\" src=\"/media/not-downloaded.mp4\"></video>",
        "<div style=\"background-image:url('../images/logo.png')\"></div>",
        "<script>const x = \"<a href='/index.html'>\";</script>",
        "</body></html>"
    );

    let out = rewrite_html_links(html, &page_url, local_page, &map);
    assert!(out.contains("href=\"../styles/site.css\""), "out={out}");
    assert!(out.contains("url('../images/inline-bg.png')"), "out={out}");
    assert!(
        out.contains("<!-- <a href=\"/styles/site.css\">comment untouched</a> -->"),
        "comments must remain untouched: {out}"
    );
    assert!(out.contains("href=\"../index.html#top\""), "fragment must be preserved: {out}");
    assert!(
        out.contains("href=\"https://site.test/ungrabbed/about.html#team\""),
        "undownloaded relative link must become absolute URL: {out}"
    );
    assert!(out.contains("href=\"#local-anchor\""), "pure anchor untouched: {out}");
    assert!(out.contains("href=\"mailto:hi@site.test\""), "mailto untouched: {out}");
    assert!(out.contains("src=\"../images/logo.png\""), "img src rewritten: {out}");
    assert!(
        out.contains("srcset=\"../images/logo.png 1x, ../images/logo@2x.png 2x, https://site.test/images/missing.png 3x\""),
        "srcset rewritten: {out}"
    );
    assert!(
        out.contains("poster=\"../media/poster.jpg\""),
        "video poster rewritten: {out}"
    );
    assert!(
        out.contains("src=\"https://site.test/media/not-downloaded.mp4\""),
        "undownloaded video src becomes absolute: {out}"
    );
    assert!(
        out.contains("background-image:url('../images/logo.png')"),
        "inline style rewritten: {out}"
    );
    assert!(
        out.contains("const x = \"<a href='/index.html'>\";"),
        "script body untouched: {out}"
    );
}

#[test]
fn rewrite_css_links_handles_url_at_import_comments_and_missing_targets() {
    let css_url = Url::parse("https://site.test/styles/theme/main.css").unwrap();
    let local_css = Path::new("/mirror/styles/theme/main.css");
    let map = HashMap::from([
        (
            "https://site.test/styles/theme/extra.css".into(),
            PathBuf::from("/mirror/styles/theme/extra.css"),
        ),
        (
            "https://site.test/images/bg.png".into(),
            PathBuf::from("/mirror/images/bg.png"),
        ),
        (
            "https://site.test/fonts/app.woff2".into(),
            PathBuf::from("/mirror/fonts/app.woff2"),
        ),
    ]);

    let css = concat!(
        "/* url('/images/bg.png') */\n",
        "@import \"extra.css\";\n",
        "@import '/styles/missing.css';\n",
        "body { background: url('/images/bg.png'); }\n",
        "@font-face { src: url(../../fonts/app.woff2#iefix); }\n",
        ".missing { background: url('/images/not-here.png'); }\n",
        ".inline { background: url('data:image/svg+xml;base64,AAA'); }\n"
    );

    let out = rewrite_css_links(css, &css_url, local_css, &map);
    assert!(out.contains("/* url('/images/bg.png') */"), "comment untouched: {out}");
    assert!(out.contains("@import \"extra.css\";"), "downloaded import relative: {out}");
    assert!(
        out.contains("@import 'https://site.test/styles/missing.css';"),
        "missing import absolute: {out}"
    );
    assert!(
        out.contains("url('../../images/bg.png')"),
        "downloaded bg relative: {out}"
    );
    assert!(
        out.contains("url(../../fonts/app.woff2#iefix)"),
        "unquoted url with fragment preserved: {out}"
    );
    assert!(
        out.contains("url('https://site.test/images/not-here.png')"),
        "missing asset absolute: {out}"
    );
    assert!(
        out.contains("url('data:image/svg+xml;base64,AAA')"),
        "data URI untouched: {out}"
    );
}
