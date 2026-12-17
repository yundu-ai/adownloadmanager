use adm_ipc::MessageBody;
use dioxus::prelude::*;
use std::collections::HashMap;
use std::path::Path;

use crate::app::IpcHandle;
use crate::format::parent_dir_of;
use crate::headers::encode_basic_auth;
use crate::i18n::tr;
use crate::icons::{IconFolderOpen, IconPlus, IconRefresh, IconTrash, IconX};
use crate::state::{is_completed_status, DesktopState};
use crate::window_ops::pick_directory;

#[component]
pub fn TaskPropertiesDialog(
    mut state: Signal<DesktopState>,
    ipc: IpcHandle,
    task_id: String,
) -> Element {
    let snap = state.read();
    let lang = snap.ui.language;
    let Some(task) = snap.tasks.get(&task_id).cloned() else {
        return rsx! {};
    };
    drop(snap);

    let initial_dir = parent_dir_of(&task.output_path);
    let initial_headers = sorted_non_referer_headers(&task.headers);
    let initial_next_row_id = initial_headers.len() as u64 + 1;

    let mut tracked_id = use_signal(|| task.task_id.clone());
    let mut url_input = use_signal(|| task.url.clone());
    let mut filename_input = use_signal(|| task.filename.clone());
    let mut save_dir_input = use_signal(|| initial_dir.clone());
    let mut referer_input = use_signal(|| task.referer.clone().unwrap_or_default());
    let mut description_input = use_signal(|| task.description.clone().unwrap_or_default());
    let mut header_rows = use_signal(|| initial_headers);
    let mut next_row_id = use_signal(|| initial_next_row_id);
    let mut username_input = use_signal(String::new);
    let mut password_input = use_signal(String::new);
    let mut speed_limit_input = use_signal(|| {
        task.speed_limit_bps
            .filter(|&b| b > 0)
            .map(|b| (b / 1024).max(1).to_string())
            .unwrap_or_default()
    });
    let mut checksum_input = use_signal(|| task.expected_checksum.clone().unwrap_or_default());
    let mut ignore_quota = use_signal(|| task.ignore_quota);
    let mut force_sync = use_signal(|| task.force_sync_without_validator);

    if *tracked_id.read() != task.task_id {
        let rows = sorted_non_referer_headers(&task.headers);
        next_row_id.set(rows.len() as u64 + 1);
        tracked_id.set(task.task_id.clone());
        url_input.set(task.url.clone());
        filename_input.set(task.filename.clone());
        save_dir_input.set(parent_dir_of(&task.output_path));
        referer_input.set(task.referer.clone().unwrap_or_default());
        description_input.set(task.description.clone().unwrap_or_default());
        header_rows.set(rows);
        username_input.set(String::new());
        password_input.set(String::new());
        speed_limit_input.set(
            task.speed_limit_bps
                .filter(|&b| b > 0)
                .map(|b| (b / 1024).max(1).to_string())
                .unwrap_or_default(),
        );
        checksum_input.set(task.expected_checksum.clone().unwrap_or_default());
        ignore_quota.set(task.ignore_quota);
        force_sync.set(task.force_sync_without_validator);
    }

    let s = tr(lang);
    let d = s.dialogs;
    let insp = s.inspector;
    let is_unfinished = !is_completed_status(&task.status);
    let is_refreshing = task.awaiting_address_refresh;
    let orig_filename = task.filename.clone();
    let orig_dir = initial_dir;
    let actual_checksum = task
        .actual_checksum
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string);
    let checksum_badge = task
        .checksum_status
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|st| match st {
            "verified" | "match" => (
                "inline-flex h-[22px] items-center gap-1 rounded-full bg-accent-soft px-2 text-[11.5px] font-semibold text-status-ok",
                insp.checksum_verified,
            ),
            "mismatch" => (
                "inline-flex h-[22px] items-center gap-1 rounded-full bg-danger-soft px-2 text-[11.5px] font-semibold text-status-danger",
                insp.checksum_mismatch,
            ),
            _ => (
                "inline-flex h-[22px] items-center gap-1 rounded-full bg-info-soft px-2 text-[11.5px] font-semibold text-status-info",
                insp.checksum_computed,
            ),
        });
    let post_process_res = task
        .post_process_result
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string);
    let has_verification_results =
        actual_checksum.is_some() || checksum_badge.is_some() || post_process_res.is_some();

    let tid_refresh = task.task_id.clone();
    let tid_save = task.task_id.clone();
    let ipc_refresh = ipc.clone();
    let ipc_save = ipc.clone();
    let rows_snap = header_rows.read().clone();

    rsx! {
        div {
            class: "adm-modal-backdrop fixed inset-0 z-80 flex items-center justify-center bg-black/45 p-5 backdrop-blur-[2px]",
            "data-testid": "dialog-task-properties",
            onclick: move |_| state.write().close_dialog(),
            onkeydown: move |evt| {
                if evt.key() == Key::Escape {
                    evt.stop_propagation();
                    state.write().close_dialog();
                }
            },
            div {
                class: "flex max-h-[calc(100vh-44px)] w-full max-w-[640px] flex-col overflow-hidden rounded-xl border border-border bg-card text-card-foreground shadow-2xl",
                onclick: move |evt| evt.stop_propagation(),

                div { class: "flex shrink-0 items-center justify-between gap-3 border-b border-border bg-sidebar px-4 py-3.5",
                    h3 { class: "m-0 inline-flex items-center gap-1.5 text-[14.5px] font-semibold", "{d.properties_title}" }
                    button {
                        class: "inline-flex h-8 w-8 items-center justify-center whitespace-nowrap rounded-md border border-border bg-card p-0 text-[12.5px] font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                        title: "{d.close}",
                        onclick: move |_| state.write().close_dialog(),
                        IconX { size: 15 }
                    }
                }

                div { class: "flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-4",
                    // URL
                    div { class: "flex min-w-0 flex-col gap-1.5",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.url_label}" }
                        input {
                            class: "h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                            r#type: "url",
                            "data-testid": "input-prop-url",
                            value: "{url_input}",
                            oninput: move |evt| url_input.set(evt.value()),
                        }
                    }

                    // Filename + Save Directory
                    div { class: "grid grid-cols-2 gap-2.5",
                        div { class: "flex min-w-0 flex-col gap-1.5",
                            label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.filename_label}" }
                            input {
                                class: "h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                                r#type: "text",
                                "data-testid": "input-prop-filename",
                                value: "{filename_input}",
                                oninput: move |evt| filename_input.set(evt.value()),
                            }
                        }
                        div { class: "flex min-w-0 flex-col gap-1.5",
                            label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.save_dir_label}" }
                            div { class: "flex w-full items-center gap-1.5",
                                input {
                                    class: "h-8 min-w-0 flex-1 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                                    r#type: "text",
                                    "data-testid": "input-prop-save-dir",
                                    value: "{save_dir_input}",
                                    oninput: move |evt| save_dir_input.set(evt.value()),
                                }
                                button {
                                    class: "inline-flex h-7 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-border bg-card px-2.5 text-xs font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                                    onclick: move |_| {
                                        let cur = save_dir_input.read().clone();
                                        let init = (!cur.trim().is_empty()).then(|| Path::new(cur.as_str()));
                                        if let Some(picked) = pick_directory(init) {
                                            save_dir_input.set(picked.display().to_string());
                                        }
                                    },
                                    IconFolderOpen { size: 13 }
                                    span { "{d.browse}" }
                                }
                            }
                        }
                    }

                    // Referer + Description
                    div { class: "grid grid-cols-2 gap-2.5",
                        div { class: "flex min-w-0 flex-col gap-1.5",
                            label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.referer_label}" }
                            input {
                                class: "h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                                r#type: "url",
                                value: "{referer_input}",
                                oninput: move |evt| referer_input.set(evt.value()),
                            }
                        }
                        div { class: "flex min-w-0 flex-col gap-1.5",
                            label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.description_label}" }
                            input {
                                class: "h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                                r#type: "text",
                                value: "{description_input}",
                                oninput: move |evt| description_input.set(evt.value()),
                            }
                        }
                    }

                    // Speed Limit + Expected Checksum
                    div { class: "grid grid-cols-2 gap-2.5",
                        div { class: "flex min-w-0 flex-col gap-1.5",
                            label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.speed_limit_kbps_label}" }
                            input {
                                class: "h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20 num",
                                r#type: "number",
                                min: "0",
                                value: "{speed_limit_input}",
                                oninput: move |evt| speed_limit_input.set(evt.value()),
                            }
                        }
                        div { class: "flex min-w-0 flex-col gap-1.5",
                            label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.expected_checksum_label}" }
                            input {
                                class: "h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20 num",
                                r#type: "text",
                                value: "{checksum_input}",
                                oninput: move |evt| checksum_input.set(evt.value()),
                            }
                        }
                    }

                    // Read-only Checksum & Post-Process Verification Results (US36)
                    if has_verification_results {
                        div {
                            class: "flex flex-col gap-2 rounded-md border border-border bg-sidebar px-3 py-2.5",
                            "data-testid": "prop-checksum-postprocess",
                            div { class: "flex items-center justify-between gap-2",
                                span { class: "text-[11.5px] font-semibold text-muted-foreground", "{insp.checksum_title}" }
                                if let Some((cls, txt)) = checksum_badge {
                                    span {
                                        class: "{cls}",
                                        "data-testid": "prop-checksum-status",
                                        "{txt}"
                                    }
                                }
                            }
                            if let Some(ref actual) = actual_checksum {
                                div { class: "flex flex-col gap-0.5 text-[11.5px]",
                                    span { class: "text-[11px] text-muted-foreground", "{insp.checksum_actual}" }
                                    code {
                                        class: "block break-all rounded bg-muted px-2 py-1 text-[11px] num",
                                        "data-testid": "prop-actual-checksum",
                                        "{actual}"
                                    }
                                }
                            }
                            if let Some(ref pp) = post_process_res {
                                div { class: "flex flex-col gap-0.5 text-[11.5px]",
                                    span { class: "text-[11px] text-muted-foreground", "{insp.post_process_label}" }
                                    span {
                                        class: "text-foreground",
                                        "data-testid": "prop-post-process-result",
                                        "{pp}"
                                    }
                                }
                            }
                        }
                    }

                    // Flags: Ignore Quota & Force Sync Without Validator
                    div { class: "flex flex-wrap gap-4",
                        label { class: "inline-flex cursor-pointer items-center gap-1.5 text-[12.5px]",
                            input {
                                r#type: "checkbox",
                                checked: *ignore_quota.read(),
                                onchange: move |evt| ignore_quota.set(evt.checked()),
                            }
                            span { "{s.inspector.ignore_quota_label}" }
                        }
                        label { class: "inline-flex cursor-pointer items-center gap-1.5 text-[12.5px]",
                            input {
                                r#type: "checkbox",
                                "data-testid": "chk-force-sync",
                                checked: *force_sync.read(),
                                onchange: move |evt| force_sync.set(evt.checked()),
                            }
                            span { "{d.force_sync_label}" }
                        }
                    }

                    // Echoed Non-Sensitive Custom HTTP Headers Incremental Editor
                    div { class: "flex flex-col gap-2 rounded-md border border-border bg-sidebar px-3 py-2.5", "data-testid": "prop-headers-editor",
                        div { class: "flex items-center justify-between gap-2",
                            span { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.custom_headers_label}" }
                            button {
                                class: "inline-flex h-6 items-center justify-center gap-1 whitespace-nowrap rounded-md border border-border bg-card px-2 text-[11.5px] font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                                "data-testid": "btn-add-header-row",
                                onclick: move |_| {
                                    let id = *next_row_id.read();
                                    next_row_id.set(id + 1);
                                    header_rows.write().push((id, String::new(), String::new()));
                                },
                                IconPlus { size: 12 }
                                span { "{d.headers_add_row}" }
                            }
                        }
                        for (row_id, k, v) in rows_snap.into_iter() {
                            div { key: "hdr-row-{row_id}", class: "grid grid-cols-[minmax(120px,1fr)_minmax(160px,1.6fr)_auto] items-center gap-1.5",
                                input {
                                    class: "h-7 w-full min-w-0 rounded-md border border-input bg-background px-2 text-xs text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20 num",
                                    r#type: "text",
                                    placeholder: "{d.headers_key_placeholder}",
                                    value: "{k}",
                                    oninput: move |evt| {
                                        let next = evt.value();
                                        if let Some(slot) = header_rows.write().iter_mut().find(|r| r.0 == row_id) {
                                            slot.1 = next;
                                        }
                                    },
                                }
                                input {
                                    class: "h-7 w-full min-w-0 rounded-md border border-input bg-background px-2 text-xs text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20 num",
                                    r#type: "text",
                                    placeholder: "{d.headers_val_placeholder}",
                                    value: "{v}",
                                    oninput: move |evt| {
                                        let next = evt.value();
                                        if let Some(slot) = header_rows.write().iter_mut().find(|r| r.0 == row_id) {
                                            slot.2 = next;
                                        }
                                    },
                                }
                                button {
                                    class: "inline-flex h-[26px] w-[26px] items-center justify-center rounded-md border border-border bg-card p-0 text-muted-foreground transition-colors hover:bg-accent hover:text-foreground disabled:cursor-not-allowed disabled:opacity-45",
                                    title: "{d.close}",
                                    onclick: move |_| {
                                        header_rows.write().retain(|r| r.0 != row_id);
                                    },
                                    IconTrash { size: 12 }
                                }
                            }
                        }

                        // Optional Credential Replacement
                        div { class: "grid grid-cols-2 gap-2.5",
                            div { class: "flex min-w-0 flex-col gap-1.5",
                                label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.username_label}" }
                                input {
                                    class: "h-7 w-full min-w-0 rounded-md border border-input bg-background px-2 text-xs text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                                    r#type: "text",
                                    value: "{username_input}",
                                    oninput: move |evt| username_input.set(evt.value()),
                                }
                            }
                            div { class: "flex min-w-0 flex-col gap-1.5",
                                label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.password_label}" }
                                input {
                                    class: "h-7 w-full min-w-0 rounded-md border border-input bg-background px-2 text-xs text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                                    r#type: "password",
                                    value: "{password_input}",
                                    oninput: move |evt| password_input.set(evt.value()),
                                }
                            }
                        }
                        div { class: "text-[11px] text-muted-foreground", "{d.headers_secret_hint}" }
                    }
                }

                div { class: "flex shrink-0 items-center justify-between gap-2.5 border-t border-border bg-sidebar px-4 py-3",
                    if is_unfinished {
                        button {
                            class: "inline-flex h-8 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-border bg-card px-2.5 text-[12.5px] font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                            "data-testid": "btn-prop-address-refresh",
                            onclick: move |_| {
                                if is_refreshing {
                                    ipc_refresh.send_and_refresh_tasks(MessageBody::CancelAddressRefresh {
                                        task_id: tid_refresh.clone(),
                                    });
                                } else {
                                    ipc_refresh.send_and_refresh_tasks(MessageBody::BeginAddressRefresh {
                                        task_id: tid_refresh.clone(),
                                    });
                                }
                            },
                            IconRefresh { size: 14 }
                            span {
                                if is_refreshing { "{d.cancel_refresh_btn}" } else { "{d.address_refresh_btn}" }
                            }
                        }
                    } else {
                        div {}
                    }
                    div { class: "flex items-center gap-2",
                        button {
                            class: "inline-flex h-8 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-border bg-card px-2.5 text-[12.5px] font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                            onclick: move |_| state.write().close_dialog(),
                            "{d.cancel}"
                        }
                        button {
                            class: "inline-flex h-8 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-primary/80 bg-primary px-3 text-[12.5px] font-semibold text-primary-foreground transition-colors hover:bg-primary/90 disabled:cursor-not-allowed disabled:opacity-50",
                            "data-testid": "btn-save-properties",
                            onclick: move |_| {
                                let mut headers_map = HashMap::new();
                                for (_, k, v) in header_rows.read().iter() {
                                    let key = k.trim();
                                    if !key.is_empty() && !key.eq_ignore_ascii_case("referer") {
                                        headers_map.insert(key.to_string(), v.trim().to_string());
                                    }
                                }
                                let user = username_input.read().trim().to_string();
                                let pass = password_input.read().clone();
                                if !user.is_empty() || !pass.is_empty() {
                                    headers_map.retain(|k, _| !k.eq_ignore_ascii_case("authorization"));
                                    headers_map.insert(
                                        "Authorization".to_string(),
                                        encode_basic_auth(&user, &pass),
                                    );
                                }

                                let speed_bps = speed_limit_input
                                    .read()
                                    .trim()
                                    .parse::<u64>()
                                    .ok()
                                    .filter(|&k| k > 0)
                                    .map(|k| k.saturating_mul(1024));

                                let next_name = filename_input.read().trim().to_string();
                                let next_dir = save_dir_input.read().trim().to_string();
                                let filename_arg = (!next_name.is_empty() && next_name != orig_filename)
                                    .then_some(next_name);
                                let dir_arg = (!next_dir.is_empty() && next_dir != orig_dir)
                                    .then_some(next_dir);
                                let next_url = url_input.read().trim().to_string();
                                let url_arg = (!next_url.is_empty()).then_some(next_url);

                                ipc_save.send_and_refresh_tasks(MessageBody::UpdateTaskProperties {
                                    task_id: tid_save.clone(),
                                    url: url_arg,
                                    filename: filename_arg,
                                    save_dir: dir_arg,
                                    referer: Some(referer_input.read().trim().to_string()),
                                    description: Some(description_input.read().trim().to_string()),
                                    headers: Some(headers_map),
                                    speed_limit_bps: Some(speed_bps),
                                    expected_checksum: Some(checksum_input.read().trim().to_string()),
                                    force_sync_without_validator: Some(*force_sync.read()),
                                    ignore_quota: Some(*ignore_quota.read()),
                                });
                                state.write().close_dialog();
                            },
                            "{d.save}"
                        }
                    }
                }
            }
        }
    }
}

fn sorted_non_referer_headers(headers: &HashMap<String, String>) -> Vec<(u64, String, String)> {
    let mut pairs: Vec<(&String, &String)> = headers
        .iter()
        .filter(|(k, _)| !k.eq_ignore_ascii_case("referer"))
        .collect();
    pairs.sort_by(|a, b| a.0.to_ascii_lowercase().cmp(&b.0.to_ascii_lowercase()));
    pairs
        .into_iter()
        .enumerate()
        .map(|(i, (k, v))| (i as u64 + 1, k.clone(), v.clone()))
        .collect()
}
