use super::grabber::*;
use crate::i18n::Language;
use adm_ipc::QueueScheduleDto;
use adm_ipc::{GrabberDomainScope, GrabberLayoutMode, GrabberProjectConfigDto, GrabberResourceDto};
use std::collections::HashSet;

fn res(
    url: &str,
    rel: &str,
    name: &str,
    kind: &str,
    mime: Option<&str>,
    size: Option<u64>,
    depth: u8,
) -> GrabberResourceDto {
    GrabberResourceDto {
        url: url.into(),
        relative_path: rel.into(),
        filename: name.into(),
        resource_kind: kind.into(),
        mime: mime.map(String::from),
        size_bytes: size,
        depth,
    }
}

#[test]
fn builds_nested_directory_tree_and_evaluates_tristate_folder_selection() {
    let items = vec![
        res(
            "https://ex.org/index.html",
            "index.html",
            "index.html",
            "page",
            Some("text/html"),
            Some(2048),
            0,
        ),
        res(
            "https://ex.org/assets/img/hero.png",
            "assets/img/hero.png",
            "hero.png",
            "image",
            Some("image/png"),
            Some(50_000),
            1,
        ),
        res(
            "https://ex.org/assets/img/logo.svg",
            "assets/img/logo.svg",
            "logo.svg",
            "image",
            Some("image/svg+xml"),
            Some(4_000),
            1,
        ),
        res(
            "https://ex.org/assets/css/site.css",
            "assets/css/site.css",
            "site.css",
            "style",
            Some("text/css"),
            Some(12_000),
            1,
        ),
    ];

    let tree = build_directory_tree(&items);
    assert_eq!(tree.files.len(), 1);
    assert_eq!(tree.files[0].filename, "index.html");

    let assets = tree.subfolders.get("assets").expect("assets folder");
    let img = assets.subfolders.get("img").expect("assets/img folder");
    assert_eq!(img.path, "assets/img");
    assert_eq!(img.files.len(), 2);

    let mut selected = HashSet::new();
    assert_eq!(
        folder_check_state(assets, &selected),
        FolderCheckState::Unchecked
    );

    // Select one image -> img & assets become Partial
    selected.insert("https://ex.org/assets/img/hero.png".into());
    assert_eq!(
        folder_check_state(img, &selected),
        FolderCheckState::Partial
    );
    assert_eq!(
        folder_check_state(assets, &selected),
        FolderCheckState::Partial
    );

    // Toggling Partial img folder selects all files in img
    toggle_folder_selection(img, &mut selected);
    assert_eq!(
        folder_check_state(img, &selected),
        FolderCheckState::Checked
    );
    assert_eq!(
        folder_check_state(assets, &selected),
        FolderCheckState::Partial
    );

    // Toggling Checked img folder deselects all files in img
    toggle_folder_selection(img, &mut selected);
    assert_eq!(
        folder_check_state(img, &selected),
        FolderCheckState::Unchecked
    );

    // Toggling Unchecked assets folder selects all 3 files inside assets/**
    toggle_folder_selection(assets, &mut selected);
    assert_eq!(
        folder_check_state(assets, &selected),
        FolderCheckState::Checked
    );
    assert_eq!(selected.len(), 3);
}

#[test]
fn filters_by_kind_chips_search_query_and_sorts_flat_table() {
    let items = vec![
        res(
            "https://ex.org/a.png",
            "img/a.png",
            "a.png",
            "image",
            Some("image/png"),
            Some(500),
            1,
        ),
        res(
            "https://ex.org/v.mp4",
            "vid/v.mp4",
            "v.mp4",
            "media",
            Some("video/mp4"),
            Some(9000),
            2,
        ),
        res(
            "https://ex.org/guide.pdf",
            "docs/guide.pdf",
            "guide.pdf",
            "document",
            Some("application/pdf"),
            Some(3000),
            1,
        ),
        res(
            "https://ex.org/app.js",
            "js/app.js",
            "app.js",
            "script",
            Some("application/javascript"),
            Some(1200),
            0,
        ),
        res(
            "https://ex.org/index.html",
            "index.html",
            "index.html",
            "page",
            Some("text/html"),
            Some(800),
            0,
        ),
    ];

    assert_eq!(
        filter_resources(&items, GrabberKindFilter::All, "").len(),
        5
    );
    assert_eq!(
        filter_resources(&items, GrabberKindFilter::Images, "").len(),
        1
    );
    assert_eq!(
        filter_resources(&items, GrabberKindFilter::Media, "").len(),
        1
    );
    assert_eq!(
        filter_resources(&items, GrabberKindFilter::Documents, "").len(),
        1
    );
    assert_eq!(
        filter_resources(&items, GrabberKindFilter::Web, "").len(),
        2
    );

    let search_hits = filter_resources(&items, GrabberKindFilter::All, "pdf");
    assert_eq!(search_hits.len(), 1);
    assert_eq!(search_hits[0].filename, "guide.pdf");

    let mut sorted = items.clone();
    sort_resources(&mut sorted, FlatSortColumn::Size, false);
    assert_eq!(sorted[0].filename, "v.mp4");
    assert_eq!(sorted[4].filename, "a.png");

    assert!(is_image_resource(&items[0]));
    assert!(!is_image_resource(&items[1]));
}

#[test]
fn disables_dedup_in_mirror_directory_and_applies_or_sanitizes_templates() {
    assert!(is_dedup_disabled(GrabberLayoutMode::MirrorDirectory));
    assert!(!is_dedup_disabled(GrabberLayoutMode::FlatDirectory));
    assert!(!is_dedup_disabled(GrabberLayoutMode::ByCategory));

    let builtins = effective_grabber_templates(&[]);
    assert_eq!(builtins.len(), 4);
    assert!(builtins.iter().all(|t| t.is_builtin));

    let mirror_tpl = builtins
        .iter()
        .find(|t| t.template_id == "preset-offline-mirror")
        .expect("offline mirror preset");
    assert_eq!(
        localize_template_name(mirror_tpl, Language::En),
        "Offline Site Mirror"
    );
    assert_eq!(
        localize_template_name(mirror_tpl, Language::ZhCn),
        "离线整站镜像"
    );

    let mut draft = GrabberProjectConfigDto::default();
    draft.project_id = "grab_keep".into();
    draft.name = "My Site".into();
    draft.start_url = "https://docs.example.org/".into();
    draft.target_dir = "/tmp/site".into();
    draft.cookie_header = Some("session=secret".into());
    draft.domain_scope = GrabberDomainScope::SameHost;
    draft.hide_duplicate_files = true;

    let applied = apply_template_to_draft(&draft, mirror_tpl).expect("apply mirror preset");
    assert_eq!(applied.project_id, "grab_keep");
    assert_eq!(applied.name, "My Site");
    assert_eq!(applied.start_url, "https://docs.example.org/");
    assert_eq!(applied.target_dir, "/tmp/site");
    assert_eq!(applied.cookie_header.as_deref(), Some("session=secret"));
    assert_eq!(applied.layout_mode, GrabberLayoutMode::MirrorDirectory);
    assert!(applied.rewrite_links_for_offline);
    assert!(!applied.hide_duplicate_files);

    // Saving a template strips project_id, start_url, and secret cookie_header
    let tpl_json = template_config_json_from_draft(&applied).expect("serialize template");
    let parsed: GrabberProjectConfigDto = serde_json::from_str(&tpl_json).expect("valid json");
    assert!(parsed.project_id.is_empty());
    assert!(parsed.start_url.is_empty());
    assert!(parsed.cookie_header.is_none());
    assert_eq!(parsed.layout_mode, GrabberLayoutMode::MirrorDirectory);
}

#[test]
fn parses_pattern_lists_sizes_and_schedule_activity() {
    assert_eq!(
        parse_pattern_list("jpg, png ; webp\n*.svg"),
        vec!["jpg", "png", "webp", "*.svg"]
    );
    assert_eq!(format_pattern_list(&["a".into(), "b".into()]), "a, b");
    // Trailing comma / space / newline must NOT trigger buffer overwrite while typing
    assert!(!should_sync_pattern_buffer("jpg, ", &["jpg".into()]));
    assert!(!should_sync_pattern_buffer(
        "jpg, png, ",
        &["jpg".into(), "png".into()]
    ));
    assert!(!should_sync_pattern_buffer(
        "*.example.org\n",
        &["*.example.org".into()]
    ));
    // External change (e.g. applying template) DOES trigger sync
    assert!(should_sync_pattern_buffer(
        "jpg, ",
        &["mp4".into(), "mkv".into()]
    ));
    assert_eq!(parse_size_input_to_bytes("512", "KB"), Some(512 * 1024));
    assert_eq!(parse_size_input_to_bytes("2", "MB"), Some(2 * 1024 * 1024));
    assert_eq!(parse_size_input_to_bytes("", "KB"), None);
    assert_eq!(
        size_bytes_to_input_and_unit(Some(2 * 1024 * 1024)),
        ("2".into(), "MB")
    );
    assert_eq!(
        size_bytes_to_input_and_unit(Some(500 * 1024)),
        ("500".into(), "KB")
    );

    let mut sched = QueueScheduleDto::default();
    assert!(!has_active_schedule(&Some(sched.clone())));
    sched.start_enabled = true;
    assert!(has_active_schedule(&Some(sched)));
}
