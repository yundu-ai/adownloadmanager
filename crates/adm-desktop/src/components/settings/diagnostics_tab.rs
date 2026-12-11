use adm_ipc::{AppSettings, MessageBody};
use dioxus::prelude::*;

use super::helpers::{browser_display_name, normalize_five_browser_rows};
use crate::app::IpcHandle;
use crate::i18n::tr;
use crate::icons::{IconActivity, IconCheck, IconGlobe, IconRefresh};
use crate::state::DesktopState;
use crate::window_ops::pick_open_file;

#[component]
pub fn DiagnosticsTab(
    state: Signal<DesktopState>,
    mut draft: Signal<AppSettings>,
    ipc: IpcHandle,
) -> Element {
    let snap_state = state.read();
    let lang = snap_state.ui.language;
    let portable_mode = snap_state.connection.portable_mode;
    let daemon_ver = snap_state.connection.daemon_version.clone();
    let ws_url_fallback = snap_state.connection.ws_url.clone();
    let diag = snap_state.diagnostics.clone();
    drop(snap_state);

    let t = tr(lang).settings;
    let snap = draft.read().clone();
    let data_dir_str = adm_platform::data_dir().display().to_string();

    let daemon_ok = diag.as_ref().is_some_and(|d| d.daemon_ok);
    let ws_ok = diag.as_ref().is_some_and(|d| d.ws_ok);
    let ws_url = diag
        .as_ref()
        .map(|d| d.ws_url.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or(ws_url_fallback);
    let effective_ver = diag
        .as_ref()
        .map(|d| d.daemon_version.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or(daemon_ver);
    let ffmpeg_ok = diag.as_ref().is_some_and(|d| d.ffmpeg_available);
    let ffmpeg_ver = diag
        .as_ref()
        .and_then(|d| d.ffmpeg_version.clone())
        .unwrap_or_default();
    let ffmpeg_path_detected = diag
        .as_ref()
        .and_then(|d| d.ffmpeg_path.clone())
        .unwrap_or_default();
    let ffmpeg_note = diag
        .as_ref()
        .map(|d| d.ffmpeg_capability_note.clone())
        .unwrap_or_default();
    let autostart_enabled = diag
        .as_ref()
        .map(|d| d.autostart_enabled)
        .unwrap_or(snap.autostart_enabled);

    let browsers = normalize_five_browser_rows(diag.as_ref().map(|d| d.native_hosts.as_slice()));

    let ipc_refresh = ipc.clone();
    let ipc_autostart = ipc.clone();
    let ipc_install_all = ipc.clone();

    rsx! {
        div { class: "adm-settings-pane", "data-testid": "settings-tab-diagnostics",
            // 1. Live Health Lights & FFmpeg / Autostart
            section { class: "adm-settings-card",
                div { class: "adm-settings-card-head",
                    h3 { class: "adm-settings-card-title",
                        IconActivity { size: 15 }
                        span { "{t.sec_health}" }
                    }
                    button {
                        class: "adm-btn adm-btn-subtle adm-btn-xs",
                        "data-testid": "btn-refresh-diagnostics",
                        onclick: move |_| ipc_refresh.send(MessageBody::GetDiagnostics),
                        IconRefresh { size: 12 }
                        span { "{t.btn_refresh}" }
                    }
                }

                div { class: "adm-health-grid",
                    div { class: "adm-health-card", "data-testid": "health-daemon",
                        div { class: "adm-health-head",
                            span { "{t.diag_daemon}" }
                            span {
                                class: if daemon_ok { "adm-health-light is-ok" } else { "adm-health-light is-warn" },
                                {if daemon_ok { t.diag_ok } else { t.diag_missing }}
                            }
                        }
                        span { class: "adm-health-detail num",
                            if effective_ver.is_empty() { "adm-daemon" } else { "adm-daemon v{effective_ver}" }
                        }
                    }

                    div { class: "adm-health-card", "data-testid": "health-ws",
                        div { class: "adm-health-head",
                            span { "{t.diag_ws}" }
                            span {
                                class: if ws_ok { "adm-health-light is-ok" } else { "adm-health-light is-warn" },
                                {if ws_ok { t.diag_ok } else { t.diag_missing }}
                            }
                        }
                        span { class: "adm-health-detail num",
                            if ws_url.is_empty() { "ws://127.0.0.1:17890" } else { "{ws_url}" }
                        }
                    }

                    div { class: "adm-health-card", "data-testid": "health-data-dir",
                        div { class: "adm-health-head",
                            span { "{t.diag_data_dir}" }
                            span { class: "adm-health-light is-ok",
                                {if portable_mode { t.diag_portable } else { t.diag_standard }}
                            }
                        }
                        span { class: "adm-health-detail num", title: "{data_dir_str}", "{data_dir_str}" }
                    }

                    div { class: "adm-health-card", "data-testid": "health-ffmpeg",
                        div { class: "adm-health-head",
                            span { "{t.diag_ffmpeg}" }
                            span {
                                class: if ffmpeg_ok { "adm-health-light is-ok" } else { "adm-health-light is-warn" },
                                {if ffmpeg_ok { t.diag_ok } else { t.diag_missing }}
                            }
                        }
                        span { class: "adm-health-detail num", title: "{ffmpeg_path_detected}",
                            if !ffmpeg_ver.is_empty() {
                                "{ffmpeg_ver}"
                            } else if !ffmpeg_path_detected.is_empty() {
                                "{ffmpeg_path_detected}"
                            } else {
                                "PATH auto-detect"
                            }
                        }
                    }
                }

                if !ffmpeg_note.is_empty() {
                    div { class: "adm-info-box", "{ffmpeg_note}" }
                }

                div { class: "adm-field",
                    label { class: "adm-label", "{t.lbl_ffmpeg_path}" }
                    div { class: "adm-input-row",
                        input {
                            class: "adm-input num",
                            r#type: "text",
                            placeholder: "/usr/local/bin/ffmpeg",
                            "data-testid": "inp-ffmpeg-path",
                            value: "{snap.ffmpeg_path}",
                            oninput: move |evt| draft.write().ffmpeg_path = evt.value(),
                        }
                        button {
                            class: "adm-btn adm-btn-subtle",
                            onclick: move |_| {
                                if let Some(p) = pick_open_file(t.lbl_ffmpeg_path, "FFmpeg", &[]) {
                                    draft.write().ffmpeg_path = p.display().to_string();
                                }
                            },
                            "{t.btn_browse}"
                        }
                        if !snap.ffmpeg_path.trim().is_empty() {
                            button {
                                class: "adm-btn adm-btn-subtle",
                                onclick: move |_| draft.write().ffmpeg_path.clear(),
                                "{t.btn_clear}"
                            }
                        }
                    }
                }

                label { class: "adm-check-label",
                    input {
                        r#type: "checkbox",
                        "data-testid": "chk-autostart",
                        checked: autostart_enabled,
                        onchange: move |evt| {
                            let enabled = evt.checked();
                            draft.write().autostart_enabled = enabled;
                            ipc_autostart.send(MessageBody::SetAutostart { enabled });
                        },
                    }
                    span { "{t.lbl_autostart}" }
                }
            }

            // 2. All 5 Browsers (Chrome / Edge / Brave / Opera / Firefox) Native Messaging Host
            section { class: "adm-settings-card", "data-testid": "sec-browsers-native-host",
                div { class: "adm-settings-card-head",
                    div {
                        h3 { class: "adm-settings-card-title",
                            IconGlobe { size: 15 }
                            span { "{t.sec_browsers}" }
                        }
                        p { class: "adm-settings-card-desc", "{t.sec_browsers_desc}" }
                    }
                    button {
                        class: "adm-btn adm-btn-primary",
                        "data-testid": "btn-install-all-browsers",
                        onclick: move |_| {
                            let ext_id = {
                                let raw = draft.read().chrome_extension_id.trim().to_string();
                                (!raw.is_empty()).then_some(raw)
                            };
                            ipc_install_all.send(MessageBody::InstallNativeHost {
                                browser: "all".into(),
                                extension_id: ext_id,
                            });
                        },
                        IconCheck { size: 14 }
                        span { "{t.btn_install_all}" }
                    }
                }

                div { class: "adm-field",
                    label { class: "adm-label", "{t.lbl_ext_id}" }
                    input {
                        class: "adm-input num",
                        r#type: "text",
                        placeholder: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                        "data-testid": "inp-chrome-ext-id",
                        value: "{snap.chrome_extension_id}",
                        oninput: move |evt| draft.write().chrome_extension_id = evt.value(),
                    }
                }

                div { class: "adm-rule-list", "data-testid": "browsers-status-list",
                    for row in browsers.into_iter() {
                        {
                            let slug = row.browser.clone();
                            let display_name = browser_display_name(&slug);
                            let slug_install = slug.clone();
                            let slug_uninstall = slug.clone();
                            let ipc_in = ipc.clone();
                            let ipc_un = ipc.clone();
                            rsx! {
                                div {
                                    key: "browser-{slug}",
                                    class: "adm-browser-row",
                                    "data-testid": "browser-row-{slug}",
                                    div { class: "adm-browser-info",
                                        div { class: "adm-rule-title-line",
                                            span { "{display_name}" }
                                            span {
                                                class: if row.installed {
                                                    "adm-health-light is-ok"
                                                } else {
                                                    "adm-health-light is-warn"
                                                },
                                                {if row.installed { t.browser_installed } else { t.browser_not_installed }}
                                            }
                                        }
                                        span { class: "adm-rule-meta num", title: "{row.manifest_path}",
                                            if row.manifest_path.is_empty() { "—" } else { "{row.manifest_path}" }
                                        }
                                    }
                                    div { class: "adm-rule-actions",
                                        button {
                                            class: "adm-btn adm-btn-subtle adm-btn-xs",
                                            "data-testid": "btn-install-{slug}",
                                            onclick: move |_| {
                                                let ext_id = {
                                                    let raw = draft.read().chrome_extension_id.trim().to_string();
                                                    (!raw.is_empty()).then_some(raw)
                                                };
                                                ipc_in.send(MessageBody::InstallNativeHost {
                                                    browser: slug_install.clone(),
                                                    extension_id: ext_id,
                                                });
                                            },
                                            "{t.btn_install}"
                                        }
                                        button {
                                            class: "adm-btn adm-btn-subtle adm-btn-xs",
                                            "data-testid": "btn-uninstall-{slug}",
                                            onclick: move |_| {
                                                ipc_un.send(MessageBody::UninstallNativeHost {
                                                    browser: slug_uninstall.clone(),
                                                });
                                            },
                                            "{t.btn_uninstall}"
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
