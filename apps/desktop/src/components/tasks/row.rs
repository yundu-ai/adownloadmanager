use adm_ipc::{is_active_task_status, QueueType, TaskStatusDto};
use dioxus::prelude::*;

use crate::components::scheduler::helpers::resolve_dragged_task_ids;
use crate::components::tasks::ContextMenuState;
use crate::format::{
    display_host, format_bytes, format_duration, format_eta, format_local_timestamp,
    format_percent, format_progress_ratio, format_speed, parent_dir_of,
};
use crate::i18n::{localize_status, tr, Language};
use crate::state::{
    is_completed_status, is_failed_status, is_live_recording_task, is_paused_status,
    is_queued_status, DesktopState,
};

#[derive(Clone, PartialEq)]
pub struct QueueMeta {
    pub id: String,
    pub name: String,
    pub is_sync: bool,
}

pub fn render_task_row(
    mut state: Signal<DesktopState>,
    mut context_menu: Signal<Option<ContextMenuState>>,
    task: TaskStatusDto,
    visible_columns: &[String],
    queues: &[QueueMeta],
    selected: bool,
    lang: Language,
) -> Element {
    let s = tr(lang);
    let tid = task.task_id.clone();
    let tid_click = tid.clone();
    let tid_dbl = tid.clone();
    let tid_ctx = tid.clone();
    let tid_drag = tid.clone();

    rsx! {
        tr {
            key: "task-{tid}",
            class: if selected {
                "h-(--row-height) border-b border-border transition-colors cursor-grab bg-accent-soft shadow-[inset_3px_0_0_var(--accent-brand)]"
            } else {
                "h-(--row-height) border-b border-border transition-colors cursor-grab hover:bg-accent"
            },
            "data-task-id": "{tid}",
            draggable: "true",
            ondragstart: move |evt| {
                let ids = {
                    let mut st = state.write();
                    let ids = resolve_dragged_task_ids(&st.selected_ids, &tid_drag);
                    st.ui.dragging_task_ids = ids.clone();
                    st.ui.drag_over_queue_id = None;
                    ids
                };
                let _ = evt.data_transfer().set_data("text/plain", &ids.join(","));
                evt.data_transfer().set_effect_allowed("move");
            },
            ondragend: move |_| {
                let mut st = state.write();
                st.ui.dragging_task_ids.clear();
                st.ui.drag_over_queue_id = None;
            },
            onclick: move |evt| {
                context_menu.set(None);
                let mods = evt.modifiers();
                let mut st = state.write();
                if mods.shift() {
                    st.select_range_in_visible(&tid_click);
                } else if mods.ctrl() || mods.meta() {
                    st.toggle_select(&tid_click);
                } else {
                    st.select_single(&tid_click);
                }
            },
            ondoubleclick: move |_| {
                state.write().request_progress_window(tid_dbl.clone());
            },
            oncontextmenu: move |evt| {
                evt.prevent_default();
                {
                    let mut st = state.write();
                    if !st.is_selected(&tid_ctx) {
                        st.select_single(&tid_ctx);
                    }
                }
                let coords = evt.client_coordinates();
                context_menu.set(Some(ContextMenuState {
                    task_id: tid_ctx.clone(),
                    x: coords.x as f32,
                    y: coords.y as f32,
                }));
            },
            for col in visible_columns.iter() {
                {render_cell(col, &task, queues, lang, s)}
            }
        }
    }
}

fn render_cell(
    col: &str,
    task: &TaskStatusDto,
    queues: &[QueueMeta],
    lang: Language,
    s: &'static crate::i18n::Strings,
) -> Element {
    let is_active = is_active_task_status(&task.status);
    let is_live = is_live_recording_task(task);
    let td_cls = "px-3 align-middle truncate";
    let td_num_cls = "px-3 align-middle truncate num";

    match col {
        "filename" => {
            let host = display_host(&task.url);
            rsx! {
                td { key: "cell-{col}", class: td_cls,
                    div { class: "flex flex-col gap-px min-w-0",
                        div { class: "flex items-center gap-1.5 min-w-0",
                            span { class: "font-medium text-foreground truncate", title: "{task.filename}", "{task.filename}" }
                            if is_live {
                                span { class: "inline-flex items-center gap-[3px] px-[5px] py-px rounded-sm bg-danger-soft text-status-danger text-[10px] font-bold tracking-[0.02em] shrink-0", "{s.table.live_badge}" }
                            }
                            if task.awaiting_address_refresh {
                                span { class: "inline-flex items-center px-[5px] py-px rounded-sm bg-warning-soft text-status-warning text-[10px] font-semibold shrink-0", "{s.table.awaiting_refresh_badge}" }
                            }
                        }
                        if !host.is_empty() {
                            span { class: "text-[11px] text-muted-foreground truncate", "{host}" }
                        }
                    }
                }
            }
        }
        "category" => {
            let label = if task.category.is_empty() {
                "—"
            } else {
                task.category.as_str()
            };
            rsx! {
                td { key: "cell-{col}", class: td_cls, title: "{label}",
                    if task.category.is_empty() {
                        span { class: "text-muted-foreground", "—" }
                    } else {
                        span { class: "inline-flex items-center max-w-full px-[7px] py-px rounded-sm bg-muted text-foreground text-[11px] font-medium truncate", "{label}" }
                    }
                }
            }
        }
        "queue" => {
            let meta = queues.iter().find(|q| q.id == task.queue_id);
            let q_name = meta.map(|m| m.name.as_str()).unwrap_or(task.queue_id.as_str());
            let is_sync = meta.is_some_and(|m| m.is_sync);
            let badge_cls = if is_sync {
                "text-[10px] px-[5px] py-px rounded-sm font-semibold bg-info-soft text-status-info"
            } else {
                "text-[10px] px-[5px] py-px rounded-sm font-semibold bg-accent-soft text-primary"
            };
            let kind_short = if is_sync {
                s.sidebar.queue_sync_badge
            } else {
                s.sidebar.queue_download_badge
            };
            rsx! {
                td { key: "cell-{col}", class: td_cls, title: "{q_name} ({kind_short})",
                    div { class: "flex items-center gap-[5px] min-w-0",
                        span { class: "{badge_cls}", "{kind_short}" }
                        span { class: "truncate", "{q_name}" }
                    }
                }
            }
        }
        "size" => {
            let size_text = match task.total_bytes {
                Some(total) if total > 0 && task.downloaded_bytes < total => {
                    format!(
                        "{} / {}",
                        format_bytes(task.downloaded_bytes),
                        format_bytes(total)
                    )
                }
                Some(total) if total > 0 => format_bytes(total),
                _ => format_bytes(task.downloaded_bytes),
            };
            rsx! { td { key: "cell-{col}", class: td_num_cls, title: "{size_text}", "{size_text}" } }
        }
        "progress" => {
            let fill_cls = progress_fill_class(&task.status);
            let pct_ratio =
                format_progress_ratio(task.downloaded_bytes, task.total_bytes, &task.status);
            let pct_width = format!("{:.1}%", pct_ratio * 100.0);
            let pct_text = format_percent(task.downloaded_bytes, task.total_bytes, &task.status);
            rsx! {
                td { key: "cell-{col}", class: td_cls,
                    div { class: "flex items-center gap-2",
                        div { class: "relative flex-1 h-[7px] rounded-full bg-muted overflow-hidden",
                            div {
                                class: "{fill_cls}",
                                style: "width: {pct_width}",
                                if is_active {
                                    div { class: "absolute inset-0 w-1/2 bg-[linear-gradient(90deg,transparent,oklch(1_0_0/35%),transparent)] adm-segment-shimmer" }
                                }
                            }
                        }
                        span { class: "w-[44px] text-right text-[11.5px] text-muted-foreground num", "{pct_text}" }
                    }
                }
            }
        }
        "speed" => {
            let speed_text = if is_active {
                if task.active_workers > 0 || task.total_splits > 0 {
                    format!(
                        "{} · {}w/{}s",
                        format_speed(task.speed_bps),
                        task.active_workers,
                        task.total_splits
                    )
                } else {
                    format_speed(task.speed_bps)
                }
            } else {
                "—".to_string()
            };
            rsx! { td { key: "cell-{col}", class: td_num_cls, title: "{speed_text}", "{speed_text}" } }
        }
        "eta" => {
            let eta_text = if is_live && is_active {
                format_duration(task.recorded_duration_secs)
            } else {
                match (is_active, task.total_bytes) {
                    (true, Some(total)) => {
                        format_eta(total.saturating_sub(task.downloaded_bytes), task.speed_bps)
                    }
                    _ => "—".to_string(),
                }
            };
            rsx! { td { key: "cell-{col}", class: td_num_cls, "{eta_text}" } }
        }
        "status" => {
            let cls = status_badge_class(&task.status);
            let text = localize_status(lang, &task.status);
            rsx! {
                td { key: "cell-{col}", class: td_cls,
                    span { class: "{cls}", "{text}" }
                }
            }
        }
        "created_at" => {
            let ts = format_local_timestamp(task.created_at);
            rsx! { td { key: "cell-{col}", class: td_num_cls, title: "{ts}", "{ts}" } }
        }
        "last_attempt_at" => {
            let ts = task
                .last_attempt_at
                .map(format_local_timestamp)
                .unwrap_or_else(|| "—".to_string());
            rsx! { td { key: "cell-{col}", class: td_num_cls, title: "{ts}", "{ts}" } }
        }
        "save_path" => {
            let dir = parent_dir_of(&task.output_path);
            let display = if dir.is_empty() { "—" } else { dir.as_str() };
            rsx! { td { key: "cell-{col}", class: td_cls, title: "{task.output_path}", "{display}" } }
        }
        "referer" => {
            let r = task.referer.as_deref().filter(|v| !v.is_empty()).unwrap_or("—");
            rsx! { td { key: "cell-{col}", class: td_cls, title: "{r}", "{r}" } }
        }
        "description" => {
            let d = task.description.as_deref().filter(|v| !v.is_empty()).unwrap_or("—");
            rsx! { td { key: "cell-{col}", class: td_cls, title: "{d}", "{d}" } }
        }
        _ => rsx! { td { key: "cell-{col}", class: td_cls, "—" } },
    }
}

pub fn build_queue_meta(queues: &[adm_ipc::QueueDto]) -> Vec<QueueMeta> {
    queues
        .iter()
        .map(|q| QueueMeta {
            id: q.queue_id.clone(),
            name: q.name.clone(),
            is_sync: q.queue_type == QueueType::Sync,
        })
        .collect()
}

fn status_badge_class(status: &str) -> &'static str {
    if is_active_task_status(status) || is_completed_status(status) {
        "inline-flex items-center gap-[5px] h-[22px] px-2 rounded-full text-[11.5px] font-semibold bg-accent-soft text-status-success"
    } else if is_queued_status(status) {
        "inline-flex items-center gap-[5px] h-[22px] px-2 rounded-full text-[11.5px] font-semibold bg-info-soft text-status-info"
    } else if is_failed_status(status) {
        "inline-flex items-center gap-[5px] h-[22px] px-2 rounded-full text-[11.5px] font-semibold bg-danger-soft text-status-danger"
    } else if is_paused_status(status) {
        "inline-flex items-center gap-[5px] h-[22px] px-2 rounded-full text-[11.5px] font-semibold bg-warning-soft text-status-warning"
    } else {
        "inline-flex items-center gap-[5px] h-[22px] px-2 rounded-full text-[11.5px] font-semibold bg-muted text-muted-foreground"
    }
}

fn progress_fill_class(status: &str) -> &'static str {
    if is_failed_status(status) {
        "relative h-full rounded-full bg-status-danger overflow-hidden transition-[width] duration-150"
    } else if is_paused_status(status) {
        "relative h-full rounded-full bg-status-warning overflow-hidden transition-[width] duration-150"
    } else {
        "relative h-full rounded-full bg-primary overflow-hidden transition-[width] duration-150"
    }
}
