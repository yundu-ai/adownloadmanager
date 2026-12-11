use adm_ipc::{is_active_task_status, TaskStatusDto};
use dioxus::prelude::*;

use crate::format::{
    display_host, format_bytes, format_eta, format_percent, format_progress_ratio, format_speed,
};
use crate::i18n::{localize_status, tr};
use crate::icons::{IconArrowDown, IconPlus, IconSortIndicator};
use crate::state::{
    is_completed_status, is_failed_status, is_paused_status, is_queued_status, DesktopState,
    SidebarFilter, SortColumn, SortDirection,
};

#[component]
pub fn TaskList(mut state: Signal<DesktopState>) -> Element {
    let snap = state.read();
    let lang = snap.ui.language;
    let sort_col = snap.sort_column;
    let sort_dir = snap.sort_direction;
    let total_tasks = snap.tasks.len();
    let has_active_filter =
        snap.filter != SidebarFilter::All || !snap.search_query.trim().is_empty();
    let rows: Vec<TaskStatusDto> = snap.visible_tasks().into_iter().cloned().collect();
    let selected_ids = snap.selected_ids.clone();
    let queue_names: Vec<(String, String)> = snap
        .queues
        .iter()
        .map(|q| (q.queue_id.clone(), q.name.clone()))
        .collect();
    drop(snap);

    let s = tr(lang);

    if rows.is_empty() {
        let (title, sub) = if total_tasks > 0 && has_active_filter {
            (s.table.empty_filtered_title, s.table.empty_filtered_subtitle)
        } else {
            (s.table.empty_title, s.table.empty_subtitle)
        };
        return rsx! {
            div { class: "adm-empty", "data-testid": "task-empty-state",
                div { class: "adm-empty-icon", IconArrowDown { size: 22 } }
                h3 { class: "adm-empty-title", "{title}" }
                p { class: "adm-empty-sub", "{sub}" }
                if total_tasks > 0 && has_active_filter {
                    button {
                        class: "adm-btn adm-btn-subtle",
                        onclick: move |_| {
                            let mut st = state.write();
                            st.filter = SidebarFilter::All;
                            st.search_query.clear();
                        },
                        "{s.table.empty_action_reset}"
                    }
                } else {
                    button {
                        class: "adm-btn adm-btn-primary",
                        onclick: move |_| {
                            state.write().ui.transient_notice =
                                Some(s.top_bar.new_download.to_string());
                        },
                        IconPlus { size: 15 }
                        span { "{s.table.empty_action_new}" }
                    }
                }
            }
        };
    }

    let sort_header = |col: SortColumn, label: &'static str, width: &'static str| {
        let is_current = sort_col == col;
        let asc = sort_dir == SortDirection::Asc;
        rsx! {
            th { style: "width: {width}",
                button {
                    class: "adm-th-btn",
                    onclick: move |_| state.write().toggle_sort(col),
                    span { "{label}" }
                    if is_current {
                        IconSortIndicator { asc }
                    }
                }
            }
        }
    };

    let resolve_queue_label = |qid: &str| -> String {
        queue_names
            .iter()
            .find(|(id, _)| id == qid)
            .map(|(_, name)| name.clone())
            .unwrap_or_else(|| qid.to_string())
    };

    rsx! {
        div { class: "adm-table-wrap", "data-testid": "task-table-wrap",
            table { class: "adm-table", "data-testid": "task-table",
                thead {
                    tr {
                        {sort_header(SortColumn::Filename, s.table.col_filename, "32%")}
                        {sort_header(SortColumn::Status, s.table.col_status, "12%")}
                        {sort_header(SortColumn::Progress, s.table.col_progress, "16%")}
                        {sort_header(SortColumn::Size, s.table.col_size, "11%")}
                        {sort_header(SortColumn::Speed, s.table.col_speed, "10%")}
                        {sort_header(SortColumn::Eta, s.table.col_eta, "7%")}
                        {sort_header(SortColumn::Queue, s.table.col_queue, "6%")}
                        {sort_header(SortColumn::Category, s.table.col_category, "6%")}
                    }
                }
                tbody {
                    for task in rows.into_iter() {
                        {
                            let tid = task.task_id.clone();
                            let is_sel = selected_ids.iter().any(|id| id == &tid);
                            let is_active = is_active_task_status(&task.status);
                            let status_cls = status_badge_class(&task.status);
                            let fill_cls = progress_fill_class(&task.status);
                            let pct_ratio = format_progress_ratio(
                                task.downloaded_bytes,
                                task.total_bytes,
                                &task.status,
                            );
                            let pct_width = format!("{:.1}%", pct_ratio * 100.0);
                            let pct_text = format_percent(
                                task.downloaded_bytes,
                                task.total_bytes,
                                &task.status,
                            );
                            let size_text = match task.total_bytes {
                                Some(total) if total > 0 && task.downloaded_bytes < total => {
                                    format!("{} / {}", format_bytes(task.downloaded_bytes), format_bytes(total))
                                }
                                Some(total) if total > 0 => format_bytes(total),
                                _ => format_bytes(task.downloaded_bytes),
                            };
                            let speed_text = if is_active {
                                format_speed(task.speed_bps)
                            } else {
                                "—".to_string()
                            };
                            let eta_text = match (is_active, task.total_bytes) {
                                (true, Some(total)) => {
                                    format_eta(total.saturating_sub(task.downloaded_bytes), task.speed_bps)
                                }
                                _ => "—".to_string(),
                            };
                            let status_text = localize_status(lang, &task.status);
                            let host = display_host(&task.url);
                            let q_label = resolve_queue_label(&task.queue_id);
                            let cat_label = if task.category.is_empty() {
                                "—".to_string()
                            } else {
                                task.category.clone()
                            };

                            rsx! {
                                tr {
                                    key: "task-{tid}",
                                    class: if is_sel { "is-selected" } else { "" },
                                    "data-task-id": "{tid}",
                                    onclick: move |evt| {
                                        let mods = evt.modifiers();
                                        let mut st = state.write();
                                        if mods.shift() {
                                            st.select_range_in_visible(&tid);
                                        } else if mods.ctrl() || mods.meta() {
                                            st.toggle_select(&tid);
                                        } else {
                                            st.select_single(&tid);
                                        }
                                    },
                                    td {
                                        div { class: "adm-file-cell",
                                            span { class: "adm-file-name", title: "{task.filename}", "{task.filename}" }
                                            if !host.is_empty() {
                                                span { class: "adm-file-host", "{host}" }
                                            }
                                        }
                                    }
                                    td {
                                        span { class: "{status_cls}", "{status_text}" }
                                    }
                                    td {
                                        div { class: "adm-progress-cell",
                                            div { class: "adm-progress-track",
                                                div {
                                                    class: "{fill_cls}",
                                                    style: "width: {pct_width}",
                                                    if is_active {
                                                        div { class: "adm-progress-shimmer adm-segment-shimmer" }
                                                    }
                                                }
                                            }
                                            span { class: "adm-progress-pct num", "{pct_text}" }
                                        }
                                    }
                                    td { class: "num", "{size_text}" }
                                    td { class: "num", "{speed_text}" }
                                    td { class: "num", "{eta_text}" }
                                    td { title: "{q_label}", "{q_label}" }
                                    td { "{cat_label}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn status_badge_class(status: &str) -> &'static str {
    if is_active_task_status(status) {
        "adm-status-badge is-active"
    } else if is_completed_status(status) {
        "adm-status-badge is-completed"
    } else if is_queued_status(status) {
        "adm-status-badge is-queued"
    } else if is_failed_status(status) {
        "adm-status-badge is-failed"
    } else if is_paused_status(status) {
        "adm-status-badge is-paused"
    } else {
        "adm-status-badge"
    }
}

fn progress_fill_class(status: &str) -> &'static str {
    if is_failed_status(status) {
        "adm-progress-fill is-failed"
    } else if is_paused_status(status) {
        "adm-progress-fill is-paused"
    } else {
        "adm-progress-fill"
    }
}
