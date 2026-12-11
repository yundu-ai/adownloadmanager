mod common;

use adm_ipc::{
    GrabberDomainScope, GrabberLayoutMode, GrabberProjectConfigDto, GrabberTemplateDto,
    MessageBody, QueueScheduleDto, REDACTED_SECRET,
};
use adm_store::TaskStore;
use common::{
    connect_ws, list_tasks, send_req, spawn_daemon_with_clock_and_platform,
    spawn_filter_and_external_sites, spawn_mirror_and_vault_site, spawn_test_daemon,
    temp_test_dir, wait_for_tasks_completed, wait_grabber_project_state,
};
use tokio::time::{sleep, Duration};

#[tokio::test]
async fn grabber_builtin_presets_and_custom_template_crud_e2e() {
    let dir = temp_test_dir("t09_templates");
    let token = "tok_t09_tpl";
    let (ws_addr, _mgr, _store) = spawn_test_daemon(dir.clone(), token).await;
    let mut ws = connect_ws(ws_addr, token).await;

    // 1. Verify all 4 built-in preset templates are seeded cleanly.
    let MessageBody::GrabberTemplatesList { templates } =
        send_req(&mut ws, 1, MessageBody::ListGrabberTemplates)
            .await
            .body
    else {
        panic!("expected GrabberTemplatesList");
    };
    assert_eq!(templates.len(), 4);
    for id in [
        "preset-all-images",
        "preset-all-media",
        "preset-all-docs",
        "preset-offline-mirror",
    ] {
        let tpl = templates.iter().find(|t| t.template_id == id).unwrap();
        assert!(tpl.is_builtin);
    }
    let mirror_tpl = templates
        .iter()
        .find(|t| t.template_id == "preset-offline-mirror")
        .unwrap();
    let mirror_cfg: GrabberProjectConfigDto =
        serde_json::from_str(&mirror_tpl.config_json).unwrap();
    assert_eq!(mirror_cfg.layout_mode, GrabberLayoutMode::MirrorDirectory);
    assert!(mirror_cfg.rewrite_links_for_offline);

    // 2. Built-in templates cannot be deleted or overwritten.
    let del_builtin = send_req(
        &mut ws,
        2,
        MessageBody::DeleteGrabberTemplate {
            template_id: "preset-all-images".into(),
        },
    )
    .await;
    assert!(matches!(del_builtin.body, MessageBody::Error { .. }));

    let edit_builtin = send_req(
        &mut ws,
        3,
        MessageBody::SaveGrabberTemplate {
            template: GrabberTemplateDto {
                template_id: "preset-all-images".into(),
                name: "Hijack".into(),
                is_builtin: false,
                config_json: "{}".into(),
                updated_at: 0,
            },
        },
    )
    .await;
    assert!(matches!(edit_builtin.body, MessageBody::Error { .. }));

    // 3. Save, edit, and delete a custom template (forced is_builtin = false).
    let MessageBody::GrabberTemplatesList { templates } = send_req(
        &mut ws,
        4,
        MessageBody::SaveGrabberTemplate {
            template: GrabberTemplateDto {
                template_id: "custom-gallery".into(),
                name: "My Gallery".into(),
                is_builtin: true,
                config_json: serde_json::to_string(&GrabberProjectConfigDto {
                    filename_patterns: vec!["photo*.png".into()],
                    exclude_extensions: vec!["gif".into()],
                    ..Default::default()
                })
                .unwrap(),
                updated_at: 0,
            },
        },
    )
    .await
    .body
    else {
        panic!("expected GrabberTemplatesList");
    };
    assert_eq!(templates.len(), 5);
    let saved = templates
        .iter()
        .find(|t| t.template_id == "custom-gallery")
        .unwrap();
    assert!(!saved.is_builtin);
    assert_eq!(saved.name, "My Gallery");

    let MessageBody::GrabberTemplatesList { templates } = send_req(
        &mut ws,
        5,
        MessageBody::DeleteGrabberTemplate {
            template_id: "custom-gallery".into(),
        },
    )
    .await
    .body
    else {
        panic!("expected GrabberTemplatesList");
    };
    assert_eq!(templates.len(), 4);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn grabber_depth_isolation_parent_block_wildcards_and_dedup_e2e() {
    let dir = temp_test_dir("t09_filters");
    let token = "tok_t09_filters";
    let (ws_addr, _mgr, _store) = spawn_test_daemon(dir.clone(), token).await;
    let mut ws = connect_ws(ws_addr, token).await;

    let (site_addr, _ext_addr) = spawn_filter_and_external_sites().await;
    let start_url = format!("http://{site_addr}/docs/v2/index.html");

    // 1. max_depth=1 on current site, external_max_depth=2 on external site, forbid_parent_directory=true.
    let cfg_depth = GrabberProjectConfigDto {
        project_id: "p_depth".into(),
        name: "Depth Split".into(),
        start_url: start_url.clone(),
        max_depth: 1,
        external_max_depth: 2,
        forbid_parent_directory: true,
        domain_scope: GrabberDomainScope::AllowExternalResources,
        target_dir: dir.to_string_lossy().into_owned(),
        ..Default::default()
    };
    let _ = send_req(&mut ws, 1, MessageBody::SaveGrabberProject { config: cfg_depth }).await;
    let _ = send_req(&mut ws, 2, MessageBody::StartGrabberProject { project_id: "p_depth".into() }).await;
    let done = wait_grabber_project_state(&mut ws, "p_depth", "completed", None).await;
    let urls: Vec<&str> = done.resources.iter().map(|r| r.url.as_str()).collect();
    assert!(!urls.iter().any(|u| u.contains("/parent.html")), "parent html leaked: {urls:?}");
    assert!(!urls.iter().any(|u| u.contains("/parent_img.png")), "parent img leaked: {urls:?}");
    assert!(!urls.iter().any(|u| u.contains("/sub/deep.png")), "current-site depth 2 leaked: {urls:?}");
    assert!(urls.iter().any(|u| u.ends_with("/ext1.png")), "ext depth 1 missing: {urls:?}");
    assert!(urls.iter().any(|u| u.ends_with("/ext2.png")), "ext depth 2 missing: {urls:?}");
    assert!(!urls.iter().any(|u| u.ends_with("/ext3.png")), "ext depth 3 leaked: {urls:?}");

    // 2. Wildcards (domain/path/filename), exclude_extensions, and duplicate hiding (Flat vs Mirror).
    let cfg_filt = GrabberProjectConfigDto {
        project_id: "p_filt".into(),
        name: "Wildcards + Dedup".into(),
        start_url: start_url.clone(),
        max_depth: 1,
        external_max_depth: 1,
        forbid_parent_directory: true,
        domain_scope: GrabberDomainScope::AllowExternalResources,
        include_domain_patterns: vec!["127.0.0.1".into()],
        exclude_domain_patterns: vec!["*[::1]*".into()],
        include_path_patterns: vec!["/docs/v2/*".into()],
        exclude_path_patterns: vec!["*/thumb/*".into()],
        exclude_extensions: vec!["gif".into(), "html".into()],
        filename_patterns: vec!["photo*".into()],
        hide_duplicate_files: true,
        layout_mode: GrabberLayoutMode::FlatDirectory,
        target_dir: dir.to_string_lossy().into_owned(),
        ..Default::default()
    };
    let _ = send_req(&mut ws, 3, MessageBody::SaveGrabberProject { config: cfg_filt.clone() }).await;
    let _ = send_req(&mut ws, 4, MessageBody::StartGrabberProject { project_id: "p_filt".into() }).await;
    let filt_done = wait_grabber_project_state(&mut ws, "p_filt", "completed", None).await;
    let filt_paths: Vec<&str> = filt_done.resources.iter().map(|r| r.relative_path.as_str()).collect();
    assert!(filt_paths.contains(&"docs/v2/gallery/photo_01.png"), "{filt_paths:?}");
    assert!(!filt_paths.iter().any(|p| p.ends_with(".gif")), "exclude_extensions failed: {filt_paths:?}");
    assert!(!filt_paths.iter().any(|p| p.contains("banner")), "filename_patterns failed: {filt_paths:?}");
    assert!(!filt_paths.iter().any(|p| p.contains("/thumb/")), "exclude_path_patterns failed: {filt_paths:?}");
    assert!(!filt_done.resources.iter().any(|r| r.url.contains("/ext")), "domain filter failed");
    assert_eq!(
        filt_done.resources.iter().filter(|r| r.filename == "photo_dup.png").count(),
        2,
        "duplicate (filename, size=300) must be hidden in FlatDirectory"
    );

    // MirrorDirectory automatically disables duplicate hiding!
    let mut cfg_mirror_dup = cfg_filt;
    cfg_mirror_dup.project_id = "p_filt_mirror".into();
    cfg_mirror_dup.layout_mode = GrabberLayoutMode::MirrorDirectory;
    let _ = send_req(&mut ws, 5, MessageBody::SaveGrabberProject { config: cfg_mirror_dup }).await;
    let _ = send_req(&mut ws, 6, MessageBody::StartGrabberProject { project_id: "p_filt_mirror".into() }).await;
    let mirror_dup_done = wait_grabber_project_state(&mut ws, "p_filt_mirror", "completed", None).await;
    assert_eq!(
        mirror_dup_done.resources.iter().filter(|r| r.filename == "photo_dup.png").count(),
        3,
        "MirrorDirectory must keep all 3 duplicate files"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn grabber_offline_mirror_rewriting_three_layouts_auto_download_cookie_and_schedule_e2e() {
    let dir = temp_test_dir("t09_mirror_all");
    let mirror_dir = dir.join("mirror_out");
    let flat_dir = dir.join("flat_out");
    let auto_dir = dir.join("auto_out");
    let token = "tok_t09_mirror";
    let secret_cookie = "sid=browser_synced_secret";

    let store = TaskStore::open_in_memory().unwrap();
    let (ws_addr, mgr, clock, _platform) =
        spawn_daemon_with_clock_and_platform(dir.clone(), store, token).await;
    clock.set(0, 8, 0, 1000);
    let mut ws = connect_ws(ws_addr, token).await;
    let mut seq = 1u64;

    let site_addr = spawn_mirror_and_vault_site(secret_cookie).await;
    let start_url = format!("http://{site_addr}/index.html");

    // 1. Preview-then-select (auto_download = false) spawns ZERO tasks automatically.
    let cfg_mirror = GrabberProjectConfigDto {
        project_id: "p_mirror".into(),
        name: "Offline Site".into(),
        start_url: start_url.clone(),
        max_depth: 2,
        target_dir: mirror_dir.to_string_lossy().into_owned(),
        layout_mode: GrabberLayoutMode::MirrorDirectory,
        rewrite_links_for_offline: true,
        auto_download: false,
        ..Default::default()
    };
    seq += 1;
    let _ = send_req(&mut ws, seq, MessageBody::SaveGrabberProject { config: cfg_mirror }).await;
    seq += 1;
    let _ = send_req(&mut ws, seq, MessageBody::StartGrabberProject { project_id: "p_mirror".into() }).await;
    let crawled = wait_grabber_project_state(&mut ws, "p_mirror", "completed", None).await;
    assert!(list_tasks(&mut ws, &mut seq).await.is_empty(), "auto_download=false must not auto-enqueue");

    // 2. MirrorDirectory enqueue + automatic HTML/CSS offline link rewriting on disk!
    let mirror_urls: Vec<String> = crawled
        .resources
        .iter()
        .filter(|r| {
            matches!(
                r.relative_path.as_str(),
                "index.html" | "docs/guide.html" | "styles/main.css" | "images/logo.png" | "images/bg.png"
            )
        })
        .map(|r| r.url.clone())
        .collect();
    assert_eq!(mirror_urls.len(), 5);
    seq += 1;
    let MessageBody::BatchDownloadResult { task_ids, .. } = send_req(
        &mut ws,
        seq,
        MessageBody::EnqueueGrabberResources {
            project_id: "p_mirror".into(),
            resource_urls: mirror_urls,
            target_dir: Some(mirror_dir.to_string_lossy().into_owned()),
            layout_mode: Some(GrabberLayoutMode::MirrorDirectory),
            queue_id: None,
        },
    )
    .await
    .body
    else {
        panic!("expected BatchDownloadResult");
    };
    wait_for_tasks_completed(&mut ws, &task_ids, Duration::from_secs(12)).await;

    let guide_html = std::fs::read_to_string(mirror_dir.join("docs/guide.html")).unwrap();
    assert!(guide_html.contains("href=\"../index.html#top\""), "guide_html={guide_html}");
    assert!(guide_html.contains("href=\"../styles/main.css\""), "guide_html={guide_html}");
    assert!(guide_html.contains("src=\"../images/logo.png\""), "guide_html={guide_html}");
    assert!(
        guide_html.contains(&format!("http://{site_addr}/images/missing.png 2x")),
        "missing srcset target must become absolute URL: {guide_html}"
    );
    assert!(
        guide_html.contains(&format!("href=\"http://{site_addr}/ungrabbed/live.html\"")),
        "missing href must become absolute URL: {guide_html}"
    );

    let main_css = std::fs::read_to_string(mirror_dir.join("styles/main.css")).unwrap();
    assert!(main_css.contains("url('../images/bg.png')"), "main_css={main_css}");
    assert!(
        main_css.contains(&format!("url('http://{site_addr}/images/missing.png')")),
        "missing CSS asset must become absolute URL: {main_css}"
    );

    // Explicit FinalizeGrabberMirror is idempotent and returns Ack ok=true.
    seq += 1;
    let fin_ack = send_req(
        &mut ws,
        seq,
        MessageBody::FinalizeGrabberMirror {
            project_id: "p_mirror".into(),
        },
    )
    .await;
    assert!(matches!(fin_ack.body, MessageBody::Ack { ok: true, .. }));

    // 3. FlatDirectory & ByCategory layouts!
    let media_doc_urls: Vec<String> = crawled
        .resources
        .iter()
        .filter(|r| matches!(r.relative_path.as_str(), "docs/manual.pdf" | "audio/theme.mp3"))
        .map(|r| r.url.clone())
        .collect();
    assert_eq!(media_doc_urls.len(), 2);

    seq += 1;
    let MessageBody::BatchDownloadResult { task_ids: flat_ids, .. } = send_req(
        &mut ws,
        seq,
        MessageBody::EnqueueGrabberResources {
            project_id: "p_mirror".into(),
            resource_urls: media_doc_urls.clone(),
            target_dir: Some(flat_dir.to_string_lossy().into_owned()),
            layout_mode: Some(GrabberLayoutMode::FlatDirectory),
            queue_id: None,
        },
    )
    .await
    .body
    else {
        panic!("expected BatchDownloadResult");
    };
    wait_for_tasks_completed(&mut ws, &flat_ids, Duration::from_secs(12)).await;
    assert_eq!(std::fs::read(flat_dir.join("manual.pdf")).unwrap(), b"%PDF-1.4 MANUAL");
    assert_eq!(std::fs::read(flat_dir.join("theme.mp3")).unwrap(), b"ID3-MP3-DATA");

    seq += 1;
    let MessageBody::BatchDownloadResult { task_ids: cat_ids, .. } = send_req(
        &mut ws,
        seq,
        MessageBody::EnqueueGrabberResources {
            project_id: "p_mirror".into(),
            resource_urls: media_doc_urls,
            target_dir: None,
            layout_mode: Some(GrabberLayoutMode::ByCategory),
            queue_id: None,
        },
    )
    .await
    .body
    else {
        panic!("expected BatchDownloadResult");
    };
    wait_for_tasks_completed(&mut ws, &cat_ids, Duration::from_secs(12)).await;
    assert_eq!(std::fs::read(dir.join("Documents/manual.pdf")).unwrap(), b"%PDF-1.4 MANUAL");
    assert_eq!(std::fs::read(dir.join("Music/theme.mp3")).unwrap(), b"ID3-MP3-DATA");

    // 4. SyncGrabberCookie updates existing same-host project + caches for new projects (redacted!).
    seq += 1;
    let sync_reply = send_req(
        &mut ws,
        seq,
        MessageBody::SyncGrabberCookie {
            project_id: None,
            site_url: format!("http://{site_addr}/private/vault.html"),
            cookie_header: secret_cookie.into(),
        },
    )
    .await;
    assert!(matches!(sync_reply.body, MessageBody::Ack { ok: true, .. }));
    seq += 1;
    let MessageBody::GrabberProjectsList { projects } =
        send_req(&mut ws, seq, MessageBody::ListGrabberProjects).await.body
    else {
        panic!("expected GrabberProjectsList");
    };
    let updated_mirror = projects.iter().find(|p| p.config.project_id == "p_mirror").unwrap();
    assert_eq!(updated_mirror.config.cookie_header.as_deref(), Some(REDACTED_SECRET));

    // Save a brand-new scheduled project with cookie_header=None -> inherits synced host cookie!
    let sched_cfg = GrabberProjectConfigDto {
        project_id: "p_sched_auto".into(),
        name: "Scheduled Vault".into(),
        start_url: format!("http://{site_addr}/private/vault.html"),
        max_depth: 1,
        include_extensions: vec!["txt".into()],
        auto_download: true,
        layout_mode: GrabberLayoutMode::FlatDirectory,
        target_dir: auto_dir.to_string_lossy().into_owned(),
        schedule: Some(QueueScheduleDto {
            start_enabled: true,
            start_time: "08:15".into(),
            recurring: false,
            days_mask: 0x7F,
            ..Default::default()
        }),
        ..Default::default()
    };
    seq += 1;
    let save_rep = send_req(&mut ws, seq, MessageBody::SaveGrabberProject { config: sched_cfg }).await;
    let MessageBody::GrabberProjectUpdate { project: saved_sched } = save_rep.body else {
        panic!("expected GrabberProjectUpdate");
    };
    assert_eq!(saved_sched.config.cookie_header.as_deref(), Some(REDACTED_SECRET));

    // Targeted SyncGrabberCookie by project_id also works cleanly.
    seq += 1;
    let target_sync = send_req(
        &mut ws,
        seq,
        MessageBody::SyncGrabberCookie {
            project_id: Some("p_sched_auto".into()),
            site_url: format!("http://{site_addr}/private/vault.html"),
            cookie_header: secret_cookie.into(),
        },
    )
    .await;
    assert!(matches!(target_sync.body, MessageBody::Ack { ok: true, .. }));

    // At 08:00, schedule must NOT fire; at 08:15 via FakeClock -> crawls & auto-downloads!
    mgr.tick_queue_schedules().await;
    assert!(!auto_dir.join("secret.txt").exists());

    clock.set(0, 8, 15, 1015);
    mgr.tick_queue_schedules().await;
    let sched_done =
        wait_grabber_project_state(&mut ws, "p_sched_auto", "completed", Some(secret_cookie)).await;
    assert!(sched_done.resources.iter().any(|r| r.filename == "secret.txt"));
    assert!(!sched_done.config.schedule.as_ref().unwrap().start_enabled);

    for _ in 0..40 {
        if std::fs::read(auto_dir.join("secret.txt")).ok().as_deref() == Some(b"TOP-SECRET") {
            break;
        }
        sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(std::fs::read(auto_dir.join("secret.txt")).unwrap(), b"TOP-SECRET");
    let _ = std::fs::remove_dir_all(&dir);
}
