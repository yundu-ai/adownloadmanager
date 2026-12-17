use dioxus::prelude::*;

use crate::i18n::{tr, Language};
use crate::icons::{IconChevronDown, IconChevronUp, IconRotateCcw, IconX};
use crate::prefs::save_prefs;
use crate::state::DesktopState;

pub fn toolbar_item_label(lang: Language, key: &str) -> &'static str {
    let tb = &tr(lang).top_bar;
    match key {
        "add_url" => tb.new_download,
        "add_media" => tb.new_stream,
        "batch_pattern" => tb.batch_pattern,
        "batch_clipboard" => tb.batch_io,
        "grabber" => tb.site_grabber,
        "resume" => tb.resume_selected,
        "pause" => tb.pause_selected,
        "stop_all" => tb.stop_all,
        "clear_completed" => tb.clear_completed,
        "delete_selected" => tb.delete_selected,
        _ => "",
    }
}

#[component]
pub fn ToolbarCustomizer(
    mut state: Signal<DesktopState>,
    mut open: Signal<bool>,
) -> Element {
    let mut dragged_item = use_signal(|| Option::<String>::None);

    let snap = state.read();
    let lang = snap.ui.language;
    let items: Vec<(String, bool)> = snap
        .prefs
        .normalized_toolbar_order()
        .into_iter()
        .map(|k| {
            let vis = snap.prefs.is_toolbar_item_visible(&k);
            (k, vis)
        })
        .collect();
    drop(snap);

    let s = tr(lang);
    let total = items.len();

    rsx! {
        div {
            class: "fixed inset-0 z-65 bg-transparent",
            onclick: move |evt| {
                evt.stop_propagation();
                open.set(false);
            },
        }
        div {
            class: "absolute top-[calc(100%+6px)] left-0 z-70 min-w-[260px] max-h-[400px] flex flex-col rounded-lg border border-border bg-popover text-popover-foreground shadow-[0_12px_32px_oklch(0_0_0/22%)] overflow-hidden",
            "data-testid": "toolbar-customizer-popover",
            onclick: move |evt| evt.stop_propagation(),
            div { class: "flex items-center justify-between gap-2 px-2.5 py-2 border-b border-border bg-sidebar",
                span { class: "text-[12px] font-semibold", "{s.top_bar.customize_toolbar}" }
                div { class: "flex items-center gap-1",
                    button {
                        class: "inline-flex items-center justify-center gap-1 h-6 px-[7px] rounded-(--radius) border border-border bg-card text-foreground text-[11.5px] font-medium whitespace-nowrap hover:bg-accent disabled:opacity-45 disabled:cursor-not-allowed transition-colors",
                        "data-testid": "btn-reset-toolbar",
                        onclick: move |_| {
                            let prefs = {
                                let mut st = state.write();
                                st.prefs.reset_toolbar();
                                st.prefs.clone()
                            };
                            save_prefs(&prefs);
                        },
                        IconRotateCcw { size: 12 }
                        span { "{s.top_bar.reset_defaults}" }
                    }
                    button {
                        class: "inline-flex items-center justify-center w-6 h-6 p-0 rounded-(--radius) border border-transparent bg-transparent text-foreground text-[11.5px] hover:bg-accent transition-colors",
                        onclick: move |_| open.set(false),
                        IconX { size: 13 }
                    }
                }
            }
            div { class: "overflow-y-auto p-1.5 flex flex-col gap-[3px]",
                for (idx, (item_key, visible)) in items.into_iter().enumerate() {
                    {
                        let label = toolbar_item_label(lang, &item_key);
                        let k_toggle = item_key.clone();
                        let k_up = item_key.clone();
                        let k_down = item_key.clone();
                        let k_drag = item_key.clone();
                        let k_drop = item_key.clone();

                        rsx! {
                            div {
                                key: "tb-cfg-{item_key}",
                                class: "flex items-center justify-between gap-2 px-1.5 py-1 rounded-sm cursor-grab hover:bg-accent transition-colors",
                                draggable: "true",
                                ondragstart: move |_| dragged_item.set(Some(k_drag.clone())),
                                ondragover: move |evt| evt.prevent_default(),
                                ondrop: move |evt| {
                                    evt.prevent_default();
                                    if let Some(from) = dragged_item.read().clone() {
                                        let prefs = {
                                            let mut st = state.write();
                                            st.prefs.reorder_toolbar_item(&from, &k_drop);
                                            st.prefs.clone()
                                        };
                                        save_prefs(&prefs);
                                    }
                                    dragged_item.set(None);
                                },
                                label { class: "flex-1 min-w-0 flex items-center gap-[7px] text-[12px] cursor-pointer",
                                    input {
                                        r#type: "checkbox",
                                        checked: visible,
                                        onchange: move |_| {
                                            let prefs = {
                                                let mut st = state.write();
                                                st.prefs.toggle_toolbar_item(&k_toggle);
                                                st.prefs.clone()
                                            };
                                            save_prefs(&prefs);
                                        },
                                    }
                                    span { class: "truncate", "{label}" }
                                }
                                div { class: "inline-flex items-center gap-[3px] shrink-0",
                                    button {
                                        class: "inline-flex items-center justify-center w-[22px] h-[22px] p-0 rounded-sm border border-border bg-card text-muted-foreground text-[12px] leading-none hover:bg-accent hover:text-foreground disabled:opacity-35 disabled:cursor-not-allowed transition-colors",
                                        title: "{s.table.move_up}",
                                        disabled: idx == 0,
                                        onclick: move |_| {
                                            let prefs = {
                                                let mut st = state.write();
                                                st.prefs.move_toolbar_item(&k_up, -1);
                                                st.prefs.clone()
                                            };
                                            save_prefs(&prefs);
                                        },
                                        IconChevronUp { size: 12 }
                                    }
                                    button {
                                        class: "inline-flex items-center justify-center w-[22px] h-[22px] p-0 rounded-sm border border-border bg-card text-muted-foreground text-[12px] leading-none hover:bg-accent hover:text-foreground disabled:opacity-35 disabled:cursor-not-allowed transition-colors",
                                        title: "{s.table.move_down}",
                                        disabled: idx + 1 >= total,
                                        onclick: move |_| {
                                            let prefs = {
                                                let mut st = state.write();
                                                st.prefs.move_toolbar_item(&k_down, 1);
                                                st.prefs.clone()
                                            };
                                            save_prefs(&prefs);
                                        },
                                        IconChevronDown { size: 12 }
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
