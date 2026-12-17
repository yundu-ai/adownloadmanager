use adm_ipc::{
    CompleteManualPublishRequest, MessageBody, PublishContentKind, PublishPlatform,
    PublishTaskDto, PublishTaskMetadata, PublishTaskStatus, PublishTaskTargetDraft,
    SubmitPublishDraftRequest,
};
use adm_platform::{OsPlatform, RealOsPlatform};
use dioxus::prelude::*;
use std::collections::HashSet;

use crate::app::IpcHandle;
use crate::i18n::tr;
use crate::icons::{IconExternalLink, IconFilm, IconPlus, IconRefresh, IconTrash, IconX};
use crate::state::{ActiveDialog, DesktopState, PublishDraftSeed};

#[component]
pub fn PublishWorkbench(mut state: Signal<DesktopState>, ipc: IpcHandle) -> Element {
    let snap = state.read();
    let lang = snap.ui.language;
    let tasks = snap.creator.filtered_publish_tasks();
    let platform_filter = snap.creator.publish_platform_filter;
    let status_filter = snap.creator.publish_status_filter;
    let all_accounts = snap.creator.publish_accounts.clone();
    let bili_accounts = snap.creator.accounts_for_platform(PublishPlatform::Bilibili);
    drop(snap);

    let c = tr(lang).creator;
    let mut show_dynamic_box = use_signal(|| false);
    let mut dynamic_acc_id = use_signal(|| {
        bili_accounts
            .iter()
            .find(|a| a.is_default)
            .or_else(|| bili_accounts.first())
            .map(|a| a.id.clone())
            .unwrap_or_default()
    });
    if dynamic_acc_id.read().is_empty() {
        if let Some(first_id) = bili_accounts
            .iter()
            .find(|a| a.is_default)
            .or_else(|| bili_accounts.first())
            .map(|a| a.id.clone())
        {
            dynamic_acc_id.set(first_id);
        }
    }
    let mut dynamic_text = use_signal(String::new);
    let mut delete_dynamic_id = use_signal(String::new);
    let expanded_logs = use_signal(HashSet::<String>::new);
    let manual_url_inputs = use_signal(std::collections::HashMap::<String, String>::new);

    let ipc_refresh = ipc.clone();
    let ipc_post_dyn = ipc.clone();
    let ipc_del_dyn = ipc.clone();

    let btn_subtle_xs = "inline-flex h-6 items-center justify-center gap-1 whitespace-nowrap rounded-md border border-border bg-card px-2 text-[11.5px] font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50";
    let btn_primary_xs = "inline-flex h-6 items-center justify-center gap-1 whitespace-nowrap rounded-md border border-primary/80 bg-primary px-2 text-[11.5px] font-semibold text-primary-foreground transition-colors hover:bg-primary/90 disabled:cursor-not-allowed disabled:opacity-50";
    let chip_active = "h-7 rounded-md border border-primary bg-accent-soft px-2.5 text-xs font-semibold text-primary transition-colors";
    let chip_idle = "h-7 rounded-md border border-border bg-background px-2.5 text-xs text-foreground transition-colors hover:bg-accent";

    rsx! {
        section { class: "flex min-h-0 flex-1 flex-col gap-3.5 overflow-y-auto px-5 pt-4 pb-6", "data-testid": "view-publish",
            header { class: "flex shrink-0 items-start justify-between gap-3.5",
                div {
                    h2 { class: "m-0 text-base font-semibold text-foreground", "{c.pub_title}" }
                    p { class: "m-0 mt-0.5 text-xs text-muted-foreground", "{c.pub_desc}" }
                }
                div { class: "flex flex-wrap items-center gap-2",
                    button {
                        class: btn_primary_xs,
                        "data-testid": "btn-new-publish-draft",
                        onclick: move |_| {
                            state
                                .write()
                                .open_dialog(ActiveDialog::PublishDraft(PublishDraftSeed::default()));
                        },
                        IconPlus { size: 12 }
                        span { "{c.pub_btn_new_draft}" }
                    }
                    button {
                        class: btn_subtle_xs,
                        "data-testid": "btn-toggle-dynamic-box",
                        onclick: move |_| {
                            let next = !*show_dynamic_box.read();
                            show_dynamic_box.set(next);
                        },
                        IconFilm { size: 12 }
                        span { "{c.pub_btn_new_dynamic}" }
                    }
                    button {
                        class: btn_subtle_xs,
                        "data-testid": "btn-refresh-publish-tasks",
                        onclick: move |_| ipc_refresh.send(MessageBody::ListPublishTasks),
                        IconRefresh { size: 12 }
                    }
                }
            }

            // Optional Bilibili Text Dynamic Quick Composer (bilibili-cli)
            if *show_dynamic_box.read() {
                section { class: "flex flex-col gap-2.5 rounded-lg border border-border bg-card px-4 py-3.5 text-card-foreground", "data-testid": "bilibili-dynamic-composer",
                    h3 { class: "m-0 inline-flex items-center gap-1.5 text-[13.5px] font-semibold", "{c.dynamic_title}" }
                    div { class: "flex flex-wrap items-center gap-2",
                        select {
                            class: "h-8 min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                            value: "{dynamic_acc_id}",
                            onchange: move |evt| dynamic_acc_id.set(evt.value()),
                            for acc in bili_accounts.iter() {
                                option { key: "dyn-acc-{acc.id}", value: "{acc.id}", "{acc.alias}" }
                            }
                        }
                        input {
                            class: "h-8 min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                            style: "flex: 1;",
                            placeholder: "{c.dynamic_placeholder}",
                            value: "{dynamic_text}",
                            oninput: move |evt| dynamic_text.set(evt.value()),
                        }
                        button {
                            class: btn_primary_xs,
                            "data-testid": "btn-post-bili-dynamic",
                            disabled: dynamic_acc_id.read().is_empty() || dynamic_text.read().trim().is_empty(),
                            onclick: move |_| {
                                let txt = dynamic_text.read().trim().to_string();
                                let aid = dynamic_acc_id.read().clone();
                                if !aid.is_empty() && !txt.is_empty() {
                                    ipc_post_dyn.send(MessageBody::SubmitPublishDraft(
                                        SubmitPublishDraftRequest {
                                            targets: vec![PublishTaskTargetDraft {
                                                platform: PublishPlatform::Bilibili,
                                                account_id: aid,
                                                adapter_override: None,
                                                metadata: None,
                                            }],
                                            content_kind: PublishContentKind::TextDynamic,
                                            title: txt.chars().take(40).collect(),
                                            default_metadata: PublishTaskMetadata {
                                                text_dynamic: Some(txt),
                                                ..Default::default()
                                            },
                                            confirm_start: true,
                                            ..Default::default()
                                        },
                                    ));
                                    dynamic_text.set(String::new());
                                }
                            },
                            "{c.dynamic_btn_post}"
                        }
                    }
                    div { class: "flex flex-wrap items-center gap-2",
                        input {
                            class: "h-8 min-w-0 flex-1 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                            placeholder: "{c.dynamic_delete_id_placeholder}",
                            value: "{delete_dynamic_id}",
                            oninput: move |evt| delete_dynamic_id.set(evt.value()),
                        }
                        button {
                            class: btn_subtle_xs,
                            disabled: dynamic_acc_id.read().is_empty() || delete_dynamic_id.read().trim().is_empty(),
                            onclick: move |_| {
                                ipc_del_dyn.send(MessageBody::DeleteBilibiliDynamic {
                                    account_id: dynamic_acc_id.read().clone(),
                                    dynamic_id: delete_dynamic_id.read().trim().to_string(),
                                });
                                delete_dynamic_id.set(String::new());
                            },
                            "{c.dynamic_btn_delete}"
                        }
                    }
                }
            }

            // Platform + Status Filter Bar
            div { class: "flex flex-wrap items-center gap-2", "data-testid": "publish-filters",
                for (opt, label) in [
                    (None, c.pub_filter_all),
                    (Some(PublishPlatform::Bilibili), c.acc_platform_bili),
                    (Some(PublishPlatform::Douyin), c.acc_platform_douyin),
                ] {
                    button {
                        class: if platform_filter == opt { chip_active } else { chip_idle },
                        onclick: move |_| state.write().creator.publish_platform_filter = opt,
                        "{label}"
                    }
                }
                for (st_opt, st_lbl) in [
                    (None, c.pub_filter_all),
                    (Some(PublishTaskStatus::Draft), "draft"),
                    (Some(PublishTaskStatus::Queued), "queued"),
                    (Some(PublishTaskStatus::Uploading), "uploading"),
                    (Some(PublishTaskStatus::PendingManual), "pending_manual"),
                    (Some(PublishTaskStatus::Published), "published"),
                    (Some(PublishTaskStatus::Failed), "failed"),
                ] {
                    button {
                        class: if status_filter == st_opt { chip_active } else { chip_idle },
                        onclick: move |_| state.write().creator.publish_status_filter = st_opt,
                        "{st_lbl}"
                    }
                }
            }

            // Publish Task List
            if tasks.is_empty() {
                section { class: "flex flex-col gap-2.5 rounded-lg border border-border bg-card px-4 py-3.5 text-card-foreground",
                    p { class: "m-0 text-[11px] text-muted-foreground", "{c.pub_empty}" }
                }
            } else {
                div { class: "grid grid-cols-[repeat(auto-fill,minmax(320px,1fr))] gap-3",
                    for task in tasks {
                        {
                            let nickname = all_accounts
                                .iter()
                                .find(|a| a.id == task.account_id)
                                .and_then(|a| a.remote_nickname.clone());
                            render_publish_task_card(
                                task,
                                nickname,
                                ipc.clone(),
                                expanded_logs,
                                manual_url_inputs,
                                c,
                            )
                        }
                    }
                }
            }
        }
    }
}

fn status_pill_class(st: PublishTaskStatus) -> &'static str {
    match st {
        PublishTaskStatus::Published => {
            "inline-flex items-center gap-1 rounded-full border border-status-ok/45 bg-accent-soft px-2 py-0.5 text-[11px] text-status-ok"
        }
        PublishTaskStatus::Failed => {
            "inline-flex items-center gap-1 rounded-full border border-status-danger/45 bg-danger-soft px-2 py-0.5 text-[11px] text-status-danger"
        }
        PublishTaskStatus::Uploading | PublishTaskStatus::PendingManual | PublishTaskStatus::Queued => {
            "inline-flex items-center gap-1 rounded-full border border-status-warn/45 bg-warning-soft px-2 py-0.5 text-[11px] text-status-warn"
        }
        PublishTaskStatus::Draft => {
            "inline-flex items-center gap-1 rounded-full border border-border bg-muted px-2 py-0.5 text-[11px] text-foreground"
        }
    }
}

fn render_publish_task_card(
    task: PublishTaskDto,
    account_nickname: Option<String>,
    ipc: IpcHandle,
    mut expanded_logs: Signal<HashSet<String>>,
    mut manual_url_inputs: Signal<std::collections::HashMap<String, String>>,
    c: &'static crate::i18n::CreatorStrings,
) -> Element {
    let tid = task.id.clone();
    let manual_url_val = manual_url_inputs
        .read()
        .get(&tid)
        .cloned()
        .unwrap_or_default();
    let id_url_input = tid.clone();
    let id_url_read = tid.clone();
    let logs_open = expanded_logs.read().contains(&tid);
    let can_cancel = matches!(
        task.status,
        PublishTaskStatus::Draft
            | PublishTaskStatus::Queued
            | PublishTaskStatus::Uploading
            | PublishTaskStatus::PendingManual
    );
    let can_retry = matches!(task.status, PublishTaskStatus::Failed | PublishTaskStatus::Draft);
    let is_manual = task.status == PublishTaskStatus::PendingManual;

    let ipc_cancel = ipc.clone();
    let ipc_retry = ipc.clone();
    let ipc_del = ipc.clone();
    let ipc_rehandoff = ipc.clone();
    let ipc_mark_done = ipc.clone();
    let ipc_match_cli = ipc.clone();

    let id_cancel = tid.clone();
    let id_retry = tid.clone();
    let id_del = tid.clone();
    let id_rehandoff = tid.clone();
    let id_done = tid.clone();
    let id_match = tid.clone();
    let id_logs = tid.clone();
    let remote_url_open = task.remote_url.clone();

    let btn_subtle_xs = "inline-flex h-6 items-center justify-center gap-1 whitespace-nowrap rounded-md border border-border bg-card px-2 text-[11.5px] font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50";
    let btn_primary_xs = "inline-flex h-6 items-center justify-center gap-1 whitespace-nowrap rounded-md border border-primary/80 bg-primary px-2 text-[11.5px] font-semibold text-primary-foreground transition-colors hover:bg-primary/90 disabled:cursor-not-allowed disabled:opacity-50";

    rsx! {
        div {
            key: "ptask-{tid}",
            class: "flex flex-col gap-2 rounded-lg border border-border bg-card px-3.5 py-3 text-card-foreground",
            "data-testid": "publish-task-card-{tid}",
            div { class: "flex items-center justify-between gap-2",
                strong { "{task.title}" }
                div { class: "flex flex-wrap items-center gap-1.5",
                    span { class: "inline-flex items-center gap-1 rounded-full border border-border bg-muted px-2 py-0.5 text-[11px] text-foreground", "{task.platform.as_str()}" }
                    if !task.account_alias.is_empty() {
                        span { class: "inline-flex items-center gap-1 rounded-full border border-border bg-muted px-2 py-0.5 text-[11px] text-foreground",
                            if let Some(ref nick) = account_nickname {
                                "{task.account_alias} ({nick})"
                            } else {
                                "{task.account_alias}"
                            }
                        }
                    }
                    span { class: "{status_pill_class(task.status)}", "{task.status.as_str()}" }
                }
            }

            div { class: "h-1.5 overflow-hidden rounded-full bg-border",
                div {
                    class: "h-full bg-primary transition-[width] duration-150 ease-out",
                    style: "width: {task.progress_percent}%;",
                }
            }
            div { class: "text-[11px] text-muted-foreground num",
                "{task.adapter_kind.as_str()} · {task.progress_percent}% · {task.media_files.len()} file(s)"
            }

            if let Some(ref err) = task.error_message {
                div { class: "rounded-md border border-status-warn/40 bg-warning-soft px-2.5 py-2 text-xs text-foreground", "{err}" }
            }

            if let Some(ref url) = task.remote_url {
                div { class: "flex flex-wrap items-center gap-2",
                    span { class: "text-[11px] text-muted-foreground num", "{url}" }
                    if let Some(open_url) = remote_url_open {
                        button {
                            class: btn_subtle_xs,
                            onclick: move |_| {
                                let _ = RealOsPlatform.open_url(&open_url);
                            },
                            IconExternalLink { size: 12 }
                            span { "{c.pub_btn_open_remote}" }
                        }
                    }
                }
            }

            div { class: "flex flex-wrap items-center gap-2",
                if is_manual {
                    input {
                        class: "h-8 min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                        style: "min-width: 160px; flex: 1;",
                        placeholder: "https://www.douyin.com/video/...",
                        value: "{manual_url_val}",
                        oninput: move |evt| {
                            manual_url_inputs
                                .write()
                                .insert(id_url_input.clone(), evt.value());
                        },
                    }
                    button {
                        class: btn_subtle_xs,
                        "data-testid": "btn-pub-rehandoff",
                        onclick: move |_| {
                            ipc_rehandoff.send(MessageBody::TriggerManualPublishHandoff {
                                publish_task_id: id_rehandoff.clone(),
                            });
                        },
                        "{c.pub_btn_rehandoff}"
                    }
                    button {
                        class: btn_primary_xs,
                        "data-testid": "btn-pub-mark-done",
                        onclick: move |_| {
                            let url_opt = manual_url_inputs
                                .read()
                                .get(&id_url_read)
                                .map(|s| s.trim().to_string())
                                .filter(|s| !s.is_empty());
                            ipc_mark_done.send(MessageBody::CompleteManualPublishTask(
                                CompleteManualPublishRequest {
                                    publish_task_id: id_done.clone(),
                                    remote_id: None,
                                    remote_url: url_opt,
                                    match_latest_via_cli: false,
                                },
                            ));
                        },
                        "{c.pub_btn_mark_done}"
                    }
                    button {
                        class: btn_subtle_xs,
                        "data-testid": "btn-pub-match-cli",
                        onclick: move |_| {
                            ipc_match_cli.send(MessageBody::CompleteManualPublishTask(
                                CompleteManualPublishRequest {
                                    publish_task_id: id_match.clone(),
                                    remote_id: None,
                                    remote_url: None,
                                    match_latest_via_cli: true,
                                },
                            ));
                        },
                        "{c.pub_btn_match_cli}"
                    }
                }
                if can_retry {
                    button {
                        class: btn_primary_xs,
                        onclick: move |_| {
                            ipc_retry.send(MessageBody::RetryPublishTask {
                                publish_task_id: id_retry.clone(),
                            });
                        },
                        "{c.pub_btn_retry}"
                    }
                }
                if can_cancel {
                    button {
                        class: btn_subtle_xs,
                        onclick: move |_| {
                            ipc_cancel.send(MessageBody::CancelPublishTask {
                                publish_task_id: id_cancel.clone(),
                            });
                        },
                        IconX { size: 11 }
                        span { "{c.pub_btn_cancel}" }
                    }
                }
                if !task.logs_tail.trim().is_empty() {
                    button {
                        class: btn_subtle_xs,
                        onclick: move |_| {
                            let mut set = expanded_logs.write();
                            if !set.remove(&id_logs) {
                                set.insert(id_logs.clone());
                            }
                        },
                        "{c.pub_logs_toggle}"
                    }
                }
                button {
                    class: btn_subtle_xs,
                    onclick: move |_| {
                        ipc_del.send(MessageBody::DeletePublishTask {
                            publish_task_id: id_del.clone(),
                        });
                        ipc_del.send(MessageBody::ListPublishTasks);
                    },
                    IconTrash { size: 11 }
                    span { "{c.pub_btn_delete}" }
                }
            }

            if logs_open && !task.logs_tail.trim().is_empty() {
                pre { class: "max-h-[140px] overflow-y-auto whitespace-pre-wrap rounded-md border border-border bg-muted/60 p-2 font-mono text-[11px]", "{task.logs_tail}" }
            }
        }
    }
}
