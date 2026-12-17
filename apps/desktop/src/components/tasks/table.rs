use adm_ipc::TaskStatusDto;
use dioxus::prelude::*;

use crate::app::IpcHandle;
use crate::components::tasks::column_label;
use crate::components::tasks::columns_popover::ColumnsPopover;
use crate::components::tasks::context_menu::{ContextMenuState, TaskContextMenu};
use crate::components::tasks::row::{build_queue_meta, render_task_row};
use crate::i18n::tr;
use crate::icons::{IconArrowDown, IconColumns, IconPlus, IconSortIndicator};
use crate::prefs::save_prefs;
use crate::state::{ActiveDialog, DesktopState, SidebarFilter, SortColumn, SortDirection};

#[component]
pub fn TaskTable(mut state: Signal<DesktopState>, ipc: IpcHandle) -> Element {
    let mut columns_open = use_signal(|| false);
    let mut context_menu = use_signal(|| Option::<ContextMenuState>::None);
    let mut dragged_col = use_signal(|| Option::<String>::None);

    let snap = state.read();
    let lang = snap.ui.language;
    let sort_col = snap.sort_column;
    let sort_dir = snap.sort_direction;
    let total_tasks = snap.tasks.len();
    let has_active_filter =
        snap.filter != SidebarFilter::All || !snap.search_query.trim().is_empty();
    let rows: Vec<TaskStatusDto> = snap.visible_tasks().into_iter().cloned().collect();
    let selected_ids = snap.selected_ids.clone();
    let visible_columns = snap.prefs.ordered_visible_columns();
    let col_widths: Vec<(String, u32)> = visible_columns
        .iter()
        .map(|k| (k.clone(), snap.prefs.column_width(k)))
        .collect();
    let queues = build_queue_meta(&snap.queues);
    drop(snap);

    let s = tr(lang);

    if rows.is_empty() {
        let (title, sub) = if total_tasks > 0 && has_active_filter {
            (s.table.empty_filtered_title, s.table.empty_filtered_subtitle)
        } else {
            (s.table.empty_title, s.table.empty_subtitle)
        };
        return rsx! {
            div { class: "flex-1 flex flex-col items-center justify-center gap-2.5 px-6 py-10 text-center", "data-testid": "task-empty-state",
                div { class: "w-12 h-12 rounded-xl bg-accent-soft text-primary flex items-center justify-center", IconArrowDown { size: 22 } }
                h3 { class: "m-0 text-[15px] font-semibold", "{title}" }
                p { class: "m-0 max-w-[380px] text-[12.5px] text-muted-foreground", "{sub}" }
                if total_tasks > 0 && has_active_filter {
                    button {
                        class: "inline-flex items-center justify-center gap-1.5 h-8 px-2.5 rounded-(--radius) border border-border bg-card text-foreground text-[12.5px] font-medium whitespace-nowrap hover:bg-accent transition-colors",
                        onclick: move |_| {
                            let mut st = state.write();
                            st.filter = SidebarFilter::All;
                            st.search_query.clear();
                        },
                        "{s.table.empty_action_reset}"
                    }
                } else {
                    button {
                        class: "inline-flex items-center justify-center gap-1.5 h-8 px-3 rounded-(--radius) border border-primary/80 bg-primary text-primary-foreground text-[12.5px] font-semibold whitespace-nowrap hover:bg-primary/90 transition-colors",
                        onclick: move |_| {
                            state.write().open_dialog(ActiveDialog::AddDownload { initial_url: None });
                        },
                        IconPlus { size: 15 }
                        span { "{s.table.empty_action_new}" }
                    }
                }
            }
        };
    }

    let total_width: u32 = col_widths.iter().map(|(_, w)| *w).sum();

    rsx! {
        div {
            class: "flex-1 min-w-0 flex flex-col overflow-hidden outline-none",
            tabindex: "0",
            "data-testid": "task-table-wrap",
            onkeydown: move |evt| {
                let mods = evt.modifiers();
                let is_select_all = (mods.ctrl() || mods.meta())
                    && matches!(evt.key(), Key::Character(ref ch) if ch.eq_ignore_ascii_case("a"));
                if is_select_all {
                    evt.prevent_default();
                    evt.stop_propagation();
                    state.write().select_all_visible();
                } else if evt.key() == Key::Delete {
                    let ids = state.read().selected_ids.clone();
                    if !ids.is_empty() {
                        evt.prevent_default();
                        evt.stop_propagation();
                        state.write().open_dialog(ActiveDialog::DeleteTasks { task_ids: ids });
                    }
                } else if evt.key() == Key::Escape {
                    if context_menu.read().is_some() {
                        evt.stop_propagation();
                        context_menu.set(None);
                    } else if *columns_open.read() {
                        evt.stop_propagation();
                        columns_open.set(false);
                    } else if state.read().active_inspector_id.is_some() {
                        evt.stop_propagation();
                        state.write().active_inspector_id = None;
                    }
                }
            },

            // Compact Table Header Controls Strip (Columns Customizer)
            div { class: "h-[34px] shrink-0 px-3 flex items-center justify-between gap-2 bg-background border-b border-border",
                span { class: "text-[11.5px] text-muted-foreground num",
                    if !selected_ids.is_empty() {
                        "{s.table.selected_prefix}: {selected_ids.len()}"
                    }
                }
                div { class: "relative inline-flex items-center",
                    button {
                        class: "inline-flex items-center justify-center gap-1 h-6 px-[7px] rounded-(--radius) border border-border bg-card text-foreground text-[11.5px] font-medium whitespace-nowrap hover:bg-accent transition-colors",
                        "data-testid": "btn-customize-columns",
                        onclick: move |evt| {
                            evt.stop_propagation();
                            let next = !*columns_open.read();
                            columns_open.set(next);
                        },
                        IconColumns { size: 13 }
                        span { "{s.table.customize_columns}" }
                    }
                    if *columns_open.read() {
                        ColumnsPopover { state, open: columns_open }
                    }
                }
            }

            // Scrollable 13-Column Table
            div {
                class: "flex-1 min-h-0 overflow-auto",
                onclick: move |_| {
                    if *columns_open.read() {
                        columns_open.set(false);
                    }
                },
                table {
                    class: "w-full border-collapse table-fixed",
                    style: "min-width: {total_width}px;",
                    "data-testid": "task-table",
                    thead {
                        tr {
                            for (col_key, width) in col_widths.into_iter() {
                                {
                                    let label = column_label(lang, &col_key);
                                    let sort_variant = SortColumn::from_column_key(&col_key);
                                    let is_current = sort_variant.is_some_and(|c| c == sort_col);
                                    let asc = sort_dir == SortDirection::Asc;
                                    let k_drag = col_key.clone();
                                    let k_drop = col_key.clone();
                                    let k_widen = col_key.clone();

                                    rsx! {
                                        th {
                                            key: "th-{col_key}",
                                            class: "group sticky top-0 z-2 h-9 px-3 text-left text-[11.5px] font-semibold text-muted-foreground bg-sidebar border-b border-border whitespace-nowrap",
                                            style: "width: {width}px;",
                                            "data-col-key": "{col_key}",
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
                                            div { class: "flex items-center justify-between gap-1 w-full min-w-0",
                                                button {
                                                    class: "flex-1 min-w-0 inline-flex items-center gap-1 border-0 bg-transparent p-0 text-inherit font-inherit truncate hover:text-foreground",
                                                    "data-testid": "th-sort-{col_key}",
                                                    onclick: move |_| {
                                                        if let Some(sc) = sort_variant {
                                                            state.write().toggle_sort(sc);
                                                        }
                                                    },
                                                    span { "{label}" }
                                                    if is_current {
                                                        IconSortIndicator { asc }
                                                    }
                                                }
                                                button {
                                                    class: "w-2 h-5 shrink-0 p-0 border-0 border-r-2 border-transparent bg-transparent cursor-col-resize transition-colors group-hover:border-r-primary hover:border-r-primary",
                                                    title: "{s.table.width_wide}",
                                                    onclick: move |evt| {
                                                        evt.stop_propagation();
                                                        let delta = if evt.modifiers().shift() { -24 } else { 24 };
                                                        let prefs = {
                                                            let mut st = state.write();
                                                            st.prefs.adjust_column_width(&k_widen, delta);
                                                            st.prefs.clone()
                                                        };
                                                        save_prefs(&prefs);
                                                    },
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    tbody {
                        for task in rows.into_iter() {
                            {
                                let is_sel = selected_ids.iter().any(|id| id == &task.task_id);
                                render_task_row(
                                    state,
                                    context_menu,
                                    task,
                                    &visible_columns,
                                    &queues,
                                    is_sel,
                                    lang,
                                )
                            }
                        }
                    }
                }
            }

            TaskContextMenu {
                state,
                ipc: ipc.clone(),
                menu_state: context_menu,
            }
        }
    }
}
