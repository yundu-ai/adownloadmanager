use adm_ipc::{
    MessageBody, QueueType, DEFAULT_MAIN_QUEUE_MAX_CONCURRENT, DEFAULT_SYNC_INTERVAL_MINS,
    MAIN_QUEUE_ID,
};
use dioxus::prelude::*;

use crate::app::IpcHandle;
use crate::components::scheduler::helpers::queue_task_counts;
use crate::i18n::tr;
use crate::icons::{
    IconClock, IconPlay, IconPlus, IconQueueDownload, IconQueueSync, IconRefresh, IconStop,
    IconTrash, IconX,
};
use crate::state::DesktopState;

#[component]
pub fn QueueListPanel(
    mut state: Signal<DesktopState>,
    ipc: IpcHandle,
    selected_queue_id: String,
) -> Element {
    let mut create_open = use_signal(|| false);
    let mut new_name = use_signal(String::new);
    let mut new_type = use_signal(|| QueueType::Download);
    let mut new_max_concurrent = use_signal(|| DEFAULT_MAIN_QUEUE_MAX_CONCURRENT.to_string());
    let mut new_sync_mins = use_signal(|| DEFAULT_SYNC_INTERVAL_MINS.to_string());

    let snap = state.read();
    let lang = snap.ui.language;
    let queues = snap.queues.clone();
    let counts_map: Vec<(String, usize, usize, usize)> = queues
        .iter()
        .map(|q| {
            let c = queue_task_counts(&snap, &q.queue_id);
            (q.queue_id.clone(), c.active, c.queued, c.total)
        })
        .collect();
    drop(snap);

    let s = tr(lang);
    let sc = s.scheduler;
    let is_new_sync = *new_type.read() == QueueType::Sync;
    let can_create = !new_name.read().trim().is_empty();
    let ipc_create = ipc.clone();

    rsx! {
        aside { class: "adm-sched-sidebar", "data-testid": "scheduler-queue-list",
            div { class: "adm-sched-sidebar-head",
                span { class: "adm-sched-sidebar-title", "{sc.queues_heading}" }
                button {
                    class: if *create_open.read() { "adm-btn adm-btn-subtle adm-btn-xs" } else { "adm-btn adm-btn-primary adm-btn-xs" },
                    "data-testid": "btn-toggle-new-queue",
                    onclick: move |_| {
                        let next = !*create_open.read();
                        create_open.set(next);
                    },
                    if *create_open.read() {
                        IconX { size: 12 }
                        span { "{s.dialogs.cancel}" }
                    } else {
                        IconPlus { size: 12 }
                        span { "{sc.new_queue_btn}" }
                    }
                }
            }

            if *create_open.read() {
                form {
                    class: "adm-new-queue-form",
                    "data-testid": "new-queue-form",
                    onsubmit: move |evt| {
                        evt.prevent_default();
                        let name = new_name.read().trim().to_string();
                        if name.is_empty() {
                            return;
                        }
                        let qt = *new_type.read();
                        let max_c = new_max_concurrent
                            .read()
                            .trim()
                            .parse::<usize>()
                            .unwrap_or(DEFAULT_MAIN_QUEUE_MAX_CONCURRENT)
                            .clamp(1, 16);
                        let sync_mins = if qt == QueueType::Sync {
                            Some(
                                new_sync_mins
                                    .read()
                                    .trim()
                                    .parse::<u32>()
                                    .unwrap_or(DEFAULT_SYNC_INTERVAL_MINS)
                                    .max(1),
                            )
                        } else {
                            None
                        };
                        ipc_create.send(MessageBody::CreateQueue {
                            name,
                            max_concurrent: Some(max_c),
                            queue_type: qt,
                            sync_interval_mins: sync_mins,
                        });
                        new_name.set(String::new());
                        new_type.set(QueueType::Download);
                        new_max_concurrent.set(DEFAULT_MAIN_QUEUE_MAX_CONCURRENT.to_string());
                        new_sync_mins.set(DEFAULT_SYNC_INTERVAL_MINS.to_string());
                        create_open.set(false);
                    },
                    div { class: "adm-new-queue-title", "{sc.new_queue_title}" }
                    div { class: "adm-field",
                        label { class: "adm-label", "{sc.queue_type_label}" }
                        div { class: "adm-type-segment",
                            button {
                                r#type: "button",
                                class: if !is_new_sync { "adm-chip is-active" } else { "adm-chip" },
                                "data-testid": "btn-new-type-download",
                                onclick: move |_| new_type.set(QueueType::Download),
                                IconQueueDownload { size: 13 }
                                span { "{sc.queue_type_download}" }
                            }
                            button {
                                r#type: "button",
                                class: if is_new_sync { "adm-chip is-active" } else { "adm-chip" },
                                "data-testid": "btn-new-type-sync",
                                onclick: move |_| new_type.set(QueueType::Sync),
                                IconQueueSync { size: 13 }
                                span { "{sc.queue_type_sync}" }
                            }
                        }
                    }
                    div { class: "adm-field",
                        label { class: "adm-label", "{sc.queue_name_label}" }
                        input {
                            class: "adm-input adm-input-sm",
                            r#type: "text",
                            "data-testid": "input-new-queue-name",
                            placeholder: "{sc.queue_name_placeholder}",
                            value: "{new_name}",
                            oninput: move |evt| new_name.set(evt.value()),
                        }
                    }
                    div { class: "adm-form-grid-2",
                        div { class: "adm-field",
                            label { class: "adm-label", "{sc.max_concurrent_label}" }
                            input {
                                class: "adm-input adm-input-sm num",
                                r#type: "number",
                                min: "1",
                                max: "16",
                                "data-testid": "input-new-queue-concurrent",
                                value: "{new_max_concurrent}",
                                oninput: move |evt| new_max_concurrent.set(evt.value()),
                            }
                        }
                        if is_new_sync {
                            div { class: "adm-field",
                                label { class: "adm-label", "{sc.sync_interval_mins_label}" }
                                input {
                                    class: "adm-input adm-input-sm num",
                                    r#type: "number",
                                    min: "1",
                                    "data-testid": "input-new-queue-sync-mins",
                                    value: "{new_sync_mins}",
                                    oninput: move |evt| new_sync_mins.set(evt.value()),
                                }
                            }
                        }
                    }
                    div { class: "adm-new-queue-actions",
                        button {
                            r#type: "submit",
                            class: "adm-btn adm-btn-primary adm-btn-sm",
                            disabled: !can_create,
                            "data-testid": "btn-create-queue-submit",
                            "{sc.create_queue_confirm}"
                        }
                    }
                }
            }

            div { class: "adm-sched-queue-cards",
                for q in queues.into_iter() {
                    {
                        let qid = q.queue_id.clone();
                        let qid_select = qid.clone();
                        let qid_toggle = qid.clone();
                        let qid_sync = qid.clone();
                        let qid_delete = qid.clone();
                        let is_selected = selected_queue_id == qid;
                        let is_sync = q.queue_type == QueueType::Sync;
                        let is_main = qid == MAIN_QUEUE_ID;
                        let is_scheduled = q.schedule.start_enabled
                            || q.schedule.stop_enabled
                            || q.schedule.start_on_startup;
                        let running = q.running;
                        let (_, active_cnt, queued_cnt, total_cnt) = counts_map
                            .iter()
                            .find(|(id, _, _, _)| id == &qid)
                            .cloned()
                            .unwrap_or((qid.clone(), 0, 0, 0));

                        let kind_label = if is_sync {
                            sc.queue_type_sync
                        } else {
                            sc.queue_type_download
                        };
                        let kind_cls = if is_sync {
                            "adm-queue-kind is-sync"
                        } else {
                            "adm-queue-kind is-download"
                        };
                        let status_text = if running {
                            sc.status_running
                        } else {
                            sc.status_idle
                        };
                        let ipc_toggle = ipc.clone();
                        let ipc_sync = ipc.clone();
                        let ipc_del = ipc.clone();

                        rsx! {
                            div {
                                key: "sched-qcard-{qid}",
                                class: if is_selected { "adm-qcard is-selected" } else { "adm-qcard" },
                                "data-testid": "sched-queue-item-{qid}",
                                "data-queue-type": if is_sync { "sync" } else { "download" },
                                onclick: move |_| {
                                    state.write().ui.selected_scheduler_queue_id = Some(qid_select.clone());
                                },
                                div { class: "adm-qcard-top",
                                    div { class: "adm-qcard-name-wrap",
                                        span { class: if is_sync { "adm-qcard-icon is-sync" } else { "adm-qcard-icon is-download" },
                                            if is_sync {
                                                IconQueueSync { size: 15 }
                                            } else {
                                                IconQueueDownload { size: 15 }
                                            }
                                        }
                                        span { class: "adm-qcard-name", title: "{q.name}", "{q.name}" }
                                        if is_scheduled {
                                            span {
                                                class: "adm-queue-clock",
                                                title: "{s.common.scheduled_tag}",
                                                "data-testid": "sched-queue-clock-{qid}",
                                                IconClock { size: 12 }
                                            }
                                        }
                                    }
                                    span { class: "adm-qcard-live", title: "{status_text}",
                                        span { class: if running { "adm-q-dot is-running" } else { "adm-q-dot is-idle" } }
                                        span { "{status_text}" }
                                    }
                                }
                                div { class: "adm-qcard-meta",
                                    span { class: "{kind_cls}", "{kind_label}" }
                                    span { class: "adm-qcard-counts num",
                                        "{sc.active_count_label} {active_cnt} · {sc.queued_count_label} {queued_cnt} · {sc.total_count_label} {total_cnt}"
                                    }
                                }
                                div { class: "adm-qcard-actions",
                                    button {
                                        class: "adm-btn adm-btn-subtle adm-btn-xs",
                                        "data-testid": "btn-queue-toggle-{qid}",
                                        onclick: move |evt| {
                                            evt.stop_propagation();
                                            if running {
                                                ipc_toggle.send(MessageBody::StopQueue { queue_id: qid_toggle.clone() });
                                            } else {
                                                ipc_toggle.send(MessageBody::StartQueue { queue_id: qid_toggle.clone() });
                                            }
                                        },
                                        if running {
                                            IconStop { size: 11 }
                                            span { "{s.sidebar.queue_stop}" }
                                        } else {
                                            IconPlay { size: 11 }
                                            span { "{s.sidebar.queue_start}" }
                                        }
                                    }
                                    if is_sync {
                                        button {
                                            class: "adm-btn adm-btn-subtle adm-btn-xs",
                                            "data-testid": "btn-list-sync-now-{qid}",
                                            onclick: move |evt| {
                                                evt.stop_propagation();
                                                ipc_sync.send(MessageBody::TriggerSyncQueue { queue_id: qid_sync.clone() });
                                                state.write().ui.transient_notice = Some(sc.sync_triggered_notice.to_string());
                                            },
                                            IconRefresh { size: 11 }
                                            span { "{sc.sync_now_btn}" }
                                        }
                                    }
                                    button {
                                        class: "adm-btn adm-btn-subtle adm-btn-xs adm-btn-danger-ghost adm-qcard-del",
                                        disabled: is_main,
                                        title: if is_main { sc.builtin_main_protected } else { sc.delete_queue_btn },
                                        "data-testid": "btn-delete-queue-{qid}",
                                        onclick: move |evt| {
                                            evt.stop_propagation();
                                            if !is_main {
                                                ipc_del.send(MessageBody::DeleteQueue { queue_id: qid_delete.clone() });
                                            }
                                        },
                                        IconTrash { size: 12 }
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
