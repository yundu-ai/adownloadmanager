use adm_ipc::{
    is_active_task_status, CategoryRule, MessageBody, QueueDto, TaskStatusDto, MAIN_QUEUE_ID,
};
use eframe::egui;

use crate::i18n::{tr, translate_category};
use crate::ipc_client::DaemonClient;

#[derive(Clone, PartialEq, Eq)]
pub enum SidebarFilter {
    All,
    Active,
    Queued,
    Completed,
    Paused,
    Category(String),
    Queue(String),
}

pub fn is_active_status(status: &str) -> bool {
    is_active_task_status(status)
}

pub fn matches_filter(filter: &SidebarFilter, t: &TaskStatusDto) -> bool {
    match filter {
        SidebarFilter::All => true,
        SidebarFilter::Active => is_active_status(&t.status),
        SidebarFilter::Queued => t.status == "queued",
        SidebarFilter::Completed => t.status.starts_with("completed") || t.status == "skipped",
        SidebarFilter::Paused => {
            t.status == "paused" || t.status == "conflict" || t.status.starts_with("failed")
        }
        SidebarFilter::Category(cat) => t.category.eq_ignore_ascii_case(cat),
        SidebarFilter::Queue(qid) => t.queue_id == *qid,
    }
}

pub fn show_sidebar(
    ctx: &egui::Context,
    lang: &str,
    tasks_all: &[TaskStatusDto],
    categories_all: &[CategoryRule],
    queues: &[QueueDto],
    filter: &mut SidebarFilter,
    client: &DaemonClient,
) -> bool {
    let s = tr(lang);
    let sb = &s.sidebar;
    let mut open_scheduler = false;
    egui::SidePanel::left("sidebar")
        .default_width(210.0)
        .show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.add_space(6.0);
                ui.heading(sb.categories.as_str());
                ui.separator();

                let mut filters: Vec<(String, SidebarFilter)> = vec![
                    (sb.cat_all.clone(), SidebarFilter::All),
                    (sb.cat_active.clone(), SidebarFilter::Active),
                    (sb.cat_queued.clone(), SidebarFilter::Queued),
                    (sb.cat_completed.clone(), SidebarFilter::Completed),
                    (sb.cat_paused.clone(), SidebarFilter::Paused),
                ];
                if categories_all.is_empty() {
                    for name in [
                        "Video",
                        "Music",
                        "Compressed",
                        "Programs",
                        "Documents",
                        "General",
                    ] {
                        filters.push((
                            translate_category(lang, name),
                            SidebarFilter::Category(name.to_string()),
                        ));
                    }
                } else {
                    for cat in categories_all {
                        filters.push((
                            translate_category(lang, &cat.name),
                            SidebarFilter::Category(cat.name.clone()),
                        ));
                    }
                }

                for (label, f) in filters {
                    let count = tasks_all.iter().filter(|t| matches_filter(&f, t)).count();
                    if ui
                        .selectable_label(*filter == f, format!("{label} ({count})"))
                        .clicked()
                    {
                        *filter = f;
                    }
                }

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.heading(sb.queues_heading.as_str());
                    if ui.small_button(sb.btn_scheduler.as_str()).clicked() {
                        open_scheduler = true;
                    }
                });
                ui.separator();

                for q in queues {
                    let active = tasks_all
                        .iter()
                        .filter(|t| t.queue_id == q.queue_id && is_active_status(&t.status))
                        .count();
                    let queued = tasks_all
                        .iter()
                        .filter(|t| t.queue_id == q.queue_id && t.status == "queued")
                        .count();
                    let total = tasks_all
                        .iter()
                        .filter(|t| t.queue_id == q.queue_id)
                        .count();

                    let display_name = if q.queue_id == MAIN_QUEUE_ID {
                        sb.main_queue_name.as_str()
                    } else {
                        q.name.as_str()
                    };
                    let q_filter = SidebarFilter::Queue(q.queue_id.clone());
                    let state_badge = if q.running {
                        sb.queue_running.as_str()
                    } else {
                        sb.queue_stopped.as_str()
                    };
                    if ui
                        .selectable_label(
                            *filter == q_filter,
                            format!("{display_name} ({total}) [{state_badge}]"),
                        )
                        .clicked()
                    {
                        *filter = q_filter;
                    }
                    ui.indent(format!("q_meta_{}", q.queue_id), |ui| {
                        ui.small(format!(
                            "{}: {}/{} | {}: {}",
                            sb.queue_active_short,
                            active,
                            q.max_concurrent,
                            sb.queue_queued_short,
                            queued
                        ));
                        ui.horizontal(|ui| {
                            if ui.small_button(sb.btn_start_queue.as_str()).clicked() {
                                client.send(MessageBody::StartQueue {
                                    queue_id: q.queue_id.clone(),
                                });
                            }
                            if ui.small_button(sb.btn_stop_queue.as_str()).clicked() {
                                client.send(MessageBody::StopQueue {
                                    queue_id: q.queue_id.clone(),
                                });
                            }
                        });
                    });
                    ui.add_space(4.0);
                }
            });
        });
    open_scheduler
}
