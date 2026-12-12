use adm_ipc::batch_io::normalize_url_for_dedup;
use adm_ipc::MessageBody;
use dioxus::desktop::DesktopContext;
use dioxus::html::HasFileData;
use dioxus::prelude::*;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

use crate::i18n::tr;
use crate::icons::{IconClipboard, IconTarget, IconX};
use crate::native_ops::{
    extract_urls_from_drop_parts, extract_urls_from_drop_text, extract_urls_from_link_file,
};
use crate::window_ops::read_clipboard_text;
use crate::windows::{
    use_child_window_state, WindowBridge, WindowHostCommand, WindowKey, WindowShell,
};

#[derive(Clone, PartialEq)]
enum DropFeedback {
    Idle,
    Captured(usize),
    NoValidUrl,
}

#[derive(Clone, Copy, PartialEq)]
struct QuickMenuPos {
    x: f32,
    y: f32,
}

#[component]
pub fn DropTargetWindow(bridge: WindowBridge) -> Element {
    let state = use_child_window_state(&bridge, WindowKey::DropTarget);
    let desktop_opt = use_hook(try_consume_context::<DesktopContext>);
    let ipc = bridge.ipc();

    let mut drag_over = use_signal(|| false);
    let mut url_input = use_signal(String::new);
    let mut feedback = use_signal(|| DropFeedback::Idle);
    let mut feedback_seq = use_signal(|| 0u64);
    let mut ctx_menu = use_signal(|| Option::<QuickMenuPos>::None);

    let snap = state.read();
    let lang = snap.ui.language;
    let limiter_enabled = snap.settings.speed_limiter_enabled;
    drop(snap);

    let s = tr(lang);
    let w = s.windows;

    let zone_class = match (
        *drag_over.read(),
        matches!(*feedback.read(), DropFeedback::Captured(_)),
    ) {
        (true, _) => "adm-drop-zone is-drag-over",
        (false, true) => "adm-drop-zone is-captured",
        (false, false) => "adm-drop-zone",
    };

    let desktop_drag = desktop_opt.clone();
    let bridge_hide = bridge.clone();
    let bridge_ctx_lim = bridge.clone();
    let bridge_ctx_main = bridge.clone();
    let bridge_ctx_hide = bridge.clone();
    let ipc_drop = ipc.clone();
    let ipc_paste_btn = ipc.clone();
    let ipc_paste_key = ipc.clone();
    let ipc_submit = ipc.clone();
    let ipc_enter = ipc.clone();

    let mut emit_urls = move |urls: Vec<String>, client: &crate::app::IpcHandle| {
        let mut seen = HashSet::new();
        let mut count = 0usize;
        for url in urls {
            let key = normalize_url_for_dedup(&url);
            if key.is_empty() || !seen.insert(key) {
                continue;
            }
            client.send(MessageBody::OfferDownload {
                browser_download_id: None,
                url,
                final_url: None,
                filename: None,
                mime: None,
                file_size: None,
                referer: None,
                cookies: None,
                user_agent: None,
                headers: HashMap::new(),
                method: Some("GET".to_string()),
                post_body_b64: None,
                proxy_override: None,
                media_selection: None,
                remux_backend: None,
            });
            count += 1;
        }

        let seq = feedback_seq.read().wrapping_add(1);
        feedback_seq.set(seq);
        if count > 0 {
            feedback.set(DropFeedback::Captured(count));
        } else {
            feedback.set(DropFeedback::NoValidUrl);
        }
        spawn(async move {
            tokio::time::sleep(Duration::from_millis(1600)).await;
            if *feedback_seq.read() == seq {
                feedback.set(DropFeedback::Idle);
            }
        });
    };

    rsx! {
        WindowShell { state, testid: "window-drop-target", compact: true,
            div {
                class: "adm-drop-inner",
                tabindex: "0",
                onclick: move |_| {
                    if ctx_menu.read().is_some() {
                        ctx_menu.set(None);
                    }
                },
                oncontextmenu: move |evt| {
                    evt.prevent_default();
                    let coords = evt.client_coordinates();
                    ctx_menu.set(Some(QuickMenuPos {
                        x: (coords.x as f32).clamp(6.0, 66.0),
                        y: (coords.y as f32).clamp(24.0, 74.0),
                    }));
                },
                onkeydown: move |evt| {
                    let mods = evt.modifiers();
                    if evt.key() == Key::Escape {
                        ctx_menu.set(None);
                    } else if (mods.ctrl() || mods.meta())
                        && matches!(evt.key(), Key::Character(ref c) if c.eq_ignore_ascii_case("v"))
                    {
                        evt.prevent_default();
                        if let Some(txt) = read_clipboard_text() {
                            emit_urls(extract_urls_from_drop_text(&txt), &ipc_paste_key);
                        }
                    }
                },

                // Compact Draggable Top Bar
                div {
                    class: "adm-drop-topbar",
                    "data-testid": "drop-target-topbar",
                    onmousedown: move |_| {
                        if let Some(ref desktop) = desktop_drag {
                            desktop.drag();
                        }
                    },
                    span { class: "adm-drop-brand",
                        span { class: "adm-drop-dot" }
                        span { "{w.drop_title}" }
                    }
                    button {
                        class: "adm-mini-btn",
                        title: "{w.drop_ctx_hide}",
                        "data-testid": "btn-drop-hide",
                        onmousedown: move |evt| evt.stop_propagation(),
                        onclick: move |_| {
                            bridge_hide.send_host(WindowHostCommand::HideDropTarget);
                        },
                        IconX { size: 11 }
                    }
                }

                // HTML5 & Native File Drop Zone
                div {
                    class: "{zone_class}",
                    "data-testid": "drop-target-zone",
                    ondragover: move |evt| {
                        evt.prevent_default();
                        if !*drag_over.read() {
                            drag_over.set(true);
                        }
                    },
                    ondragleave: move |_| {
                        drag_over.set(false);
                    },
                    ondrop: move |evt| {
                        evt.prevent_default();
                        drag_over.set(false);
                        let dt = evt.data_transfer();
                        let uri_list = dt.get_data("text/uri-list");
                        let html = dt.get_data("text/html");
                        let plain = dt.get_data("text/plain");
                        let mut collected = extract_urls_from_drop_parts(
                            uri_list.as_deref(),
                            html.as_deref(),
                            plain.as_deref(),
                        );
                        for file in evt.files() {
                            if let Ok(file_urls) = extract_urls_from_link_file(&file.path()) {
                                collected.extend(file_urls);
                            }
                        }
                        emit_urls(collected, &ipc_drop);
                    },
                    span { class: "adm-drop-icon", IconTarget { size: 20 } }
                    match *feedback.read() {
                        DropFeedback::Captured(n) => rsx! {
                            span { class: "adm-drop-feedback num", "data-testid": "drop-feedback",
                                "{w.drop_captured_prefix} +{n}"
                            }
                        },
                        DropFeedback::NoValidUrl => rsx! {
                            span { class: "adm-drop-feedback is-warn", "{w.drop_no_url_notice}" }
                        },
                        DropFeedback::Idle => rsx! {
                            span { class: "adm-drop-hint",
                                if *drag_over.read() { "{w.drop_active_hint}" } else { "{w.drop_idle_hint}" }
                            }
                        },
                    }
                }

                // Inline URL Quick-Submit + Clipboard Paste Row
                div { class: "adm-drop-quickbar",
                    input {
                        class: "adm-drop-input",
                        r#type: "text",
                        "data-testid": "drop-url-input",
                        placeholder: "{w.drop_url_placeholder}",
                        value: "{url_input}",
                        oninput: move |evt| url_input.set(evt.value()),
                        onkeydown: move |evt| {
                            if evt.key() == Key::Enter {
                                evt.stop_propagation();
                                let raw = url_input.read().clone();
                                let urls = extract_urls_from_drop_text(&raw);
                                if !urls.is_empty() {
                                    url_input.set(String::new());
                                }
                                emit_urls(urls, &ipc_enter);
                            } else {
                                evt.stop_propagation();
                            }
                        },
                    }
                    button {
                        class: "adm-drop-mini-btn is-primary",
                        "data-testid": "btn-drop-submit",
                        onclick: move |_| {
                            let raw = url_input.read().clone();
                            let urls = extract_urls_from_drop_text(&raw);
                            if !urls.is_empty() {
                                url_input.set(String::new());
                            }
                            emit_urls(urls, &ipc_submit);
                        },
                        "{w.drop_submit_btn}"
                    }
                    button {
                        class: "adm-drop-mini-btn",
                        title: "{w.drop_paste_btn}",
                        "data-testid": "btn-drop-paste",
                        onclick: move |_| {
                            let txt = read_clipboard_text().unwrap_or_default();
                            emit_urls(extract_urls_from_drop_text(&txt), &ipc_paste_btn);
                        },
                        IconClipboard { size: 11 }
                    }
                }

                // Compact Right-Click Quick Menu
                if let Some(pos) = *ctx_menu.read() {
                    div {
                        class: "adm-drop-ctx-menu",
                        "data-testid": "drop-context-menu",
                        style: "left: {pos.x}px; top: {pos.y}px;",
                        onclick: move |evt| evt.stop_propagation(),
                        button {
                            class: "adm-drop-ctx-item",
                            "data-testid": "drop-ctx-limiter",
                            onclick: move |_| {
                                bridge_ctx_lim.send_host(WindowHostCommand::ToggleSpeedLimiter);
                                ctx_menu.set(None);
                            },
                            span { "{w.drop_ctx_toggle_limiter}" }
                            if limiter_enabled {
                                span { class: "adm-badge-ok", "ON" }
                            }
                        }
                        button {
                            class: "adm-drop-ctx-item",
                            "data-testid": "drop-ctx-show-main",
                            onclick: move |_| {
                                bridge_ctx_main.send_host(WindowHostCommand::FocusMainWindow);
                                ctx_menu.set(None);
                            },
                            span { "{w.drop_ctx_show_main}" }
                        }
                        button {
                            class: "adm-drop-ctx-item",
                            "data-testid": "drop-ctx-hide",
                            onclick: move |_| {
                                bridge_ctx_hide.send_host(WindowHostCommand::HideDropTarget);
                                ctx_menu.set(None);
                            },
                            span { "{w.drop_ctx_hide}" }
                        }
                    }
                }
            }
        }
    }
}
