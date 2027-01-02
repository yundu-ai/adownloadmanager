use adm_desktop_core::i18n::Language;
use adm_desktop_core::prefs::{ThemeMode, VisualPreset};
use adm_desktop_core::state::{ActiveView, DesktopState};
use adm_desktop_core::updater::{UpdateCheckStatus, UpdateInfo};
use ironside_core::component::{Key, Modifiers};
use ironside_core::geometry::Size;
use ironside_widget::{UiTestHarness, current_theme_tokens};

use crate::context::AppCtx;
use crate::ipc::IpcHandle;
use crate::theme::{apply_adm_theme, forest_dark_tokens, forest_light_tokens, parse_hex_color};
use crate::ui::shell::ShellRoot;

#[test]
fn theme_tokens_switch_between_forest_dark_light_high_contrast_and_accent() {
    apply_adm_theme(ThemeMode::Dark, VisualPreset::Modern, "");
    assert_eq!(current_theme_tokens(), forest_dark_tokens(None));

    apply_adm_theme(ThemeMode::Light, VisualPreset::Modern, "");
    assert_eq!(current_theme_tokens(), forest_light_tokens(None));

    apply_adm_theme(ThemeMode::Dark, VisualPreset::Modern, "#2563eb");
    assert_eq!(
        current_theme_tokens().accent_primary,
        parse_hex_color("#2563eb").unwrap()
    );

    apply_adm_theme(ThemeMode::Dark, VisualPreset::HighContrast, "");
    assert_eq!(current_theme_tokens().surface_canvas.r, 0);
}

#[test]
fn shell_switches_language_views_and_dismisses_banners_via_ui_test_harness() {
    apply_adm_theme(ThemeMode::Dark, VisualPreset::Modern, "");
    let mut state = DesktopState::default();
    state.ui.language = Language::ZhCn;
    state.ui.transient_notice = Some("已保存设置".into());
    state.update_status = UpdateCheckStatus::Available(UpdateInfo {
        current_version: "0.1.1".into(),
        latest_version: "0.2.0".into(),
        tag_name: "v0.2.0".into(),
        release_name: "ADM v0.2.0".into(),
        release_notes: "notes".into(),
        html_url: "https://example.com/v0.2.0".into(),
        published_at: None,
        asset_name: None,
        asset_download_url: None,
        asset_size: None,
    });
    let (ipc, _log) = IpcHandle::recorded();
    let ctx = AppCtx::for_test(state, ipc);

    let mut h = UiTestHarness::mount(ShellRoot::new(ctx.clone()), Size::new(1240.0, 760.0));
    let texts = h.rendered_texts();
    assert!(texts.iter().any(|t| t.contains("已保存设置")), "{texts:?}");
    assert!(texts.iter().any(|t| t.contains("v0.2.0")), "{texts:?}");

    // Switch language to English via reactive signal rebuild.
    ctx.update_state(|st| st.ui.language = Language::En);
    h.update();
    let en_texts = h.rendered_texts();
    assert!(
        en_texts.iter().any(|t| t.contains("Settings")),
        "{en_texts:?}"
    );

    // Switch views and verify Escape clears search query.
    h.runtime_mut().focus_next();
    ctx.update_state(|st| {
        st.ui.active_view = ActiveView::Tasks;
        st.search_query = "linux".into();
    });
    h.update();
    h.press_key(Key::Escape, Modifiers::default()).unwrap();
    assert!(ctx.state.get().search_query.is_empty());
}

#[test]
fn shell_preserves_settings_draft_and_async_ipc_responses_across_task_progress_ticks() {
    use adm_desktop_core::state::{ActiveDialog, BatchIoTab, SettingsTab};
    use adm_ipc::{MediaProbeResultDto, MediaVariantDto, MessageBody, ZipEntryInfoDto};

    apply_adm_theme(ThemeMode::Dark, VisualPreset::Modern, "");
    let mut state = DesktopState::default();
    state.ui.active_view = ActiveView::Settings;
    state.ui.active_settings_tab = SettingsTab::General;

    let (ipc, _log) = IpcHandle::recorded();
    let ctx = AppCtx::for_test(state, ipc);
    let mut h = UiTestHarness::mount(ShellRoot::new(ctx.clone()), Size::new(1240.0, 760.0));

    // Toggle a settings preset button ("Ocean") to mark draft dirty.
    crate::ui::kit::click_text(&mut h, "Ocean");
    assert!(
        h.rendered_texts()
            .iter()
            .any(|t| t == ctx.strings().settings.unsaved_changes),
        "settings draft should become dirty"
    );

    // Simulate a live 1Hz TaskProgress push from adm-daemon -> ShellRoot rebuilds,
    // yet SettingsCenter MUST retain its unsaved dirty draft!
    ctx.update_state(|st| {
        st.apply_message(MessageBody::TaskProgress {
            task_id: "tick-1".into(),
            url: "https://cdn.example.com/a.zip".into(),
            filename: "a.zip".into(),
            output_path: "/tmp/a.zip".into(),
            downloaded_bytes: 512,
            total_bytes: Some(1024),
            speed_bps: 2048,
            active_workers: 2,
            total_splits: 2,
            status: "downloading".into(),
            is_live_recording: false,
            recorded_duration_secs: 0,
            segments: vec![],
        });
    });
    h.update();
    assert!(
        h.rendered_texts()
            .iter()
            .any(|t| t == ctx.strings().settings.unsaved_changes),
        "SettingsCenter dirty draft must survive live TaskProgress parent rebuilds"
    );

    // Verify all 4 async IPC response replies render into their respective views:
    // 1) ProxyRouteTestResult
    ctx.apply_async_response(&MessageBody::ProxyRouteTestResult {
        url: "https://example.com".into(),
        resolved_route: "socks5h://127.0.0.1:1080".into(),
        bypassed: false,
        error: None,
    });
    ctx.update_state(|st| st.ui.active_settings_tab = SettingsTab::Proxy);
    h.update();
    assert!(
        h.rendered_texts()
            .iter()
            .any(|t| t.contains("socks5h://127.0.0.1:1080"))
    );

    // 2) MediaProbeResult inside AddMediaDialog
    ctx.apply_async_response(&MessageBody::MediaProbeResult {
        result: MediaProbeResultDto {
            protocol: "HLS".into(),
            manifest_url: "https://example.com/live.m3u8".into(),
            suggested_title: "Live Concert".into(),
            duration_secs: None,
            is_live: true,
            video_variants: vec![MediaVariantDto {
                id: "v1080".into(),
                kind: "video".into(),
                label: "1080p60".into(),
                width: Some(1920),
                height: Some(1080),
                frame_rate: Some("60".into()),
                bandwidth_bps: 5_000_000,
                codecs: None,
                language: None,
                estimated_bytes: None,
                is_default: true,
            }],
            audio_tracks: vec![],
            subtitle_tracks: vec![],
            is_drm_protected: false,
            drm_systems: vec![],
            drm_message: None,
        },
    });
    ctx.update_state(|st| {
        st.open_dialog(ActiveDialog::AddMedia {
            initial_url: Some("https://example.com/live.m3u8".into()),
        });
    });
    h.update();
    assert!(
        h.rendered_texts()
            .iter()
            .any(|t| t.contains("Live Concert"))
    );

    // 3) ExportedTasks inside BatchIoDialog Export tab
    ctx.apply_async_response(&MessageBody::ExportedTasks {
        format: "txt".into(),
        content: "https://cdn.example.com/exported.iso".into(),
        count: 1,
    });
    ctx.update_state(|st| {
        st.open_dialog(ActiveDialog::BatchIo {
            initial_tab: BatchIoTab::Export,
        });
    });
    h.update();
    assert!(
        h.rendered_texts()
            .iter()
            .any(|t| t.contains("https://cdn.example.com/exported.iso"))
    );

    // 4) RemoteZipPreviewResult inside InspectorDrawer
    ctx.apply_async_response(&MessageBody::RemoteZipPreviewResult {
        url: "https://cdn.example.com/a.zip".into(),
        total_bytes: 2048,
        entries: vec![ZipEntryInfoDto {
            path: "bin/adm".into(),
            compressed_size: 100,
            uncompressed_size: 400,
            is_dir: false,
            crc32: 1,
        }],
    });
    ctx.update_state(|st| {
        st.close_dialog();
        st.ui.active_view = ActiveView::Tasks;
        st.active_inspector_id = Some("tick-1".into());
    });
    h.update();
    assert!(h.rendered_texts().iter().any(|t| t.contains("bin/adm")));
}
