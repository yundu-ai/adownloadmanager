use adm_ipc::{normalize_url_for_dedup, MessageBody};
use dioxus::prelude::*;
use std::collections::HashMap;
use tracing::debug;

use crate::app::IpcHandle;
use crate::format::{format_bytes, format_local_timestamp, format_speed};
use crate::i18n::{localize_status, tr};
use crate::icons::{
    IconCheckCircle, IconDownload, IconExternalLink, IconFolderOpen, IconShield, IconX,
};
use crate::prefs::save_prefs;
use crate::state::{is_completed_status, is_failed_status, ActiveView, DesktopState};
use crate::updater::{
    check_for_updates, now_unix_secs, open_release_url, should_auto_check, UpdateCheckStatus,
    CURRENT_VERSION,
};

const QUICK_UPDATE_TASK_DESCRIPTION: &str = "ADM Quick Update Installer";

/// Trigger a silent one-shot startup Quick Update check if enabled and the configured
/// interval (default 7 days) has elapsed since `prefs.last_update_check_unix`.
pub fn maybe_spawn_auto_update_check(mut state: Signal<DesktopState>) {
    let (enabled, interval_days, last_check) = {
        let st = state.peek();
        (
            st.settings.quick_update_enabled,
            st.settings.quick_update_interval_days,
            st.prefs.last_update_check_unix,
        )
    };
    if !should_auto_check(enabled, interval_days, last_check, now_unix_secs()) {
        return;
    }
    spawn(async move {
        match check_for_updates(None, CURRENT_VERSION).await {
            Ok(outcome) => {
                let prefs = state.write().record_update_outcome(outcome, false);
                save_prefs(&prefs);
            }
            Err(err) => {
                debug!(error = %err, "scheduled background Quick Update check failed");
            }
        }
    });
}

/// Trigger an interactive manual Quick Update check from Settings -> General.
pub fn trigger_manual_update_check(mut state: Signal<DesktopState>) {
    if matches!(state.peek().update_status, UpdateCheckStatus::Checking) {
        return;
    }
    state.write().update_status = UpdateCheckStatus::Checking;
    spawn(async move {
        match check_for_updates(None, CURRENT_VERSION).await {
            Ok(outcome) => {
                let prefs = state.write().record_update_outcome(outcome, true);
                save_prefs(&prefs);
            }
            Err(err) => {
                state.write().update_status = UpdateCheckStatus::Error(err);
            }
        }
    });
}

/// Modal presenting an available GitHub Releases update, changelog, data-preservation
/// guarantee, and one-click Download via `adm-daemon` or Open Release Page.
#[component]
pub fn UpdateAvailableModal(mut state: Signal<DesktopState>, ipc: IpcHandle) -> Element {
    let mut tracked_task_id = use_signal(|| Option::<String>::None);
    let mut submitting = use_signal(|| false);
    let mut submit_error = use_signal(|| Option::<String>::None);

    let snap = state.read();
    let lang = snap.ui.language;
    let info = match &snap.update_status {
        UpdateCheckStatus::Available(info) => info.clone(),
        _ => return rsx! {},
    };
    let last_checked = snap.prefs.last_update_check_unix;
    let matched_task = tracked_task_id
        .read()
        .as_ref()
        .and_then(|tid| snap.tasks.get(tid).cloned())
        .or_else(|| {
            let dl_url = info.asset_download_url.as_deref()?;
            let needle = normalize_url_for_dedup(dl_url);
            snap.tasks
                .values()
                .filter(|t| normalize_url_for_dedup(&t.url) == needle)
                .max_by_key(|t| t.created_at)
                .cloned()
        });
    drop(snap);

    let s = tr(lang);
    let t = s.settings;
    let w = s.windows;
    let notes_text = if info.release_notes.trim().is_empty() {
        t.update_no_notes.to_string()
    } else {
        info.release_notes.clone()
    };

    let release_url = info.html_url.clone();
    let download_url = info.asset_download_url.clone();
    let asset_name = info.asset_name.clone();
    let asset_size = info.asset_size;
    let ipc_dl = ipc.clone();
    let ipc_open = ipc.clone();
    let ipc_reveal = ipc.clone();
    let fallback_url = info.html_url.clone();
    let is_submitting = *submitting.read();
    let err_banner = submit_error.read().clone();

    let task_completed = matched_task
        .as_ref()
        .is_some_and(|tk| is_completed_status(&tk.status));
    let task_failed = matched_task
        .as_ref()
        .is_some_and(|tk| is_failed_status(&tk.status));
    let progress_pct = matched_task.as_ref().and_then(|tk| {
        tk.total_bytes
            .filter(|&tot| tot > 0)
            .map(|tot| ((tk.downloaded_bytes as f64 / tot as f64) * 100.0).clamp(0.0, 100.0))
    });

    rsx! {
        div {
            class: "adm-modal-backdrop is-topmost",
            onclick: move |_| state.write().close_dialog(),
            div {
                class: "adm-modal adm-modal-lg",
                "data-testid": "dialog-update-available",
                onclick: move |evt| evt.stop_propagation(),

                div { class: "adm-modal-header",
                    h3 { class: "adm-modal-title",
                        IconCheckCircle { size: 16 }
                        span { "{t.update_available_title}: {info.release_name}" }
                    }
                    button {
                        class: "adm-mini-btn",
                        "data-testid": "btn-update-close",
                        onclick: move |_| state.write().close_dialog(),
                        IconX { size: 14 }
                    }
                }

                div { class: "adm-modal-body",
                    // Version transition strip
                    div { class: "adm-update-ver-row",
                        span { class: "adm-badge num", "v{info.current_version}" }
                        span { class: "adm-update-arrow", "→" }
                        span { class: "adm-badge adm-badge-success num", "v{info.latest_version}" }
                        if let Some(ref pub_at) = info.published_at {
                            span { class: "adm-field-hint num", "{pub_at}" }
                        }
                        if let Some(ts) = last_checked {
                            span { class: "adm-field-hint num",
                                "{t.update_last_checked}: {format_local_timestamp(ts as i64)}"
                            }
                        }
                    }

                    // Matched native installer badge
                    if let Some(ref name) = asset_name {
                        div { class: "adm-update-asset-row", "data-testid": "update-matched-asset",
                            span { class: "adm-label", "{t.update_asset_lbl}" }
                            div { class: "adm-update-asset-meta num",
                                span { "{name}" }
                                if let Some(sz) = asset_size.filter(|&n| n > 0) {
                                    span { class: "adm-field-hint", "({format_bytes(sz)})" }
                                }
                            }
                        }
                    }

                    // Safe upgrade & SQLite/settings preservation guarantee
                    div { class: "adm-update-preserve-box", "data-testid": "update-preserve-notice",
                        IconShield { size: 15 }
                        span { "{t.update_preserve_notice}" }
                    }

                    // Live installer download progress / completion feedback
                    if let Some(ref tk) = matched_task {
                        div {
                            class: "adm-update-asset-row",
                            "data-testid": "update-download-progress",
                            div { class: "adm-form-row-between",
                                span { class: "adm-label", "{localize_status(lang, &tk.status)}" }
                                span { class: "adm-field-hint num",
                                    if let Some(tot) = tk.total_bytes.filter(|&n| n > 0) {
                                        "{format_bytes(tk.downloaded_bytes)} / {format_bytes(tot)}"
                                    } else {
                                        "{format_bytes(tk.downloaded_bytes)}"
                                    }
                                    if tk.speed_bps > 0 {
                                        " · {format_speed(tk.speed_bps)}"
                                    }
                                }
                            }
                            if let Some(pct) = progress_pct {
                                div {
                                    style: "height: 6px; width: 100%; border-radius: 999px; background: var(--muted); overflow: hidden; margin-top: 6px;",
                                    div {
                                        style: "height: 100%; width: {pct:.1}%; background: var(--primary); transition: width 150ms ease;",
                                    }
                                }
                            }
                        }
                    }

                    if let Some(ref err) = err_banner {
                        div { class: "adm-inline-error", "{err}" }
                    }

                    // Release notes changelog
                    div { class: "adm-field",
                        label { class: "adm-label", "{t.update_release_notes_lbl}" }
                        pre {
                            class: "adm-update-notes",
                            "data-testid": "update-release-notes",
                            "{notes_text}"
                        }
                    }
                }

                div { class: "adm-modal-footer",
                    button {
                        class: "adm-btn adm-btn-subtle",
                        "data-testid": "btn-update-later",
                        onclick: move |_| state.write().close_dialog(),
                        "{t.btn_update_later}"
                    }
                    div { class: "adm-modal-footer-right",
                        if !release_url.trim().is_empty() {
                            button {
                                class: "adm-btn adm-btn-subtle",
                                "data-testid": "btn-update-open-release",
                                onclick: move |_| {
                                    let _ = open_release_url(&release_url);
                                },
                                IconExternalLink { size: 14 }
                                span { "{t.btn_open_release_page}" }
                            }
                        }
                        if task_completed {
                            if let Some(ref tk) = matched_task {
                                {
                                    let tid_reveal = tk.task_id.clone();
                                    let tid_open = tk.task_id.clone();
                                    rsx! {
                                        button {
                                            class: "adm-btn adm-btn-subtle",
                                            "data-testid": "btn-update-reveal-installer",
                                            onclick: move |_| {
                                                ipc_reveal.send(MessageBody::RevealTaskInFolder {
                                                    task_id: tid_reveal.clone(),
                                                });
                                            },
                                            IconFolderOpen { size: 14 }
                                            span { "{w.complete_reveal_folder}" }
                                        }
                                        button {
                                            class: "adm-btn adm-btn-primary",
                                            "data-testid": "btn-update-open-installer",
                                            onclick: move |_| {
                                                ipc_open.send(MessageBody::OpenTaskFile {
                                                    task_id: tid_open.clone(),
                                                });
                                            },
                                            IconCheckCircle { size: 14 }
                                            span { "{w.complete_open_file}" }
                                        }
                                    }
                                }
                            }
                        } else if matched_task.is_some() && !task_failed {
                            button {
                                class: "adm-btn adm-btn-primary",
                                "data-testid": "btn-update-view-tasks",
                                onclick: move |_| {
                                    let mut st = state.write();
                                    st.ui.active_view = ActiveView::Tasks;
                                    st.close_dialog();
                                },
                                "{s.views.back_to_tasks}"
                            }
                        } else {
                            button {
                                class: "adm-btn adm-btn-primary",
                                disabled: is_submitting,
                                "data-testid": "btn-update-download",
                                onclick: move |_| {
                                    if let Some(ref url) = download_url {
                                        let url_owned = url.clone();
                                        let fname = asset_name.clone();
                                        let ipc_req = ipc_dl.clone();
                                        submitting.set(true);
                                        submit_error.set(None);
                                        spawn(async move {
                                            let resp = ipc_req
                                                .request(MessageBody::DownloadFile {
                                                    url: url_owned,
                                                    filename: fname,
                                                    headers: HashMap::new(),
                                                    max_connections: None,
                                                    speed_limit_bps: None,
                                                    conflict_policy: None,
                                                    method: None,
                                                    post_body_b64: None,
                                                    expected_checksum: None,
                                                    proxy_override: None,
                                                    save_dir: None,
                                                    queue_id: None,
                                                    start_now: Some(true),
                                                    completion_action: None,
                                                })
                                                .await;
                                            submitting.set(false);
                                            match resp {
                                                Ok(MessageBody::DownloadDecision {
                                                    accepted: true,
                                                    task_id: Some(tid),
                                                    ..
                                                }) => {
                                                    tracked_task_id.set(Some(tid.clone()));
                                                    ipc_req.send_and_refresh_tasks(
                                                        MessageBody::UpdateTaskProperties {
                                                            task_id: tid,
                                                            url: None,
                                                            filename: None,
                                                            save_dir: None,
                                                            referer: None,
                                                            description: Some(
                                                                QUICK_UPDATE_TASK_DESCRIPTION
                                                                    .to_string(),
                                                            ),
                                                            headers: None,
                                                            speed_limit_bps: None,
                                                            expected_checksum: None,
                                                            force_sync_without_validator: None,
                                                            ignore_quota: None,
                                                        },
                                                    );
                                                    let mut st = state.write();
                                                    st.ui.transient_notice = Some(
                                                        tr(st.ui.language)
                                                            .settings
                                                            .update_download_started
                                                            .to_string(),
                                                    );
                                                }
                                                Ok(MessageBody::DownloadDecision {
                                                    pending_confirmation: true,
                                                    ..
                                                }) => {
                                                    ipc_req.send(MessageBody::ListTasks);
                                                }
                                                Ok(MessageBody::Error { message, .. }) => {
                                                    submit_error.set(Some(message));
                                                }
                                                Err(e) => submit_error.set(Some(e)),
                                                _ => {
                                                    ipc_req.send(MessageBody::ListTasks);
                                                }
                                            }
                                        });
                                    } else if !fallback_url.trim().is_empty() {
                                        let _ = open_release_url(&fallback_url);
                                        state.write().close_dialog();
                                    }
                                },
                                IconDownload { size: 14 }
                                span { "{t.btn_download_update}" }
                            }
                        }
                    }
                }
            }
        }
    }
}
