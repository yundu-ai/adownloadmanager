//! Full responsive cross-platform Mobile Shell (iOS, Android & HarmonyOS NEXT)
//! built on Dioxus 0.7 and the official ADM Forest & Pale-Lime Workbench design system.

use std::collections::HashMap;

use adm_ipc::{MessageBody, RemuxBackendPreference};
use dioxus::prelude::*;

use crate::components::workbench::WorkbenchPanel;
use crate::format::format_speed;
use crate::state::{MobileTab, WorkbenchAppState};
use crate::transport::TransportHandle;
use crate::TAILWIND_CSS;

const MOBILE_BTN: &str = "inline-flex items-center justify-center gap-[6px] h-[30px] px-[11px] rounded-md border border-terminal-border bg-card/70 text-terminal-foreground font-mono text-[12px] font-medium cursor-pointer transition-[background,border-color] duration-140 ease-out hover:bg-accent hover:border-[color-mix(in_oklch,var(--primary)_40%,var(--terminal-border))]";
const MOBILE_BTN_PRIMARY: &str = "inline-flex items-center justify-center gap-[6px] h-[30px] px-[11px] rounded-md border border-transparent bg-primary text-primary-foreground font-mono text-[12px] font-semibold cursor-pointer transition-[background,border-color] duration-140 ease-out hover:bg-[color-mix(in_oklch,var(--primary)_88%,white)]";
const MOBILE_INPUT: &str = "w-full h-[38px] px-[11px] rounded-md border border-input bg-background text-foreground font-mono text-[12.5px]";
const MOBILE_FORM_CARD: &str = "flex flex-col gap-[10px] p-[14px] rounded-xl border border-terminal-border bg-[color-mix(in_oklch,var(--card)_74%,var(--terminal))]";
const MOBILE_TAB: &str = "flex flex-col items-center justify-center gap-[3px] px-[6px] py-[9px] border-0 bg-transparent text-terminal-muted font-mono text-[11px] cursor-pointer";
const MOBILE_TAB_ACTIVE: &str = "flex flex-col items-center justify-center gap-[3px] px-[6px] py-[9px] border-0 bg-transparent text-primary font-mono text-[11px] font-semibold cursor-pointer";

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
        style { dangerous_inner_html: "{TAILWIND_CSS}" }
        div {
            class: "flex flex-col h-dvh w-screen overflow-hidden bg-terminal text-foreground font-sans pt-[env(safe-area-inset-top,0px)]",
            "data-testid": "adm-mobile-shell",
            "data-theme": "{theme_attr}",
            "data-platform": "{snap.platform_tag}",
            header { class: "shrink-0 flex items-center justify-between gap-[10px] px-[14px] py-[10px] border-b border-terminal-border bg-[color-mix(in_oklch,var(--card)_86%,var(--terminal))]",
                div { class: "flex items-center gap-2 font-mono text-[13px] font-semibold",
                    span {
                        class: "w-[10px] h-[10px] rotate-45 rounded-[2px] bg-brand-rust",
                        "aria-hidden": "true",
                    }
                    span { "{snap.app_label}" }
                }
                span {
                    class: "inline-flex items-center gap-[7px] font-mono text-[12px] tabular-nums text-primary whitespace-nowrap",
                    "data-testid": "mobile-telemetry-pill",
                    i {
                        class: "w-[6px] h-[6px] rounded-full bg-primary animate-[adm-wb-pulse_1.8s_ease-in-out_infinite] motion-reduce:animate-none in-data-[reduced-motion=true]:animate-none",
                        "aria-hidden": "true",
                    }
                    "{total_conns} conn · {format_speed(total_speed)}"
                }
            }

            if let Some(ref msg) = snap.notice {
                div { class: "flex items-center gap-[7px] px-3 py-2 rounded-md border border-terminal-border bg-foreground/5 font-mono text-[12px] text-terminal-foreground overflow-hidden",
                    span { class: "text-primary font-semibold select-none", "!" }
                    span { "{msg}" }
                    button {
                        r#type: "button",
                        class: "ml-auto inline-flex items-center justify-center gap-[6px] h-[22px] px-[7px] rounded-md border border-terminal-border bg-card/70 text-terminal-foreground font-mono text-[12px] font-medium cursor-pointer transition-[background,border-color] duration-140 ease-out hover:bg-accent hover:border-[color-mix(in_oklch,var(--primary)_40%,var(--terminal-border))]",
                        onclick: move |_| state.write().notice = None,
                        "×"
                    }
                }
            }

            main { class: "flex-1 min-h-0 flex flex-col overflow-hidden",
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
                        div {
                            class: "flex-1 min-h-0 overflow-y-auto px-[14px] py-4 flex flex-col gap-[14px]",
                            "data-testid": "mobile-add-pane",
                            div { class: "{MOBILE_FORM_CARD}",
                                strong {
                                    if zh { "新建多段下载 / HLS·DASH 媒体流" } else { "New Download / HLS·DASH Stream" }
                                }
                                input {
                                    class: "{MOBILE_INPUT}",
                                    r#type: "url",
                                    placeholder: "https://... (.tar.xz / .mp4 / .m3u8 / .mpd)",
                                    value: "{url_input}",
                                    oninput: move |e| url_input.set(e.value()),
                                }
                                input {
                                    class: "{MOBILE_INPUT}",
                                    r#type: "text",
                                    placeholder: if zh { "可选：自定义保存文件名" } else { "Optional: custom filename" },
                                    value: "{filename_input}",
                                    oninput: move |e| filename_input.set(e.value()),
                                }
                                button {
                                    r#type: "button",
                                    class: "{MOBILE_BTN_PRIMARY}",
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
                            div {
                                class: "flex-1 min-h-0 overflow-y-auto px-[14px] py-4 flex flex-col gap-[14px]",
                                "data-testid": "mobile-settings-pane",
                                div { class: "{MOBILE_FORM_CARD}",
                                    strong { if zh { "外观与语言" } else { "Appearance & Language" } }
                                    div { class: "inline-flex flex-wrap items-center gap-2",
                                        button {
                                            r#type: "button",
                                            class: "{MOBILE_BTN}",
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
                                            class: "{MOBILE_BTN}",
                                            onclick: move |_| {
                                                let mut st = state.write();
                                                st.zh_cn = !st.zh_cn;
                                            },
                                            if zh { "中文 / EN" } else { "EN / 中文" }
                                        }
                                    }
                                }
                                div { class: "{MOBILE_FORM_CARD}",
                                    strong { if zh { "下载并发连接数" } else { "Default Connections" } }
                                    div { class: "inline-flex flex-wrap items-center gap-2",
                                        for n in [4usize, 8, 12, 16] {
                                            {
                                                let cls = if conns == n { MOBILE_BTN_PRIMARY } else { MOBILE_BTN };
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
                                div { class: "flex flex-col gap-[6px] px-[14px] py-[13px] rounded-lg border border-terminal-border bg-[color-mix(in_oklch,var(--background)_82%,var(--terminal))] font-mono text-[12px] leading-[1.55] text-terminal-foreground min-h-[112px]",
                                    span { class: "flex gap-2 items-baseline",
                                        b { class: "text-primary font-[650] select-none shrink-0", "$" }
                                        span { "runtime  {snap.platform_tag} · {snap.endpoint_label}" }
                                    }
                                    span { class: "flex gap-2 items-baseline",
                                        b { class: "text-primary font-[650] select-none shrink-0", "$" }
                                        span { "media    pure-Rust ts_to_mp4 + fMP4 muxer (0 FFmpeg)" }
                                    }
                                    span { class: "flex gap-2 items-baseline",
                                        b { class: "text-primary font-[650] select-none shrink-0", "$" }
                                        span { "plugins  {snap.plugin_count} loaded · {wasm_note}" }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            nav {
                class: "shrink-0 grid grid-cols-3 border-t border-terminal-border bg-[color-mix(in_oklch,var(--card)_88%,var(--terminal))] pb-[env(safe-area-inset-bottom,0px)]",
                "data-testid": "mobile-tabbar",
                button {
                    r#type: "button",
                    class: if active_tab == MobileTab::Queue { MOBILE_TAB_ACTIVE } else { MOBILE_TAB },
                    onclick: move |_| state.write().active_tab = MobileTab::Queue,
                    if zh { "任务队列" } else { "Queue" }
                }
                button {
                    r#type: "button",
                    class: if active_tab == MobileTab::Add { MOBILE_TAB_ACTIVE } else { MOBILE_TAB },
                    onclick: move |_| state.write().active_tab = MobileTab::Add,
                    if zh { "+ 新建" } else { "+ New" }
                }
                button {
                    r#type: "button",
                    class: if active_tab == MobileTab::Settings { MOBILE_TAB_ACTIVE } else { MOBILE_TAB },
                    onclick: move |_| state.write().active_tab = MobileTab::Settings,
                    if zh { "设置" } else { "Settings" }
                }
            }
        }
    }
}
