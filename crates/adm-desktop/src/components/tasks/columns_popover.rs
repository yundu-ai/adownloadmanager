use dioxus::prelude::*;

use crate::components::tasks::column_label;
use crate::i18n::tr;
use crate::icons::{IconChevronDown, IconChevronUp, IconRotateCcw, IconX};
use crate::prefs::{save_prefs, MAX_COLUMN_WIDTH, MIN_COLUMN_WIDTH};
use crate::state::DesktopState;

#[component]
pub fn ColumnsPopover(
    mut state: Signal<DesktopState>,
    mut open: Signal<bool>,
) -> Element {
    let mut dragged_col = use_signal(|| Option::<String>::None);

    let snap = state.read();
    let lang = snap.ui.language;
    let order = snap.prefs.normalized_column_order();
    let items: Vec<(String, bool, u32)> = order
        .into_iter()
        .map(|k| {
            let vis = snap.prefs.is_column_visible(&k);
            let width = snap.prefs.column_width(&k);
            (k, vis, width)
        })
        .collect();
    drop(snap);

    let s = tr(lang);
    let total = items.len();

    rsx! {
        div {
            class: "adm-popover adm-columns-popover",
            "data-testid": "columns-popover",
            onclick: move |evt| evt.stop_propagation(),
            div { class: "adm-popover-header",
                span { class: "adm-popover-title", "{s.table.customize_columns}" }
                div { class: "adm-popover-actions",
                    button {
                        class: "adm-btn adm-btn-subtle adm-btn-xs",
                        "data-testid": "btn-reset-columns",
                        onclick: move |_| {
                            let prefs = {
                                let mut st = state.write();
                                st.prefs.reset_table_columns();
                                st.prefs.clone()
                            };
                            save_prefs(&prefs);
                        },
                        IconRotateCcw { size: 12 }
                        span { "{s.table.reset_columns}" }
                    }
                    button {
                        class: "adm-btn adm-btn-icon adm-btn-xs",
                        onclick: move |_| open.set(false),
                        IconX { size: 13 }
                    }
                }
            }
            div { class: "adm-popover-list",
                for (idx, (col_key, visible, width)) in items.into_iter().enumerate() {
                    {
                        let label = column_label(lang, &col_key);
                        let is_locked = col_key == "filename";
                        let k_toggle = col_key.clone();
                        let k_narrow = col_key.clone();
                        let k_wide = col_key.clone();
                        let k_up = col_key.clone();
                        let k_down = col_key.clone();
                        let k_drag = col_key.clone();
                        let k_drop = col_key.clone();

                        rsx! {
                            div {
                                key: "col-cfg-{col_key}",
                                class: "adm-col-cfg-row",
                                draggable: "true",
                                ondragstart: move |_| dragged_col.set(Some(k_drag.clone())),
                                ondragover: move |evt| evt.prevent_default(),
                                ondrop: move |evt| {
                                    evt.prevent_default();
                                    if let Some(from) = dragged_col.read().clone() {
                                        let prefs = {
                                            let mut st = state.write();
                                            st.prefs.reorder_column(&from, &k_drop);
                                            st.prefs.clone()
                                        };
                                        save_prefs(&prefs);
                                    }
                                    dragged_col.set(None);
                                },
                                label { class: "adm-col-cfg-check",
                                    input {
                                        r#type: "checkbox",
                                        checked: visible,
                                        disabled: is_locked,
                                        onchange: move |_| {
                                            let prefs = {
                                                let mut st = state.write();
                                                st.prefs.toggle_column_visibility(&k_toggle);
                                                st.prefs.clone()
                                            };
                                            save_prefs(&prefs);
                                        },
                                    }
                                    span { class: "adm-col-cfg-name", "{label}" }
                                }
                                div { class: "adm-col-cfg-width",
                                    button {
                                        class: "adm-mini-btn",
                                        title: "{s.table.width_narrow}",
                                        disabled: width <= MIN_COLUMN_WIDTH,
                                        onclick: move |_| {
                                            let prefs = {
                                                let mut st = state.write();
                                                st.prefs.adjust_column_width(&k_narrow, -20);
                                                st.prefs.clone()
                                            };
                                            save_prefs(&prefs);
                                        },
                                        "−"
                                    }
                                    span { class: "adm-col-width-val num", "{width}px" }
                                    button {
                                        class: "adm-mini-btn",
                                        title: "{s.table.width_wide}",
                                        disabled: width >= MAX_COLUMN_WIDTH,
                                        onclick: move |_| {
                                            let prefs = {
                                                let mut st = state.write();
                                                st.prefs.adjust_column_width(&k_wide, 20);
                                                st.prefs.clone()
                                            };
                                            save_prefs(&prefs);
                                        },
                                        "+"
                                    }
                                }
                                div { class: "adm-col-cfg-order",
                                    button {
                                        class: "adm-mini-btn",
                                        title: "{s.table.move_up}",
                                        disabled: idx == 0,
                                        onclick: move |_| {
                                            let prefs = {
                                                let mut st = state.write();
                                                st.prefs.move_column(&k_up, -1);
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
                                                st.prefs.move_column(&k_down, 1);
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
