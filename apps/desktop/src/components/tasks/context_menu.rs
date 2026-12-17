use adm_ipc::{MessageBody, QueueType};
use dioxus::prelude::*;

use crate::app::IpcHandle;
use crate::i18n::tr;
use crate::icons::{
    IconBroom, IconCopy, IconEdit, IconExternalLink, IconFilm, IconFolder, IconFolderOpen,
    IconQueueDownload, IconQueueSync, IconRefresh, IconRotateCcw, IconTrash,
};
use crate::state::{
    can_move_tasks_to_queue, is_completed_status, is_video_download_task, ActiveDialog,
    DesktopState, PublishDraftSeed,
};
use crate::window_ops::write_clipboard_text;

#[derive(Debug, Clone, PartialEq)]
pub struct ContextMenuState {
    pub task_id: String,
    pub x: f32,
    pub y: f32,
}

#[component]
pub fn TaskContextMenu(
    mut state: Signal<DesktopState>,
    ipc: IpcHandle,
    mut menu_state: Signal<Option<ContextMenuState>>,
) -> Element {
    let mut sub_open = use_signal(|| Option::<&'static str>::None);

    let Some(ctx) = menu_state.read().clone() else {
        return rsx! {};
    };

    let snap = state.read();
    let lang = snap.ui.language;
    let Some(primary) = snap.tasks.get(&ctx.task_id).cloned() else {
        return rsx! {};
    };
    let selected_ids: Vec<String> = if snap.selected_ids.is_empty() {
        vec![primary.task_id.clone()]
    } else {
        snap.selected_ids.clone()
    };
    let selected_tasks: Vec<_> = selected_ids
        .iter()
        .filter_map(|id| snap.tasks.get(id))
        .collect();
    let categories = snap.categories.clone();
    let queues_with_allowed: Vec<(adm_ipc::QueueDto, bool)> = snap
        .queues
        .iter()
        .map(|q| (q.clone(), can_move_tasks_to_queue(&selected_tasks, q)))
        .collect();
    let primary_is_unfinished = !is_completed_status(&primary.status);
    let primary_for_publish = primary.clone();
    let primary_refreshing = primary.awaiting_address_refresh;
    let primary_url = primary.url.clone();
    drop(snap);

    let s = tr(lang);
    let cm = s.context_menu;
    let menu_x = ctx.x.max(8.0);
    let menu_y = ctx.y.max(8.0);

    let tid_prog = primary.task_id.clone();
    let tid_open = primary.task_id.clone();
    let tid_reveal = primary.task_id.clone();
    let tid_props = primary.task_id.clone();
    let tid_refresh = primary.task_id.clone();
    let ids_redl = selected_ids.clone();
    let ids_batch_dir = selected_ids.clone();
    let ids_delete = selected_ids.clone();

    let ipc_open = ipc.clone();
    let ipc_reveal = ipc.clone();
    let ipc_refresh = ipc.clone();
    let ipc_redl = ipc.clone();
    let ipc_clear = ipc.clone();
    let item_cls = "flex items-center gap-2 w-full px-[9px] py-1.5 border-0 rounded-sm bg-transparent text-popover-foreground text-[12.5px] text-left hover:bg-accent disabled:opacity-45 disabled:cursor-not-allowed transition-colors";
    let item_disabled_cls = "flex items-center gap-2 w-full px-[9px] py-1.5 border-0 rounded-sm bg-transparent text-popover-foreground text-[12.5px] text-left opacity-45 cursor-not-allowed transition-colors";
    let item_danger_cls = "flex items-center gap-2 w-full px-[9px] py-1.5 border-0 rounded-sm bg-transparent text-status-danger text-[12.5px] text-left hover:bg-danger-soft disabled:opacity-45 disabled:cursor-not-allowed transition-colors";
    let sep_cls = "h-px my-1 mx-0.5 bg-border";
    let submenu_cls = "absolute -top-1 left-[calc(100%+4px)] min-w-[184px] max-h-[260px] overflow-y-auto p-[5px] rounded-lg border border-border bg-popover shadow-[0_12px_28px_oklch(0_0_0/20%)] flex flex-col gap-0.5";

    rsx! {
        div {
            class: "fixed inset-0 z-60",
            onclick: move |_| menu_state.set(None),
            oncontextmenu: move |evt| {
                evt.prevent_default();
                menu_state.set(None);
            },
            div {
                class: "fixed z-61 min-w-[224px] p-[5px] rounded-lg border border-border bg-popover text-popover-foreground shadow-[0_14px_36px_oklch(0_0_0/20%)] flex flex-col gap-0.5",
                "data-testid": "task-context-menu",
                style: "left: {menu_x}px; top: {menu_y}px;",
                onclick: move |evt| evt.stop_propagation(),

                button {
                    class: item_cls,
                    "data-testid": "ctx-progress-window",
                    onclick: move |_| {
                        state.write().request_progress_window(tid_prog.clone());
                        menu_state.set(None);
                    },
                    IconExternalLink { size: 14 }
                    span { "{cm.open_progress_window}" }
                }
                button {
                    class: item_cls,
                    onclick: move |_| {
                        ipc_open.send(MessageBody::OpenTaskFile { task_id: tid_open.clone() });
                        menu_state.set(None);
                    },
                    IconFolderOpen { size: 14 }
                    span { "{cm.open_file}" }
                }
                button {
                    class: item_cls,
                    onclick: move |_| {
                        ipc_reveal.send(MessageBody::RevealTaskInFolder { task_id: tid_reveal.clone() });
                        menu_state.set(None);
                    },
                    IconFolder { size: 14 }
                    span { "{cm.reveal_in_folder}" }
                }
                button {
                    class: item_cls,
                    onclick: move |_| {
                        let _ = write_clipboard_text(&primary_url);
                        menu_state.set(None);
                    },
                    IconCopy { size: 14 }
                    span { "{cm.copy_url}" }
                }
                if !primary_is_unfinished && is_video_download_task(&primary_for_publish) {
                    button {
                        class: item_cls,
                        "data-testid": "ctx-publish-platform",
                        onclick: move |_| {
                            let seed = PublishDraftSeed::from_download_task(&primary_for_publish);
                            state.write().open_dialog(ActiveDialog::PublishDraft(seed));
                            menu_state.set(None);
                        },
                        IconFilm { size: 14 }
                        span { "{s.creator.action_publish_to_platform}" }
                    }
                }

                div { class: sep_cls }

                button {
                    class: item_cls,
                    "data-testid": "ctx-properties",
                    onclick: move |_| {
                        state.write().open_dialog(ActiveDialog::TaskProperties {
                            task_id: tid_props.clone(),
                        });
                        menu_state.set(None);
                    },
                    IconEdit { size: 14 }
                    span { "{cm.properties}" }
                }
                if primary_is_unfinished {
                    button {
                        class: item_cls,
                        "data-testid": "ctx-address-refresh",
                        onclick: move |_| {
                            if primary_refreshing {
                                ipc_refresh.send_and_refresh_tasks(MessageBody::CancelAddressRefresh {
                                    task_id: tid_refresh.clone(),
                                });
                            } else {
                                ipc_refresh.send_and_refresh_tasks(MessageBody::BeginAddressRefresh {
                                    task_id: tid_refresh.clone(),
                                });
                            }
                            menu_state.set(None);
                        },
                        IconRefresh { size: 14 }
                        span {
                            if primary_refreshing { "{cm.cancel_address_refresh}" } else { "{cm.begin_address_refresh}" }
                        }
                    }
                }
                button {
                    class: item_cls,
                    onclick: move |_| {
                        for tid in ids_redl.iter() {
                            ipc_redl.send(MessageBody::RedownloadTask { task_id: tid.clone() });
                        }
                        ipc_redl.send(MessageBody::ListTasks);
                        menu_state.set(None);
                    },
                    IconRotateCcw { size: 14 }
                    span { "{cm.redownload}" }
                }

                div { class: sep_cls }

                // Submenu: Move to Category
                div {
                    class: "relative",
                    button {
                        class: item_cls,
                        onclick: move |_| {
                            let next = if *sub_open.read() == Some("cat") { None } else { Some("cat") };
                            sub_open.set(next);
                        },
                        IconFolder { size: 14 }
                        span { "{cm.move_to_category}" }
                        span { class: "ml-auto text-muted-foreground text-[11px]", "▸" }
                    }
                    if *sub_open.read() == Some("cat") {
                        div { class: submenu_cls, "data-testid": "ctx-submenu-category",
                            if categories.is_empty() {
                                div { class: "px-[9px] py-1.5 text-[11.5px] text-muted-foreground", "{cm.no_categories}" }
                            } else {
                                for cat in categories.into_iter() {
                                    {
                                        let cat_name = cat.name.clone();
                                        let ids_c = selected_ids.clone();
                                        let ipc_c = ipc.clone();
                                        rsx! {
                                            button {
                                                key: "ctx-cat-{cat.id}",
                                                class: item_cls,
                                                onclick: move |_| {
                                                    for tid in ids_c.iter() {
                                                        ipc_c.send(MessageBody::MoveTask {
                                                            task_id: tid.clone(),
                                                            category: Some(cat_name.clone()),
                                                            queue_id: None,
                                                        });
                                                    }
                                                    ipc_c.send(MessageBody::ListTasks);
                                                    menu_state.set(None);
                                                },
                                                span { "{cat.name}" }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                // Submenu: Move to Queue (enforces completed -> Sync Queue ONLY)
                div {
                    class: "relative",
                    button {
                        class: item_cls,
                        "data-testid": "ctx-move-queue-trigger",
                        onclick: move |_| {
                            let next = if *sub_open.read() == Some("queue") { None } else { Some("queue") };
                            sub_open.set(next);
                        },
                        IconQueueDownload { size: 14 }
                        span { "{cm.move_to_queue}" }
                        span { class: "ml-auto text-muted-foreground text-[11px]", "▸" }
                    }
                    if *sub_open.read() == Some("queue") {
                        div { class: submenu_cls, "data-testid": "ctx-submenu-queue",
                            for (queue, allowed) in queues_with_allowed.into_iter() {
                                {
                                    let qid = queue.queue_id.clone();
                                    let is_sync = queue.queue_type == QueueType::Sync;
                                    let ids_q = selected_ids.clone();
                                    let ipc_q = ipc.clone();
                                    let hint = if allowed { "" } else { cm.completed_sync_only_hint };
                                    rsx! {
                                        button {
                                            key: "ctx-q-{qid}",
                                            class: if allowed { item_cls } else { item_disabled_cls },
                                            disabled: !allowed,
                                            title: "{hint}",
                                            "data-queue-allowed": if allowed { "true" } else { "false" },
                                            onclick: move |_| {
                                                if !allowed {
                                                    return;
                                                }
                                                for tid in ids_q.iter() {
                                                    ipc_q.send(MessageBody::MoveTask {
                                                        task_id: tid.clone(),
                                                        category: None,
                                                        queue_id: Some(qid.clone()),
                                                    });
                                                }
                                                ipc_q.send(MessageBody::ListTasks);
                                                menu_state.set(None);
                                            },
                                            if is_sync {
                                                IconQueueSync { size: 13 }
                                            } else {
                                                IconQueueDownload { size: 13 }
                                            }
                                            span { "{queue.name}" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                button {
                    class: item_cls,
                    "data-testid": "ctx-batch-save-dir",
                    onclick: move |_| {
                        state.write().open_dialog(ActiveDialog::BatchSaveDir {
                            task_ids: ids_batch_dir.clone(),
                        });
                        menu_state.set(None);
                    },
                    IconFolderOpen { size: 14 }
                    span { "{cm.batch_save_dir}" }
                }

                div { class: sep_cls }

                button {
                    class: item_cls,
                    "data-testid": "ctx-clear-completed",
                    onclick: move |_| {
                        ipc_clear.send_and_refresh_tasks(MessageBody::ClearCompletedTasks {
                            delete_files: false,
                        });
                        menu_state.set(None);
                    },
                    IconBroom { size: 14 }
                    span { "{cm.clear_completed}" }
                }
                button {
                    class: item_danger_cls,
                    "data-testid": "ctx-delete-tasks",
                    onclick: move |_| {
                        state.write().open_dialog(ActiveDialog::DeleteTasks {
                            task_ids: ids_delete.clone(),
                        });
                        menu_state.set(None);
                    },
                    IconTrash { size: 14 }
                    span { "{cm.delete_tasks}" }
                }
            }
        }
    }
}
