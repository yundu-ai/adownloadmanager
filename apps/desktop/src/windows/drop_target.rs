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
        (true, _) => "mx-2 mb-1 mt-1.5 flex min-h-0 flex-1 flex-col items-center justify-center gap-1 rounded-md border-[1.5px] border-dashed border-primary bg-accent-soft px-2 py-1.5 text-center ring-[3px] ring-accent-soft animate-pulse transition-all duration-150",
        (false, true) => "mx-2 mb-1 mt-1.5 flex min-h-0 flex-1 flex-col items-center justify-center gap-1 rounded-md border-[1.5px] border-dashed border-status-success bg-accent-soft px-2 py-1.5 text-center scale-[1.01] transition-all duration-150",
        (false, false) => "mx-2 mb-1 mt-1.5 flex min-h-0 flex-1 flex-col items-center justify-center gap-1 rounded-md border-[1.5px] border-dashed border-muted-foreground/45 bg-sidebar px-2 py-1.5 text-center transition-all duration-150",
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
            client.send(MessageBody::OfferDownload(adm_ipc::OfferDownloadRequest {
                url,
                headers: HashMap::new(),
                method: Some("GET".to_string()),
                ..Default::default()
            }));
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
                class: "flex min-h-0 flex-1 flex-col outline-none",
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
                    class: "flex h-[26px] shrink-0 cursor-grab items-center justify-between gap-1.5 border-b border-border bg-sidebar px-2 active:cursor-grabbing",
                    "data-testid": "drop-target-topbar",
                    onmousedown: move |_| {
                        if let Some(ref desktop) = desktop_drag {
                            desktop.drag();
                        }
                    },
                    span { class: "inline-flex items-center gap-[5px] text-[11px] font-semibold",
                        span { class: "h-[7px] w-[7px] rounded-full bg-primary" }
                        span { "{w.drop_title}" }
                    }
                    button {
                        class: "inline-flex h-[22px] w-[22px] shrink-0 items-center justify-center rounded border border-border bg-card p-0 text-xs leading-none text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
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
                    span { class: "inline-flex text-primary", IconTarget { size: 20 } }
                    match *feedback.read() {
                        DropFeedback::Captured(n) => rsx! {
                            span { class: "text-[10.5px] font-semibold text-status-success num", "data-testid": "drop-feedback",
                                "{w.drop_captured_prefix} +{n}"
                            }
                        },
                        DropFeedback::NoValidUrl => rsx! {
                            span { class: "text-[10.5px] font-semibold text-status-warning", "{w.drop_no_url_notice}" }
                        },
                        DropFeedback::Idle => rsx! {
                            span { class: "text-[10.5px] leading-[1.3] text-muted-foreground",
                                if *drag_over.read() { "{w.drop_active_hint}" } else { "{w.drop_idle_hint}" }
                            }
                        },
                    }
                }

                // Inline URL Quick-Submit + Clipboard Paste Row
                div { class: "flex shrink-0 items-center gap-1 px-2 pb-[7px] pt-1",
                    input {
                        class: "h-6 min-w-0 flex-1 rounded border border-input bg-background px-1.5 text-[11px] text-foreground focus:border-primary focus:outline-none",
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
                        class: "inline-flex h-6 shrink-0 items-center gap-[3px] rounded border border-primary bg-primary px-1.5 text-[10.5px] font-semibold text-primary-foreground transition-colors hover:bg-primary/90",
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
                        class: "inline-flex h-6 shrink-0 items-center gap-[3px] rounded border border-border bg-sidebar px-1.5 text-[10.5px] font-semibold text-foreground transition-colors hover:bg-accent",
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
                        class: "fixed z-60 flex min-w-[148px] flex-col gap-0.5 rounded-md border border-border bg-popover p-1 text-popover-foreground shadow-lg",
                        "data-testid": "drop-context-menu",
                        style: "left: {pos.x}px; top: {pos.y}px;",
                        onclick: move |evt| evt.stop_propagation(),
                        button {
                            class: "flex w-full items-center justify-between gap-1.5 rounded border-0 bg-transparent px-2 py-[5px] text-left text-[11.5px] text-inherit transition-colors hover:bg-accent",
                            "data-testid": "drop-ctx-limiter",
                            onclick: move |_| {
                                bridge_ctx_lim.send_host(WindowHostCommand::ToggleSpeedLimiter);
                                ctx_menu.set(None);
                            },
                            span { "{w.drop_ctx_toggle_limiter}" }
                            if limiter_enabled {
                                span { class: "inline-flex items-center gap-1 rounded bg-accent-soft px-[7px] py-px text-[11px] font-semibold text-status-success", "ON" }
                            }
                        }
                        button {
                            class: "flex w-full items-center justify-between gap-1.5 rounded border-0 bg-transparent px-2 py-[5px] text-left text-[11.5px] text-inherit transition-colors hover:bg-accent",
                            "data-testid": "drop-ctx-show-main",
                            onclick: move |_| {
                                bridge_ctx_main.send_host(WindowHostCommand::FocusMainWindow);
                                ctx_menu.set(None);
                            },
                            span { "{w.drop_ctx_show_main}" }
                        }
                        button {
                            class: "flex w-full items-center justify-between gap-1.5 rounded border-0 bg-transparent px-2 py-[5px] text-left text-[11.5px] text-inherit transition-colors hover:bg-accent",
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
