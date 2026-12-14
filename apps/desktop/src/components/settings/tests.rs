use adm_ipc::{
    AntivirusPresetDto, CategoryRule, HealthDiagnosticsDto, ManualProxySpec, MessageBody,
    NativeHostStatusDto, PerProtocolProxies, SiteLogin, SiteRule, SoundEventConfig,
    REDACTED_SECRET,
};
use dioxus::prelude::*;

use crate::app::{IpcHandle, ShellRoot};
use crate::i18n::Language;
use crate::prefs::DesktopUiPrefs;
use crate::state::{ActiveView, ConnectionStatus, DesktopState, SettingsTab};

#[derive(Clone)]
struct HarnessState(DesktopState);

impl PartialEq for HarnessState {
    fn eq(&self, _other: &Self) -> bool {
        false
    }
}

#[component]
fn SettingsSsrHarness(initial: HarnessState) -> Element {
    let state = use_signal(move || initial.0.clone());
    rsx! {
        ShellRoot { state, ipc: IpcHandle::noop() }
    }
}

fn render_settings(state: DesktopState) -> String {
    dioxus_ssr::render_element(rsx! {
        SettingsSsrHarness { initial: HarnessState(state) }
    })
}

fn rich_settings_state(lang: Language, tab: SettingsTab) -> DesktopState {
    let mut prefs = DesktopUiPrefs::default();
    prefs.language = lang.code().to_string();
    prefs.accent_color = "#2563eb".into();
    prefs.font_family = "Inter".into();
    prefs.font_size = 14;
    let mut state = DesktopState::from_prefs(prefs, true);
    state.set_connection_status(ConnectionStatus::Connected);
    state.ui.active_view = ActiveView::Settings;
    state.ui.active_settings_tab = tab;
    state.resolved_proxy = "http://127.0.0.1:7897 (custom)".into();

    state.settings.proxy_mode = "manual".into();
    state.settings.proxy_password = REDACTED_SECRET.into();
    state.settings.per_protocol_proxies = PerProtocolProxies {
        http: Some(ManualProxySpec {
            scheme: "http".into(),
            host: "10.0.0.1".into(),
            port: "3128".into(),
            username: "u".into(),
            password: REDACTED_SECRET.into(),
        }),
        https: None,
        ftp: None,
        socks5: Some(ManualProxySpec {
            scheme: "socks5h".into(),
            host: "127.0.0.1".into(),
            port: "10808".into(),
            ..Default::default()
        }),
    };
    state.settings.site_logins = vec![SiteLogin {
        pattern: "builds.corp.example".into(),
        path_prefix: "/private/builds".into(),
        protocol: "http".into(),
        username: "release-bot".into(),
        password: REDACTED_SECRET.into(),
        domain: Some("CORP".into()),
    }];
    state.settings.sound_events.task_complete = SoundEventConfig {
        enabled: true,
        sound_path: "builtin:glass".into(),
    };
    state.settings.sound_events.task_failed = SoundEventConfig {
        enabled: true,
        sound_path: "/tmp/alert.wav".into(),
    };
    state.settings.sound_events.queue_complete = SoundEventConfig {
        enabled: false,
        sound_path: "builtin:chime".into(),
    };

    state.apply_message(MessageBody::CategoryList {
        categories: vec![
            CategoryRule {
                id: "general".into(),
                name: "General".into(),
                extensions: vec![],
                domain_patterns: vec![],
                save_dir: "General".into(),
                sort_order: 100,
            },
            CategoryRule {
                id: "youtube_video".into(),
                name: "Video CDN".into(),
                extensions: vec!["mp4".into(), "mkv".into()],
                domain_patterns: vec!["*.googlevideo.com".into()],
                save_dir: "/tmp/Videos".into(),
                sort_order: 1,
            },
        ],
    });

    state.apply_message(MessageBody::SiteRulesList {
        version: 3,
        rules: vec![SiteRule {
            id: "demo-hls".into(),
            name: "Demo HLS Site".into(),
            host_patterns: vec!["*.video.example".into()],
            title_selector: Some("h1.title".into()),
            response_url_patterns: vec!["*.m3u8".into()],
            media_json_paths: vec![],
            media_regexes: vec![],
            subtitle_url_patterns: vec![],
            subtitle_json_paths: vec![],
            subtitle_regexes: vec![],
            subtitle_protocol: adm_ipc::SubtitleProtocolKind::Generic,
            enabled: true,
        }],
    });

    state.apply_message(MessageBody::DiagnosticsReport {
        report: HealthDiagnosticsDto {
            daemon_ok: true,
            daemon_version: "0.9.0".into(),
            ws_ok: true,
            ws_url: "ws://127.0.0.1:17890".into(),
            autostart_enabled: true,
            native_hosts: vec![
                NativeHostStatusDto {
                    browser: "chrome".into(),
                    installed: true,
                    manifest_path: "/tmp/chrome/host.json".into(),
                },
                NativeHostStatusDto {
                    browser: "edge".into(),
                    installed: false,
                    manifest_path: "/tmp/edge/host.json".into(),
                },
                NativeHostStatusDto {
                    browser: "brave".into(),
                    installed: true,
                    manifest_path: "/tmp/brave/host.json".into(),
                },
                NativeHostStatusDto {
                    browser: "opera".into(),
                    installed: true,
                    manifest_path: "/tmp/opera/host.json".into(),
                },
                NativeHostStatusDto {
                    browser: "firefox".into(),
                    installed: false,
                    manifest_path: "/tmp/firefox/host.json".into(),
                },
            ],
            ffmpeg_available: true,
            ffmpeg_path: Some("/usr/local/bin/ffmpeg".into()),
            ffmpeg_version: Some("ffmpeg 7.1".into()),
            ffmpeg_capability_note: "FFmpeg detected: full lossless remux enabled.".into(),
            antivirus_presets: vec![
                AntivirusPresetDto {
                    id: "windows_defender".into(),
                    name: "Windows Defender".into(),
                    executable_path: r"C:\Program Files\Windows Defender\MpCmdRun.exe".into(),
                    args_template: r#"-Scan -ScanType 3 -File "{file}""#.into(),
                },
                AntivirusPresetDto {
                    id: "clamav".into(),
                    name: "ClamAV".into(),
                    executable_path: "/usr/bin/clamscan".into(),
                    args_template: r#"--no-summary "{file}""#.into(),
                },
            ],
            wake_timer_note: None,
        },
    });

    state
}

#[test]
fn ssr_renders_all_9_settings_tabs_in_zh_cn_and_en() {
    for lang in [Language::ZhCn, Language::En] {
        // 1. General & Appearance (verifying custom accent, font, font size, reduced motion)
        let general = render_settings(rich_settings_state(lang, SettingsTab::General));
        assert!(general.contains(r#"data-testid="view-settings""#));
        assert!(general.contains(r#"data-testid="settings-tab-general""#));
        assert!(general.contains(r#"data-testid="settings-dirty-bar""#));
        assert!(general.contains("--primary: #2563eb; --accent-brand: #2563eb;"));
        assert!(general.contains("--font-ui-size: 14px;"));
        assert!(general.contains("Inter"));
        assert!(general.contains(r#"data-testid="chk-reduced-motion""#));
        assert!(general.contains(r#"data-testid="chk-quick-update-enabled""#));
        assert!(general.contains(r#"data-testid="btn-check-updates-now""#));
        for &tab in SettingsTab::ALL {
            assert!(
                general.contains(&format!(r#"data-testid="settings-nav-{}""#, tab.as_str())),
                "missing nav button for {:?}",
                tab
            );
        }

        // 2. Categories & Source-Domain Rules
        let categories = render_settings(rich_settings_state(lang, SettingsTab::Categories));
        assert!(categories.contains(r#"data-testid="settings-tab-categories""#));
        assert!(categories.contains(r#"data-testid="chk-remember-category-dir""#));
        assert!(categories.contains(r#"data-testid="note-domain-priority""#));
        assert!(categories.contains("*.googlevideo.com"));
        assert!(categories.contains(r#"data-testid="cat-row-general""#));

        // 3. Capture, Media Panel & Site Rules JSON Hot-Import
        let capture = render_settings(rich_settings_state(lang, SettingsTab::Capture));
        assert!(capture.contains(r#"data-testid="settings-tab-capture""#));
        assert!(capture.contains(r#"data-testid="inp-force-hotkey""#));
        assert!(capture.contains(r#"data-testid="inp-bypass-hotkey""#));
        assert!(capture.contains(r#"data-testid="sec-media-panel""#));
        assert!(capture.contains(r#"data-testid="chk-capture-audio""#));
        assert!(capture.contains(r#"data-testid="chk-selection-bubble""#));
        assert!(capture.contains(r#"data-testid="txt-site-rules-json""#));
        assert!(capture.contains(r#"data-testid="site-rules-valid-badge""#));
        assert!(capture.contains("Demo HLS Site"));

        // 3b. Plugins Tab
        let plugins = render_settings(rich_settings_state(lang, SettingsTab::Plugins));
        assert!(plugins.contains(r#"data-testid="settings-tab-plugins""#));
        assert!(plugins.contains(r#"data-testid="btn-reload-plugins""#));

        // 4. Download Behavior, Temp Dir, Timestamps & Antivirus Presets
        let download = render_settings(rich_settings_state(lang, SettingsTab::Download));
        assert!(download.contains(r#"data-testid="settings-tab-download""#));
        assert!(download.contains(r#"data-testid="inp-temp-download-dir""#));
        assert!(download.contains(r#"data-testid="chk-ignore-server-mtime""#));
        assert!(download.contains(r#"data-testid="chk-set-file-mtime""#));
        assert!(download.contains(r#"data-testid="btn-av-preset-windows_defender""#));
        assert!(download.contains(r#"data-testid="btn-av-preset-clamav""#));
        assert!(download.contains("{file}"));
        assert!(download.contains("[File]"));

        // 5. Independent Event Sounds (all 3 events + preview buttons)
        let sounds = render_settings(rich_settings_state(lang, SettingsTab::Sounds));
        assert!(sounds.contains(r#"data-testid="settings-tab-sounds""#));
        assert!(sounds.contains(r#"data-testid="sound-card-task_complete""#));
        assert!(sounds.contains(r#"data-testid="sound-card-task_failed""#));
        assert!(sounds.contains(r#"data-testid="sound-card-queue_complete""#));
        assert!(sounds.contains(r#"data-testid="btn-preview-sound-task_complete""#));
        assert!(sounds.contains("/tmp/alert.wav"));

        // 6. Connections, Speed Limiter & Download Quota
        let conn = render_settings(rich_settings_state(lang, SettingsTab::Connection));
        assert!(conn.contains(r#"data-testid="settings-tab-connection""#));
        assert!(conn.contains(r#"data-testid="inp-default-max-conns""#));
        assert!(conn.contains(r#"data-testid="sel-ftp-mode""#));
        assert!(conn.contains(r#"data-testid="chk-quota-enabled""#));
        assert!(conn.contains(r#"data-testid="btn-jump-scheduler-quota""#));

        // 7. Per-Protocol Proxies & Live PAC Route Tester
        let proxy = render_settings(rich_settings_state(lang, SettingsTab::Proxy));
        assert!(proxy.contains(r#"data-testid="settings-tab-proxy""#));
        assert!(proxy.contains(r#"data-testid="proto-proxy-http""#));
        assert!(proxy.contains(r#"data-testid="proto-proxy-https""#));
        assert!(proxy.contains(r#"data-testid="proto-proxy-ftp""#));
        assert!(proxy.contains(r#"data-testid="proto-proxy-socks5""#));
        assert!(proxy.contains(r#"data-testid="sec-pac-tester""#));
        assert!(proxy.contains(r#"data-testid="btn-test-proxy-route""#));
        assert!(proxy.contains("10.0.0.1"));

        // 8. Directory-Prefix Site Logins
        let logins = render_settings(rich_settings_state(lang, SettingsTab::SiteLogins));
        assert!(logins.contains(r#"data-testid="settings-tab-site-logins""#));
        assert!(logins.contains("builds.corp.example"));
        assert!(logins.contains("/private/builds"));
        assert!(logins.contains("release-bot"));
        assert!(logins.contains("CORP"));
        assert!(logins.contains(r#"data-testid="inp-login-path-prefix""#));

        // 9. 5-Browser Integration (including Opera) & Health Diagnostics
        let diag = render_settings(rich_settings_state(lang, SettingsTab::Diagnostics));
        assert!(diag.contains(r#"data-testid="settings-tab-diagnostics""#));
        assert!(diag.contains(r#"data-testid="health-daemon""#));
        assert!(diag.contains(r#"data-testid="health-ws""#));
        assert!(diag.contains(r#"data-testid="health-ffmpeg""#));
        assert!(diag.contains("ffmpeg 7.1"));
        for slug in ["chrome", "edge", "brave", "opera", "firefox"] {
            assert!(
                diag.contains(&format!(r#"data-testid="browser-row-{slug}""#)),
                "missing browser row for {slug}"
            );
        }
        assert!(diag.contains("Opera"));
        assert!(diag.contains(r#"data-testid="btn-install-all-browsers""#));
    }
}

#[test]
fn ssr_renders_quick_update_banner_and_release_notes_modal_bilingually() {
    use crate::state::ActiveDialog;
    use crate::updater::{UpdateCheckOutcome, UpdateInfo};

    for (lang, preserve_keyword) in [
        (Language::ZhCn, "SQLite"),
        (Language::En, "Safe Upgrade Guarantee"),
    ] {
        let mut st = rich_settings_state(lang, SettingsTab::General);
        let outcome = UpdateCheckOutcome::UpdateAvailable {
            info: UpdateInfo {
                current_version: "0.1.0".into(),
                latest_version: "1.5.0".into(),
                tag_name: "v1.5.0".into(),
                release_name: "ADM v1.5.0".into(),
                release_notes: "- Cross-platform installers\n- Portable mode E2E".into(),
                html_url: "https://github.com/adownloadmanager/adownloadmanager/releases/tag/v1.5.0"
                    .into(),
                published_at: Some("2026-12-12T00:00:00Z".into()),
                asset_name: Some("ADM-1.5.0-macos-arm64.dmg".into()),
                asset_download_url: Some("https://example.com/ADM-1.5.0-macos-arm64.dmg".into()),
                asset_size: Some(18 * 1024 * 1024),
            },
            checked_at_unix: 1_765_000_000,
        };
        let prefs = st.record_update_outcome(outcome, true);
        assert_eq!(prefs.last_update_check_unix, Some(1_765_000_000));
        assert_eq!(st.ui.active_dialog, Some(ActiveDialog::UpdateAvailable));

        let html = render_settings(st.clone());
        assert!(html.contains(r#"data-testid="update-available-banner""#));
        assert!(html.contains(r#"data-testid="btn-settings-open-update""#));
        assert!(html.contains(r#"data-testid="dialog-update-available""#));
        assert!(html.contains(r#"data-testid="update-matched-asset""#));
        assert!(html.contains(r#"data-testid="update-preserve-notice""#));
        assert!(html.contains(r#"data-testid="update-release-notes""#));
        assert!(html.contains(r#"data-testid="btn-update-download""#));
        assert!(html.contains(r#"data-testid="btn-update-open-release""#));
        assert!(html.contains("ADM-1.5.0-macos-arm64.dmg"));
        assert!(html.contains("Cross-platform installers"));
        assert!(html.contains(preserve_keyword));

        // When installer task is downloading, modal displays live progress bar and View in Tasks action
        st.apply_message(MessageBody::TaskList {
            tasks: vec![adm_ipc::TaskStatusDto {
                task_id: "upd-task-1".into(),
                url: "https://example.com/ADM-1.5.0-macos-arm64.dmg".into(),
                filename: "ADM-1.5.0-macos-arm64.dmg".into(),
                output_path: "/tmp/ADM-1.5.0-macos-arm64.dmg".into(),
                category: "Programs".into(),
                queue_id: "main".into(),
                queue_order: 0,
                task_kind: "file".into(),
                downloaded_bytes: 9 * 1024 * 1024,
                total_bytes: Some(18 * 1024 * 1024),
                speed_bps: 2 * 1024 * 1024,
                active_workers: 4,
                total_splits: 4,
                status: "downloading".into(),
                speed_limit_bps: None,
                completion_action: Default::default(),
                created_at: 100,
                last_attempt_at: None,
                retry_count: 0,
                ignore_quota: false,
                force_sync_without_validator: false,
                is_live_recording: false,
                recorded_duration_secs: 0,
                server_last_modified: None,
                referer: None,
                description: Some("ADM Quick Update Installer".into()),
                expected_checksum: None,
                actual_checksum: None,
                checksum_status: None,
                post_process_result: None,
                awaiting_address_refresh: false,
                headers: Default::default(),
                segments: vec![],
                protocol_label: None,
                probe_summary: None,
                trace_logs: vec![],
            }],
        });
        let dl_html = render_settings(st.clone());
        assert!(dl_html.contains(r#"data-testid="update-download-progress""#));
        assert!(dl_html.contains(r#"data-testid="btn-update-view-tasks""#));

        // Once installer completes, modal offers one-click Open Installer & Reveal in Folder buttons
        st.tasks.get_mut("upd-task-1").unwrap().status = "completed".into();
        let done_html = render_settings(st);
        assert!(done_html.contains(r#"data-testid="update-download-progress""#));
        assert!(done_html.contains(r#"data-testid="btn-update-open-installer""#));
        assert!(done_html.contains(r#"data-testid="btn-update-reveal-installer""#));
    }
}
