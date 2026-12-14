use adm_ipc::{
    GrabberDomainScope, GrabberLayoutMode, GrabberProjectConfigDto, GrabberProjectStatusDto,
    GrabberResourceDto, GrabberTemplateDto, MessageBody, QueueCompletionAction, QueueDto,
    QueueScheduleDto, QueueType, REDACTED_SECRET,
};
use dioxus::prelude::*;

use super::helpers::builtin_grabber_templates;
use crate::app::{IpcHandle, ShellRoot};
use crate::components::shell::grabber_nav::{GrabberMenuState, GrabberProjectContextMenu};
use crate::i18n::Language;
use crate::prefs::DesktopUiPrefs;
use crate::state::{DesktopState, GrabberMode, GrabberResultView};

#[derive(Clone)]
struct HarnessState(DesktopState);

impl PartialEq for HarnessState {
    fn eq(&self, _other: &Self) -> bool {
        false
    }
}

#[component]
fn ShellHarness(initial: HarnessState) -> Element {
    let state = use_signal(move || initial.0.clone());
    rsx! {
        ShellRoot { state, ipc: IpcHandle::noop() }
    }
}

#[component]
fn GrabberMenuHarness(initial: HarnessState, project_id: String) -> Element {
    let state = use_signal(move || initial.0.clone());
    let menu = use_signal(move || {
        Some(GrabberMenuState {
            project_id: project_id.clone(),
            x: 96.0,
            y: 180.0,
        })
    });
    rsx! {
        GrabberProjectContextMenu {
            state,
            ipc: IpcHandle::noop(),
            menu_state: menu,
        }
    }
}

fn render_shell(state: DesktopState) -> String {
    dioxus_ssr::render_element(rsx! {
        ShellHarness { initial: HarnessState(state) }
    })
}

fn render_grabber_ctx_menu(state: DesktopState, project_id: &str) -> String {
    dioxus_ssr::render_element(rsx! {
        GrabberMenuHarness {
            initial: HarnessState(state),
            project_id: project_id.to_string(),
        }
    })
}

fn grabber_fixture(lang: Language) -> DesktopState {
    let mut prefs = DesktopUiPrefs::default();
    prefs.language = lang.code().to_string();
    let mut st = DesktopState::from_prefs(prefs, false);
    st.settings.download_dir = "/tmp/grabber".into();

    st.apply_message(MessageBody::QueueList {
        queues: vec![QueueDto {
            queue_id: "main".into(),
            name: "Main Queue".into(),
            queue_type: QueueType::Download,
            max_concurrent: 4,
            running: true,
            sync_interval_mins: 60,
            retry_interval_secs: 30,
            max_retries: 5,
            schedule: QueueScheduleDto::default(),
            completion_action: QueueCompletionAction::None,
            completion_command: None,
            force_shutdown: false,
        }],
    });

    let mut templates = builtin_grabber_templates();
    templates.push(GrabberTemplateDto {
        template_id: "tpl-custom-docs".into(),
        name: "My Custom Docs".into(),
        is_builtin: false,
        config_json: serde_json::to_string(&GrabberProjectConfigDto {
            include_extensions: vec!["pdf".into(), "md".into()],
            ..Default::default()
        })
        .unwrap(),
        updated_at: 100,
    });
    st.apply_message(MessageBody::GrabberTemplatesList { templates });

    let mirror_proj = GrabberProjectStatusDto {
        config: GrabberProjectConfigDto {
            project_id: "grab-mirror".into(),
            name: "Rust Docs Mirror".into(),
            start_url: "https://docs.example.org/book/".into(),
            max_depth: 3,
            external_max_depth: 1,
            forbid_parent_directory: true,
            domain_scope: GrabberDomainScope::IncludeSubdomains,
            include_domain_patterns: vec!["*.example.org".into()],
            exclude_domain_patterns: vec!["ads.*".into()],
            include_path_patterns: vec!["/book/*".into()],
            exclude_path_patterns: vec!["/admin/*".into()],
            include_extensions: vec!["html".into(), "css".into(), "png".into(), "pdf".into()],
            exclude_extensions: vec!["map".into()],
            filename_patterns: vec!["chapter*".into()],
            include_mime_prefixes: vec!["text/".into(), "image/".into()],
            min_size_bytes: Some(1024),
            max_size_bytes: Some(10 * 1024 * 1024),
            hide_duplicate_files: false,
            auto_download: false,
            rewrite_links_for_offline: true,
            cookie_header: Some(REDACTED_SECRET.into()),
            use_site_logins: true,
            max_concurrency: 4,
            polite_delay_ms: 150,
            target_dir: "/tmp/grabber/rust-docs".into(),
            layout_mode: GrabberLayoutMode::MirrorDirectory,
            queue_id: "main".into(),
            schedule: Some(QueueScheduleDto {
                start_enabled: true,
                start_time: "03:30".into(),
                stop_enabled: true,
                stop_time: "05:30".into(),
                recurring: true,
                days_mask: 0x7F,
                start_on_startup: true,
                one_time_date: None,
                wake_from_sleep: false,
            }),
        },
        state: "crawling".into(),
        pages_crawled: 12,
        resources: vec![
            GrabberResourceDto {
                url: "https://docs.example.org/book/index.html".into(),
                relative_path: "book/index.html".into(),
                filename: "index.html".into(),
                resource_kind: "page".into(),
                mime: Some("text/html".into()),
                size_bytes: Some(4096),
                depth: 0,
            },
            GrabberResourceDto {
                url: "https://docs.example.org/book/images/banner.png".into(),
                relative_path: "book/images/banner.png".into(),
                filename: "banner.png".into(),
                resource_kind: "image".into(),
                mime: Some("image/png".into()),
                size_bytes: Some(64_000),
                depth: 1,
            },
            GrabberResourceDto {
                url: "https://docs.example.org/book/files/manual.pdf".into(),
                relative_path: "book/files/manual.pdf".into(),
                filename: "manual.pdf".into(),
                resource_kind: "document".into(),
                mime: Some("application/pdf".into()),
                size_bytes: Some(512_000),
                depth: 2,
            },
        ],
    };

    st.apply_message(MessageBody::GrabberProjectsList {
        projects: vec![mirror_proj],
    });
    st
}

#[test]
fn ssr_renders_all_four_grabber_wizard_steps_bilingually() {
    for (lang, mirror_lbl, dedup_warn, save_start_lbl) in [
        (
            Language::ZhCn,
            "保留原站目录结构",
            "同名同大小去重已自动禁用",
            "保存并开始抓取",
        ),
        (
            Language::En,
            "Mirror Website Directory Structure",
            "Automatically disabled in Mirror Website Directory mode",
            "Save &#38; Start Crawling",
        ),
    ] {
        // Step 1: 4 built-in presets + custom template + synced cookie badge
        let mut st = grabber_fixture(lang);
        st.open_grabber_project("grab-mirror", GrabberMode::Wizard, 1);
        let s1 = render_shell(st.clone());
        assert!(s1.contains(r#"data-testid="grabber-step-1""#));
        assert!(s1.contains(r#"data-testid="grabber-tpl-preset-all-images""#));
        assert!(s1.contains(r#"data-testid="grabber-tpl-preset-all-media""#));
        assert!(s1.contains(r#"data-testid="grabber-tpl-preset-all-docs""#));
        assert!(s1.contains(r#"data-testid="grabber-tpl-preset-offline-mirror""#));
        assert!(s1.contains(r#"data-testid="grabber-tpl-tpl-custom-docs""#));
        assert!(s1.contains("My Custom Docs"));
        assert!(s1.contains(r#"data-testid="btn-save-template""#));
        assert!(s1.contains(r#"data-testid="grabber-cookie-synced-badge""#));
        assert!(s1.contains(r#"data-testid="btn-cookie-replace""#));
        assert!(s1.contains(r#"data-testid="btn-cookie-clear""#));
        assert!(s1.contains(save_start_lbl));

        // Step 2: 3 Save Layout modes + Rewrite offline links + directory browse + queue
        st.open_grabber_project("grab-mirror", GrabberMode::Wizard, 2);
        let s2 = render_shell(st.clone());
        assert!(s2.contains(r#"data-testid="grabber-step-2""#));
        assert!(s2.contains(r#"data-testid="layout-card-mirror""#));
        assert!(s2.contains(r#"data-testid="layout-card-flat""#));
        assert!(s2.contains(r#"data-testid="layout-card-category""#));
        assert!(s2.contains(r#"data-testid="chk-rewrite-offline""#));
        assert!(s2.contains(r#"data-testid="btn-grabber-browse-dir""#));
        assert!(s2.contains(r#"data-testid="select-grabber-queue""#));
        assert!(s2.contains(mirror_lbl));

        // Step 3: Current & external depth + domain scope + forbid parent + 4 wildcards + concurrency/delay
        st.open_grabber_project("grab-mirror", GrabberMode::Wizard, 3);
        let s3 = render_shell(st.clone());
        assert!(s3.contains(r#"data-testid="grabber-step-3""#));
        assert!(s3.contains(r#"data-testid="input-grabber-max-depth""#));
        assert!(s3.contains(r#"data-testid="input-grabber-ext-depth""#));
        assert!(s3.contains(r#"data-testid="scope-same-host""#));
        assert!(s3.contains(r#"data-testid="scope-subdomains""#));
        assert!(s3.contains(r#"data-testid="scope-external""#));
        assert!(s3.contains(r#"data-testid="chk-forbid-parent""#));
        assert!(s3.contains(r#"data-testid="input-domain-include""#));
        assert!(s3.contains(r#"data-testid="input-path-exclude""#));
        assert!(s3.contains(r#"data-testid="input-grabber-concurrency""#));
        assert!(s3.contains(r#"data-testid="input-grabber-delay""#));

        // Step 4: Filters + MirrorDirectory disabled dedup notice + execution mode + independent schedule
        st.open_grabber_project("grab-mirror", GrabberMode::Wizard, 4);
        let s4 = render_shell(st);
        assert!(s4.contains(r#"data-testid="grabber-step-4""#));
        assert!(s4.contains(r#"data-testid="input-include-ext""#));
        assert!(s4.contains(r#"data-testid="input-exclude-ext""#));
        assert!(s4.contains(r#"data-testid="input-filename-patterns""#));
        assert!(s4.contains(r#"data-testid="chk-hide-duplicates""#));
        assert!(s4.contains(r#"data-testid="grabber-dedup-disabled-notice""#));
        assert!(s4.contains(dedup_warn));
        assert!(s4.contains(r#"data-testid="btn-exec-preview""#));
        assert!(s4.contains(r#"data-testid="btn-exec-auto""#));
        assert!(s4.contains(r#"data-testid="grabber-schedule-section""#));
        assert!(s4.contains(r#"data-testid="grab-weekday-pills""#));
        assert!(s4.contains(r#"data-testid="chk-grab-start-on-startup""#));
    }
}

#[test]
fn ssr_renders_all_three_result_views_and_sidebar_projects_bilingually() {
    for (lang, finalize_lbl, stop_ctx_lbl) in [
        (Language::ZhCn, "执行离线链接改写", "停止抓取"),
        (Language::En, "Finalize Offline Links", "Stop Crawl"),
    ] {
        // 1. Directory Tree View + Live Stats Bar + Sidebar Saved Projects
        let mut st = grabber_fixture(lang);
        st.open_grabber_project("grab-mirror", GrabberMode::Results, 1);
        st.ui.grabber_result_view = GrabberResultView::Tree;
        let tree_html = render_shell(st.clone());

        assert!(tree_html.contains(r#"data-testid="sidebar-grabber-projects""#));
        assert!(tree_html.contains(r#"data-testid="sidebar-grabber-grab-mirror""#));
        assert!(tree_html.contains(r#"data-testid="sidebar-grabber-clock-grab-mirror""#));
        assert!(tree_html.contains("adm-crawl-dot is-crawling"));

        assert!(tree_html.contains(r#"data-testid="grabber-results-bar""#));
        assert!(tree_html.contains(r#"data-crawl-state="crawling""#));
        assert!(tree_html.contains(r#"data-testid="btn-grabber-stop""#));
        assert!(tree_html.contains(r#"data-testid="btn-back-step-4""#));
        assert!(tree_html.contains(r#"data-testid="btn-finalize-mirror""#));
        assert!(tree_html.contains(finalize_lbl));
        assert!(tree_html.contains(r#"data-testid="grabber-view-tree""#));
        assert!(tree_html.contains(r#"data-testid="tree-folder-book/images""#));
        assert!(tree_html.contains(r#"data-testid="tree-file-banner.png""#));
        assert!(tree_html.contains(r#"data-testid="btn-enqueue-selected""#));

        // 2. Flat Table View
        st.ui.grabber_result_view = GrabberResultView::Flat;
        let flat_html = render_shell(st.clone());
        assert!(flat_html.contains(r#"data-testid="grabber-view-flat""#));
        assert!(flat_html.contains(r#"data-testid="flat-row-manual.pdf""#));
        assert!(flat_html.contains("application/pdf"));

        // 3. Image Thumbnail Grid View (<img> for image + fallback card for non-image)
        st.ui.grabber_result_view = GrabberResultView::Thumbnails;
        let thumb_html = render_shell(st.clone());
        assert!(thumb_html.contains(r#"data-testid="grabber-view-thumbnails""#));
        assert!(thumb_html.contains(r#"<img "#));
        assert!(thumb_html.contains("https://docs.example.org/book/images/banner.png"));
        assert!(thumb_html.contains(r#"data-testid="thumb-fallback-"#));

        // 4. Sidebar Right-Click Context Menu
        let ctx_html = render_grabber_ctx_menu(st, "grab-mirror");
        assert!(ctx_html.contains(r#"data-testid="grabber-context-menu""#));
        assert!(ctx_html.contains(r#"data-testid="grabber-ctx-run-toggle""#));
        assert!(ctx_html.contains(stop_ctx_lbl));
        assert!(ctx_html.contains(r#"data-testid="grabber-ctx-edit""#));
        assert!(ctx_html.contains(r#"data-testid="grabber-ctx-schedule""#));
        assert!(ctx_html.contains(r#"data-testid="grabber-ctx-delete""#));
    }
}
