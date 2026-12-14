//! Full responsive cross-platform Mobile Shell (iOS, Android & HarmonyOS NEXT)
//! built on Dioxus 0.7 and the official ADM Forest & Pale-Lime Workbench design system.

use std::collections::HashMap;

use adm_ipc::{MessageBody, RemuxBackendPreference};
use dioxus::prelude::*;

use crate::components::workbench::WorkbenchPanel;
use crate::format::format_speed;
use crate::state::{MobileTab, WorkbenchAppState};
use crate::transport::TransportHandle;
use crate::{MOBILE_CSS, TELEMETRY_CSS, TOKENS_CSS, WORKBENCH_CSS};

#[component]
pub fn MobileShellRoot(mut state: Signal<WorkbenchAppState>, ipc: TransportHandle) -> Element {
    let mut url_input = use_signal(String::new);
    let mut filename_input = use_signal(String::new);

    let snap = state.read().clone();
    let theme_attr = if snap.dark_theme { "dark" } else { "light" };
    let zh = snap.zh_cn;
    let visible = snap.visible_tasks();
    let total_speed = snap.total_speed_bps();
    let total_conns = snap.total_active_connections();
    let active_tab = snap.active_tab;

    let ipc_wb = ipc.clone();
    let ipc_add = ipc.clone();
    let ipc_settings = ipc.clone();

    rsx! {
        style { dangerous_inner_html: "{TOKENS_CSS}" }
        style { dangerous_inner_html: "{WORKBENCH_CSS}" }
        style { dangerous_inner_html: "{TELEMETRY_CSS}" }
        style { dangerous_inner_html: "{MOBILE_CSS}" }
        div {
            class: "adm-mobile-shell",
            "data-testid": "adm-mobile-shell",
            "data-theme": "{theme_attr}",
            "data-platform": "{snap.platform_tag}",
            header { class: "adm-mobile-topbar",
                div { class: "adm-mobile-brand",
                    span { class: "adm-mobile-brand-mark", "aria-hidden": "true" }
                    span { "{snap.app_label}" }
                }
                span { class: "adm-wb-telemetry-pill", "data-testid": "mobile-telemetry-pill",
                    i { class: "adm-wb-live-dot", "aria-hidden": "true" }
                    "{total_conns} conn · {format_speed(total_speed)}"
                }
            }

            if let Some(ref msg) = snap.notice {
                div { class: "adm-wb-probe-bar",
                    span { class: "adm-wb-probe-prompt", "!" }
                    span { "{msg}" }
                    button {
                        r#type: "button",
                        class: "adm-wb-btn",
                        style: "margin-left: auto; height: 22px; padding: 0 7px;",
                        onclick: move |_| state.write().notice = None,
                        "×"
                    }
                }
            }

            main { class: "adm-mobile-content",
                match active_tab {
                    MobileTab::Queue => rsx! {
                        WorkbenchPanel {
                            app_label: snap.app_label.clone(),
                            endpoint_label: snap.endpoint_label.clone(),
                            tasks: visible,
                            selected_id: snap.selected_task_id.clone(),
                            search_query: snap.search_query.clone(),
                            total_speed_bps: total_speed,
                            total_connections: total_conns,
                            zh_cn: zh,
                            mobile_detail_open: snap.mobile_detail_open,
                            show_chrome: true,
                            show_table_switch: false,
                            ipc: ipc_wb,
                            on_select: move |tid: String| {
                                let mut st = state.write();
                                st.selected_task_id = Some(tid);
                                st.mobile_detail_open = true;
                            },
                            on_search: move |q: String| {
                                state.write().search_query = q;
                            },
                            on_mobile_back: move |_| {
                                state.write().mobile_detail_open = false;
                            },
                            on_new_download: move |_| {
                                state.write().active_tab = MobileTab::Add;
                            },
                            on_open_inspector: None,
                            on_switch_to_table: None,
                        }
                    },
                    MobileTab::Add => rsx! {
                        div { class: "adm-mobile-pane", "data-testid": "mobile-add-pane",
                            div { class: "adm-mobile-form-card",
                                strong {
                                    if zh { "新建多段下载 / HLS·DASH 媒体流" } else { "New Download / HLS·DASH Stream" }
                                }
                                input {
                                    class: "adm-mobile-input",
                                    r#type: "url",
                                    placeholder: "https://... (.tar.xz / .mp4 / .m3u8 / .mpd)",
                                    value: "{url_input}",
                                    oninput: move |e| url_input.set(e.value()),
                                }
                                input {
                                    class: "adm-mobile-input",
                                    r#type: "text",
                                    placeholder: if zh { "可选：自定义保存文件名" } else { "Optional: custom filename" },
                                    value: "{filename_input}",
                                    oninput: move |e| filename_input.set(e.value()),
                                }
                                button {
                                    r#type: "button",
                                    class: "adm-wb-btn is-primary",
                                    "data-testid": "mobile-btn-submit-download",
                                    onclick: move |_| {
                                        let raw_url = url_input.read().trim().to_string();
                                        if raw_url.is_empty() {
                                            return;
                                        }
                                        let custom_name = {
                                            let v = filename_input.read().trim().to_string();
                                            (!v.is_empty()).then_some(v)
                                        };
                                        let lower = raw_url.to_ascii_lowercase();
                                        let is_stream = lower.contains(".m3u8") || lower.contains(".mpd");
                                        if is_stream {
                                            ipc_add.send_and_refresh_tasks(MessageBody::DownloadMedia {
                                                manifest_url: raw_url,
                                                filename: custom_name,
                                                headers: HashMap::new(),
                                                remux_backend: RemuxBackendPreference::Auto,
                                                selection: None,
                                                proxy_override: None,
                                                save_dir: None,
                                                queue_id: None,
                                                start_now: Some(true),
                                                completion_action: None,
                                            });
                                        } else {
                                            ipc_add.send_and_refresh_tasks(MessageBody::DownloadFile {
                                                url: raw_url,
                                                filename: custom_name,
                                                headers: HashMap::new(),
                                                max_connections: Some(state.read().settings.default_max_connections),
                                                speed_limit_bps: None,
                                                conflict_policy: None,
                                                method: None,
                                                post_body_b64: None,
                                                expected_checksum: None,
                                                proxy_override: None,
                                                save_dir: None,
                                                queue_id: None,
                                                start_now: Some(true),
                                                completion_action: None,
                                            });
                                        }
                                        url_input.set(String::new());
                                        filename_input.set(String::new());
                                        let mut st = state.write();
                                        st.active_tab = MobileTab::Queue;
                                        st.mobile_detail_open = false;
                                    },
                                    if zh { "开始 8 路并发下载" } else { "Start 8-conn Download" }
                                }
                            }
                        }
                    },
                    MobileTab::Settings => {
                        let conns = snap.settings.default_max_connections;
                        let wasm_note = if snap.wasm_runtime_enabled {
                            "oxc + boa_engine + wasmtime WIT"
                        } else {
                            "oxc + boa_engine (zero-JIT mobile safe)"
                        };
                        rsx! {
                            div { class: "adm-mobile-pane", "data-testid": "mobile-settings-pane",
                                div { class: "adm-mobile-form-card",
                                    strong { if zh { "外观与语言" } else { "Appearance & Language" } }
                                    div { class: "adm-wb-actions",
                                        button {
                                            r#type: "button",
                                            class: "adm-wb-btn",
                                            onclick: move |_| {
                                                let mut st = state.write();
                                                st.dark_theme = !st.dark_theme;
                                            },
                                            if snap.dark_theme {
                                                if zh { "深森绿暗色" } else { "Forest Dark" }
                                            } else if zh {
                                                "浅色模式"
                                            } else {
                                                "Light"
                                            }
                                        }
                                        button {
                                            r#type: "button",
                                            class: "adm-wb-btn",
                                            onclick: move |_| {
                                                let mut st = state.write();
                                                st.zh_cn = !st.zh_cn;
                                            },
                                            if zh { "中文 / EN" } else { "EN / 中文" }
                                        }
                                    }
                                }
                                div { class: "adm-mobile-form-card",
                                    strong { if zh { "下载并发连接数" } else { "Default Connections" } }
                                    div { class: "adm-wb-actions",
                                        for n in [4usize, 8, 12, 16] {
                                            {
                                                let cls = if conns == n { "adm-wb-btn is-primary" } else { "adm-wb-btn" };
                                                let ipc_c = ipc_settings.clone();
                                                rsx! {
                                                    button {
                                                        key: "conn-{n}",
                                                        r#type: "button",
                                                        class: "{cls}",
                                                        onclick: move |_| {
                                                            let next = {
                                                                let mut st = state.write();
                                                                st.settings.default_max_connections = n;
                                                                st.settings.clone()
                                                            };
                                                            ipc_c.send(MessageBody::UpdateSettings { settings: next });
                                                        },
                                                        "{n} conn"
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                div { class: "adm-wb-terminal",
                                    span { class: "adm-wb-log-line",
                                        b { class: "adm-wb-log-prefix", "$" }
                                        span { "runtime  {snap.platform_tag} · {snap.endpoint_label}" }
                                    }
                                    span { class: "adm-wb-log-line",
                                        b { class: "adm-wb-log-prefix", "$" }
                                        span { "media    pure-Rust ts_to_mp4 + fMP4 muxer (0 FFmpeg)" }
                                    }
                                    span { class: "adm-wb-log-line",
                                        b { class: "adm-wb-log-prefix", "$" }
                                        span { "plugins  {snap.plugin_count} loaded · {wasm_note}" }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            nav { class: "adm-mobile-tabbar", "data-testid": "mobile-tabbar",
                button {
                    r#type: "button",
                    class: if active_tab == MobileTab::Queue { "adm-mobile-tab is-active" } else { "adm-mobile-tab" },
                    onclick: move |_| state.write().active_tab = MobileTab::Queue,
                    if zh { "任务队列" } else { "Queue" }
                }
                button {
                    r#type: "button",
                    class: if active_tab == MobileTab::Add { "adm-mobile-tab is-active" } else { "adm-mobile-tab" },
                    onclick: move |_| state.write().active_tab = MobileTab::Add,
                    if zh { "+ 新建" } else { "+ New" }
                }
                button {
                    r#type: "button",
                    class: if active_tab == MobileTab::Settings { "adm-mobile-tab is-active" } else { "adm-mobile-tab" },
                    onclick: move |_| state.write().active_tab = MobileTab::Settings,
                    if zh { "设置" } else { "Settings" }
                }
            }
        }
    }
}
