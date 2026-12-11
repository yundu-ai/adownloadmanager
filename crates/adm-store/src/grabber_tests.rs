use adm_ipc::{
    GrabberLayoutMode, GrabberProjectConfigDto, GrabberProjectStatusDto, GrabberTemplateDto,
    QueueScheduleDto,
};

use crate::TaskStore;

#[test]
fn seeds_four_builtin_preset_templates_and_prevents_deleting_builtins() {
    let store = TaskStore::open_in_memory().unwrap();
    let templates = store.list_grabber_templates().unwrap();
    assert_eq!(templates.len(), 4);

    let find = |id: &str| {
        templates
            .iter()
            .find(|t| t.template_id == id)
            .unwrap_or_else(|| panic!("missing builtin preset {id}"))
    };

    let images = find("preset-all-images");
    assert!(images.is_builtin);
    assert_eq!(images.name, "全站图片 / All Images");
    let images_cfg: GrabberProjectConfigDto = serde_json::from_str(&images.config_json).unwrap();
    assert_eq!(
        images_cfg.include_extensions,
        vec!["jpg", "jpeg", "png", "gif", "webp", "svg", "avif", "bmp", "ico"]
    );

    let media = find("preset-all-media");
    assert!(media.is_builtin);
    assert_eq!(media.name, "全站音视频 / All Audio & Video");
    let media_cfg: GrabberProjectConfigDto = serde_json::from_str(&media.config_json).unwrap();
    assert_eq!(
        media_cfg.include_extensions,
        vec!["mp4", "mkv", "webm", "mov", "flv", "mp3", "aac", "m4a", "flac", "ogg", "wav"]
    );

    let docs = find("preset-all-docs");
    assert!(docs.is_builtin);
    assert_eq!(docs.name, "全站文档 / All Documents");
    let docs_cfg: GrabberProjectConfigDto = serde_json::from_str(&docs.config_json).unwrap();
    assert_eq!(
        docs_cfg.include_extensions,
        vec![
            "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "md", "csv", "epub", "zip",
            "7z", "rar"
        ]
    );

    let mirror = find("preset-offline-mirror");
    assert!(mirror.is_builtin);
    assert_eq!(mirror.name, "离线整站镜像 / Offline Site Mirror");
    let mirror_cfg: GrabberProjectConfigDto = serde_json::from_str(&mirror.config_json).unwrap();
    assert_eq!(mirror_cfg.layout_mode, GrabberLayoutMode::MirrorDirectory);
    assert!(mirror_cfg.rewrite_links_for_offline);
    assert_eq!(
        mirror_cfg.include_extensions,
        vec![
            "html", "htm", "css", "js", "jpg", "jpeg", "png", "gif", "webp", "svg", "woff",
            "woff2", "ttf", "ico"
        ]
    );

    // Built-in templates cannot be deleted.
    assert!(!store.delete_grabber_template("preset-offline-mirror").unwrap());
    assert_eq!(store.list_grabber_templates().unwrap().len(), 4);

    // Custom templates can be saved, updated, and deleted.
    let custom = GrabberTemplateDto {
        template_id: "custom-svg".into(),
        name: "Only SVGs".into(),
        is_builtin: false,
        config_json: r#"{"include_extensions":["svg"],"exclude_extensions":["png"]}"#.into(),
        updated_at: 100,
    };
    store.upsert_grabber_template(&custom).unwrap();
    assert_eq!(store.list_grabber_templates().unwrap().len(), 5);
    assert!(store.delete_grabber_template("custom-svg").unwrap());
    assert_eq!(store.list_grabber_templates().unwrap().len(), 4);
}

#[test]
fn persists_extended_grabber_config_fields_in_config_ext_json() {
    let store = TaskStore::open_in_memory().unwrap();
    let sched = QueueScheduleDto {
        start_enabled: true,
        start_time: "02:30".into(),
        stop_enabled: true,
        stop_time: "04:00".into(),
        recurring: true,
        days_mask: 0x1F,
        start_on_startup: false,
        one_time_date: None,
        wake_from_sleep: true,
    };
    let cfg = GrabberProjectConfigDto {
        project_id: "proj-ext".into(),
        name: "Extended Mirror".into(),
        start_url: "https://example.com/docs/index.html".into(),
        max_depth: 3,
        external_max_depth: 2,
        forbid_parent_directory: true,
        include_domain_patterns: vec!["*.example.com".into()],
        exclude_domain_patterns: vec!["ads.*".into()],
        include_path_patterns: vec!["/docs/*".into()],
        exclude_path_patterns: vec!["*/private/*".into()],
        include_extensions: vec!["html".into(), "png".into()],
        exclude_extensions: vec!["gif".into()],
        filename_patterns: vec!["doc*.html".into(), "img*.png".into()],
        hide_duplicate_files: true,
        auto_download: true,
        rewrite_links_for_offline: true,
        layout_mode: GrabberLayoutMode::ByCategory,
        schedule: Some(sched.clone()),
        ..Default::default()
    };
    store
        .upsert_grabber_project(&GrabberProjectStatusDto {
            config: cfg.clone(),
            state: "idle".into(),
            pages_crawled: 0,
            resources: vec![],
        })
        .unwrap();

    // Verify `config_ext_json` column itself contains the extended fields.
    {
        let conn = store.conn.lock().unwrap();
        let ext_raw: String = conn
            .query_row(
                "SELECT config_ext_json FROM grabber_projects WHERE project_id = 'proj-ext'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let ext_val: serde_json::Value = serde_json::from_str(&ext_raw).unwrap();
        assert_eq!(ext_val["external_max_depth"], 2);
        assert_eq!(ext_val["forbid_parent_directory"], true);
        assert_eq!(ext_val["auto_download"], true);
        assert_eq!(ext_val["rewrite_links_for_offline"], true);
    }

    let loaded = store.list_grabber_projects().unwrap();
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].config, cfg);
    assert_eq!(loaded[0].config.schedule, Some(sched));
}
