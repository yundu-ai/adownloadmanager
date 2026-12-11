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
            "verified" | "match" => ("adm-status-badge is-completed", insp.checksum_verified),
            "mismatch" => ("adm-status-badge is-failed", insp.checksum_mismatch),
            _ => ("adm-status-badge is-queued", insp.checksum_computed),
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
            class: "adm-modal-backdrop",
            "data-testid": "dialog-task-properties",
            onclick: move |_| state.write().close_dialog(),
            onkeydown: move |evt| {
                if evt.key() == Key::Escape {
                    evt.stop_propagation();
                    state.write().close_dialog();
                }
            },
            div {
                class: "adm-modal adm-modal-lg",
                onclick: move |evt| evt.stop_propagation(),

                div { class: "adm-modal-header",
                    h3 { class: "adm-modal-title", "{d.properties_title}" }
                    button {
                        class: "adm-btn adm-btn-icon adm-btn-subtle",
                        title: "{d.close}",
                        onclick: move |_| state.write().close_dialog(),
                        IconX { size: 15 }
                    }
                }

                div { class: "adm-modal-body",
                    // URL
                    div { class: "adm-field",
                        label { class: "adm-label", "{d.url_label}" }
                        input {
                            class: "adm-input",
                            r#type: "url",
                            "data-testid": "input-prop-url",
                            value: "{url_input}",
                            oninput: move |evt| url_input.set(evt.value()),
                        }
                    }

                    // Filename + Save Directory
                    div { class: "adm-form-grid-2",
                        div { class: "adm-field",
                            label { class: "adm-label", "{d.filename_label}" }
                            input {
                                class: "adm-input",
                                r#type: "text",
                                "data-testid": "input-prop-filename",
                                value: "{filename_input}",
                                oninput: move |evt| filename_input.set(evt.value()),
                            }
                        }
                        div { class: "adm-field",
                            label { class: "adm-label", "{d.save_dir_label}" }
                            div { class: "adm-input-row",
                                input {
                                    class: "adm-input",
                                    r#type: "text",
                                    "data-testid": "input-prop-save-dir",
                                    value: "{save_dir_input}",
                                    oninput: move |evt| save_dir_input.set(evt.value()),
                                }
                                button {
                                    class: "adm-btn adm-btn-subtle adm-btn-sm",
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
                    div { class: "adm-form-grid-2",
                        div { class: "adm-field",
                            label { class: "adm-label", "{d.referer_label}" }
                            input {
                                class: "adm-input",
                                r#type: "url",
                                value: "{referer_input}",
                                oninput: move |evt| referer_input.set(evt.value()),
                            }
                        }
                        div { class: "adm-field",
                            label { class: "adm-label", "{d.description_label}" }
                            input {
                                class: "adm-input",
                                r#type: "text",
                                value: "{description_input}",
                                oninput: move |evt| description_input.set(evt.value()),
                            }
                        }
                    }

                    // Speed Limit + Expected Checksum
                    div { class: "adm-form-grid-2",
                        div { class: "adm-field",
                            label { class: "adm-label", "{d.speed_limit_kbps_label}" }
                            input {
                                class: "adm-input num",
                                r#type: "number",
                                min: "0",
                                value: "{speed_limit_input}",
                                oninput: move |evt| speed_limit_input.set(evt.value()),
                            }
                        }
                        div { class: "adm-field",
                            label { class: "adm-label", "{d.expected_checksum_label}" }
                            input {
                                class: "adm-input num",
                                r#type: "text",
                                value: "{checksum_input}",
                                oninput: move |evt| checksum_input.set(evt.value()),
                            }
                        }
                    }

                    // Read-only Checksum & Post-Process Verification Results (US36)
                    if has_verification_results {
                        div {
                            class: "adm-headers-editor",
                            "data-testid": "prop-checksum-postprocess",
                            div { class: "adm-insp-section-head",
                                span { class: "adm-label", "{insp.checksum_title}" }
                                if let Some((cls, txt)) = checksum_badge {
                                    span {
                                        class: "{cls}",
                                        "data-testid": "prop-checksum-status",
                                        "{txt}"
                                    }
                                }
                            }
                            if let Some(ref actual) = actual_checksum {
                                div { class: "adm-insp-kv",
                                    span { class: "adm-insp-k", "{insp.checksum_actual}" }
                                    code {
                                        class: "adm-insp-code num",
                                        "data-testid": "prop-actual-checksum",
                                        "{actual}"
                                    }
                                }
                            }
                            if let Some(ref pp) = post_process_res {
                                div { class: "adm-insp-kv",
                                    span { class: "adm-insp-k", "{insp.post_process_label}" }
                                    span {
                                        class: "adm-insp-v",
                                        "data-testid": "prop-post-process-result",
                                        "{pp}"
                                    }
                                }
                            }
                        }
                    }

                    // Flags: Ignore Quota & Force Sync Without Validator
                    div { class: "adm-form-row-checks",
                        label { class: "adm-check-label",
                            input {
                                r#type: "checkbox",
                                checked: *ignore_quota.read(),
                                onchange: move |evt| ignore_quota.set(evt.checked()),
                            }
                            span { "{s.inspector.ignore_quota_label}" }
                        }
                        label { class: "adm-check-label",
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
                    div { class: "adm-headers-editor", "data-testid": "prop-headers-editor",
                        div { class: "adm-insp-section-head",
                            span { class: "adm-label", "{d.custom_headers_label}" }
                            button {
                                class: "adm-btn adm-btn-subtle adm-btn-xs",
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
                            div { key: "hdr-row-{row_id}", class: "adm-header-row",
                                input {
                                    class: "adm-input adm-input-sm num",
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
                                    class: "adm-input adm-input-sm num",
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
                                    class: "adm-mini-btn",
                                    title: "{d.close}",
                                    onclick: move |_| {
                                        header_rows.write().retain(|r| r.0 != row_id);
                                    },
                                    IconTrash { size: 12 }
                                }
                            }
                        }

                        // Optional Credential Replacement
                        div { class: "adm-form-grid-2",
                            div { class: "adm-field",
                                label { class: "adm-label", "{d.username_label}" }
                                input {
                                    class: "adm-input adm-input-sm",
                                    r#type: "text",
                                    value: "{username_input}",
                                    oninput: move |evt| username_input.set(evt.value()),
                                }
                            }
                            div { class: "adm-field",
                                label { class: "adm-label", "{d.password_label}" }
                                input {
                                    class: "adm-input adm-input-sm",
                                    r#type: "password",
                                    value: "{password_input}",
                                    oninput: move |evt| password_input.set(evt.value()),
                                }
                            }
                        }
                        div { class: "adm-field-hint", "{d.headers_secret_hint}" }
                    }
                }

                div { class: "adm-modal-footer",
                    if is_unfinished {
                        button {
                            class: "adm-btn adm-btn-subtle",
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
                    div { class: "adm-modal-footer-right",
                        button {
                            class: "adm-btn adm-btn-subtle",
                            onclick: move |_| state.write().close_dialog(),
                            "{d.cancel}"
                        }
                        button {
                            class: "adm-btn adm-btn-primary",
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
