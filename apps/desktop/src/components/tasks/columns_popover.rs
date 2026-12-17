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
    let mini_btn_cls = "inline-flex items-center justify-center w-[22px] h-[22px] p-0 rounded-sm border border-border bg-card text-muted-foreground text-xs leading-none hover:bg-accent hover:text-foreground disabled:opacity-35 disabled:cursor-not-allowed transition-colors";

    rsx! {
        div {
            class: "absolute top-[calc(100%+6px)] right-0 z-70 min-w-[336px] max-h-[400px] flex flex-col rounded-lg border border-border bg-popover text-popover-foreground shadow-[0_12px_32px_oklch(0_0_0/22%)] overflow-hidden",
            "data-testid": "columns-popover",
            onclick: move |evt| evt.stop_propagation(),
            div { class: "flex items-center justify-between gap-2 px-2.5 py-2 border-b border-border bg-sidebar",
                span { class: "text-xs font-semibold", "{s.table.customize_columns}" }
                div { class: "flex items-center gap-1",
                    button {
                        class: "inline-flex items-center justify-center gap-1 h-6 px-[7px] rounded-(--radius) border border-border bg-card text-foreground text-[11.5px] font-medium whitespace-nowrap hover:bg-accent transition-colors",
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
                        class: "inline-flex items-center justify-center w-6 h-6 p-0 rounded-(--radius) border border-transparent bg-transparent text-foreground hover:bg-accent transition-colors",
                        onclick: move |_| open.set(false),
                        IconX { size: 13 }
                    }
                }
            }
            div { class: "overflow-y-auto p-1.5 flex flex-col gap-[3px]",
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
                                class: "flex items-center justify-between gap-2 px-1.5 py-1 rounded-sm cursor-grab hover:bg-accent transition-colors",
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
                                label { class: "flex-1 min-w-0 flex items-center gap-[7px] text-xs cursor-pointer",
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
                                    span { class: "truncate", "{label}" }
                                }
                                div { class: "inline-flex items-center gap-[3px] shrink-0",
                                    button {
                                        class: mini_btn_cls,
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
                                    span { class: "min-w-[40px] text-center text-[11px] text-muted-foreground num", "{width}px" }
                                    button {
                                        class: mini_btn_cls,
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
                                div { class: "inline-flex items-center gap-[3px] shrink-0",
                                    button {
                                        class: mini_btn_cls,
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
                                        class: mini_btn_cls,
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
