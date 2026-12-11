use adm_ipc::{MessageBody, QueueDto, QueueType};
use dioxus::prelude::*;

use crate::app::IpcHandle;
use crate::components::scheduler::helpers::{
    format_rejected_drop_notice, reorder_queue_ids, step_queue_id, tasks_in_queue_ordered,
};
use crate::format::{format_bytes, format_local_timestamp, format_percent};
use crate::i18n::{localize_status, tr};
use crate::icons::{IconChevronDown, IconChevronUp, IconGrip, IconInbox};
use crate::state::{can_move_task_to_queue, DesktopState};

fn apply_local_queue_order(state: &mut DesktopState, new_order: &[String]) {
    for (idx, tid) in new_order.iter().enumerate() {
        if let Some(task) = state.tasks.get_mut(tid) {
            task.queue_order = (idx + 1) as i64;
        }
    }
}

#[component]
pub fn FilesTab(mut state: Signal<DesktopState>, ipc: IpcHandle, queue: QueueDto) -> Element {
    let mut dragged_id = use_signal(|| Option::<String>::None);
    let mut drop_target_id = use_signal(|| Option::<String>::None);

    let snap = state.read();
    let lang = snap.ui.language;
    let tasks = tasks_in_queue_ordered(&snap, &queue.queue_id);
    let all_queues = snap.queues.clone();
    drop(snap);

    let s = tr(lang);
    let sc = s.scheduler;
    let is_sync = queue.queue_type == QueueType::Sync;
    let ordered_ids: Vec<String> = tasks.iter().map(|t| t.task_id.clone()).collect();
    let total_rows = tasks.len();

    if tasks.is_empty() {
        return rsx! {
            div { class: "adm-sched-empty", "data-testid": "queue-files-empty",
                div { class: "adm-empty-icon", IconInbox { size: 22 } }
                h3 { class: "adm-empty-title", "{sc.files_empty_title}" }
                p { class: "adm-empty-sub", "{sc.files_empty_desc}" }
            }
        };
    }

    rsx! {
        div { class: "adm-files-tab", "data-testid": "queue-files-list",
            div { class: "adm-files-hint", "{sc.files_reorder_hint}" }
            div { class: "adm-files-list",
                for (idx, task) in tasks.into_iter().enumerate() {
                    {
                        let tid = task.task_id.clone();
                        let tid_drag = tid.clone();
                        let tid_over = tid.clone();
                        let tid_leave = tid.clone();
                        let tid_drop = tid.clone();
                        let tid_up = tid.clone();
                        let tid_down = tid.clone();
                        let tid_move = tid.clone();
                        let tid_sync = tid.clone();

                        let qid_drop = queue.queue_id.clone();
                        let qid_up = queue.queue_id.clone();
                        let qid_down = queue.queue_id.clone();

                        let ids_drop = ordered_ids.clone();
                        let ids_up = ordered_ids.clone();
                        let ids_down = ordered_ids.clone();

                        let ipc_drop = ipc.clone();
                        let ipc_up = ipc.clone();
                        let ipc_down = ipc.clone();
                        let ipc_move = ipc.clone();
                        let ipc_sync = ipc.clone();

                        let is_dragging = dragged_id.read().as_deref() == Some(tid.as_str());
                        let is_drop_over = drop_target_id.read().as_deref() == Some(tid.as_str())
                            && !is_dragging;
                        let row_cls = if is_dragging {
                            "adm-qfile-row is-dragging"
                        } else if is_drop_over {
                            "adm-qfile-row is-drop-target"
                        } else {
                            "adm-qfile-row"
                        };

                        let status_text = localize_status(lang, &task.status);
                        let pct = format_percent(task.downloaded_bytes, task.total_bytes, &task.status);
                        let size_text = match task.total_bytes {
                            Some(total) if total > 0 => format_bytes(total),
                            _ => format_bytes(task.downloaded_bytes),
                        };
                        let last_attempt_text = task
                            .last_attempt_at
                            .map(format_local_timestamp)
                            .unwrap_or_else(|| "—".to_string());
                        let server_mtime_text = task
                            .server_last_modified
                            .as_deref()
                            .filter(|v| !v.trim().is_empty())
                            .unwrap_or("—")
                            .to_string();
                        let task_for_check = task.clone();
                        let queues_for_select = all_queues.clone();
                        let queues_for_change = all_queues.clone();

                        rsx! {
                            div {
                                key: "qfile-{tid}",
                                class: "{row_cls}",
                                "data-testid": "queue-file-row-{tid}",
                                draggable: "true",
                                ondragstart: move |evt| {
                                    dragged_id.set(Some(tid_drag.clone()));
                                    let _ = evt.data_transfer().set_data("text/plain", &tid_drag);
                                    evt.data_transfer().set_effect_allowed("move");
                                },
                                ondragover: move |evt| {
                                    evt.prevent_default();
                                    if drop_target_id.read().as_deref() != Some(tid_over.as_str()) {
                                        drop_target_id.set(Some(tid_over.clone()));
                                    }
                                },
                                ondragleave: move |_| {
                                    if drop_target_id.read().as_deref() == Some(tid_leave.as_str()) {
                                        drop_target_id.set(None);
                                    }
                                },
                                ondrop: move |evt| {
                                    evt.prevent_default();
                                    if let Some(from) = dragged_id.read().clone() {
                                        if let Some(new_order) = reorder_queue_ids(&ids_drop, &from, &tid_drop) {
                                            apply_local_queue_order(&mut state.write(), &new_order);
                                            ipc_drop.send(MessageBody::ReorderQueueTasks {
                                                queue_id: qid_drop.clone(),
                                                task_ids: new_order,
                                            });
                                        }
                                    }
                                    dragged_id.set(None);
                                    drop_target_id.set(None);
                                },
                                ondragend: move |_| {
                                    dragged_id.set(None);
                                    drop_target_id.set(None);
                                },

                                div { class: "adm-qfile-main",
                                    span { class: "adm-qfile-grip", IconGrip { size: 13 } }
                                    span { class: "adm-qfile-idx num", "{idx + 1}" }
                                    div { class: "adm-qfile-info",
                                        div { class: "adm-qfile-name-line",
                                            span { class: "adm-qfile-name", title: "{task.filename}", "{task.filename}" }
                                            span { class: "adm-status-badge", "{status_text}" }
                                            span { class: "adm-qfile-size num", "{size_text} · {pct}" }
                                        }
                                        if is_sync {
                                            div { class: "adm-qfile-sync-meta", "data-testid": "sync-meta-{tid}",
                                                span { class: "num", "{sc.files_last_attempt}: {last_attempt_text}" }
                                                span { class: "num", "{sc.files_server_mtime}: {server_mtime_text}" }
                                                label { class: "adm-check-label adm-sync-force-chk",
                                                    input {
                                                        r#type: "checkbox",
                                                        "data-testid": "chk-file-force-sync-{tid}",
                                                        checked: task.force_sync_without_validator,
                                                        onchange: move |evt| {
                                                            let checked = evt.checked();
                                                            if let Some(t) = state.write().tasks.get_mut(&tid_sync) {
                                                                t.force_sync_without_validator = checked;
                                                            }
                                                            ipc_sync.send(MessageBody::UpdateTaskProperties {
                                                                task_id: tid_sync.clone(),
                                                                url: None,
                                                                filename: None,
                                                                save_dir: None,
                                                                referer: None,
                                                                description: None,
                                                                headers: None,
                                                                speed_limit_bps: None,
                                                                expected_checksum: None,
                                                                force_sync_without_validator: Some(checked),
                                                                ignore_quota: None,
                                                            });
                                                        },
                                                    }
                                                    span { "{sc.files_force_sync}" }
                                                }
                                            }
                                        }
                                    }
                                }

                                div { class: "adm-qfile-controls",
                                    select {
                                        class: "adm-select adm-select-sm adm-qfile-move-select",
                                        title: "{sc.files_move_queue_label}",
                                        "data-testid": "select-move-queue-{tid}",
                                        value: "{task.queue_id}",
                                        onchange: move |evt| {
                                            let target_qid = evt.value();
                                            if target_qid == task_for_check.queue_id {
                                                return;
                                            }
                                            if let Some(target_q) = queues_for_change.iter().find(|q| q.queue_id == target_qid) {
                                                if can_move_task_to_queue(&task_for_check, target_q) {
                                                    ipc_move.send_and_refresh_tasks(MessageBody::MoveTask {
                                                        task_id: tid_move.clone(),
                                                        category: None,
                                                        queue_id: Some(target_qid),
                                                    });
                                                } else {
                                                    state.write().ui.transient_notice = Some(
                                                        format_rejected_drop_notice(&[task_for_check.filename.clone()], lang),
                                                    );
                                                }
                                            }
                                        },
                                        for target_q in queues_for_select.iter() {
                                            {
                                                let allowed = can_move_task_to_queue(&task, target_q);
                                                let opt_label = if allowed {
                                                    target_q.name.clone()
                                                } else {
                                                    format!("{} — {}", target_q.name, s.context_menu.completed_sync_only_hint)
                                                };
                                                rsx! {
                                                    option {
                                                        key: "opt-{tid}-{target_q.queue_id}",
                                                        value: "{target_q.queue_id}",
                                                        disabled: !allowed,
                                                        "{opt_label}"
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    button {
                                        class: "adm-mini-btn",
                                        disabled: idx == 0,
                                        title: "{sc.files_move_up}",
                                        "data-testid": "btn-move-up-{tid}",
                                        onclick: move |_| {
                                            if let Some(new_order) = step_queue_id(&ids_up, &tid_up, -1) {
                                                apply_local_queue_order(&mut state.write(), &new_order);
                                                ipc_up.send(MessageBody::ReorderQueueTasks {
                                                    queue_id: qid_up.clone(),
                                                    task_ids: new_order,
                                                });
                                            }
                                        },
                                        IconChevronUp { size: 13 }
                                    }
                                    button {
                                        class: "adm-mini-btn",
                                        disabled: idx + 1 >= total_rows,
                                        title: "{sc.files_move_down}",
                                        "data-testid": "btn-move-down-{tid}",
                                        onclick: move |_| {
                                            if let Some(new_order) = step_queue_id(&ids_down, &tid_down, 1) {
                                                apply_local_queue_order(&mut state.write(), &new_order);
                                                ipc_down.send(MessageBody::ReorderQueueTasks {
                                                    queue_id: qid_down.clone(),
                                                    task_ids: new_order,
                                                });
                                            }
                                        },
                                        IconChevronDown { size: 13 }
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
