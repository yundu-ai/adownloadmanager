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
            class: "adm-popover-backdrop",
            onclick: move |evt| {
                evt.stop_propagation();
                open.set(false);
            },
        }
        div {
            class: "adm-popover adm-toolbar-popover",
            "data-testid": "toolbar-customizer-popover",
            onclick: move |evt| evt.stop_propagation(),
            div { class: "adm-popover-header",
                span { class: "adm-popover-title", "{s.top_bar.customize_toolbar}" }
                div { class: "adm-popover-actions",
                    button {
                        class: "adm-btn adm-btn-subtle adm-btn-xs",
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
                        class: "adm-btn adm-btn-icon adm-btn-xs",
                        onclick: move |_| open.set(false),
                        IconX { size: 13 }
                    }
                }
            }
            div { class: "adm-popover-list",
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
                                class: "adm-col-cfg-row",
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
                                label { class: "adm-col-cfg-check",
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
                                    span { class: "adm-col-cfg-name", "{label}" }
                                }
                                div { class: "adm-col-cfg-order",
                                    button {
                                        class: "adm-mini-btn",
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
                                        class: "adm-mini-btn",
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
