pub mod detail;
pub mod list;
pub mod schema_form;
pub mod schema_model;

#[cfg(test)]
#[path = "schema_form_tests.rs"]
mod schema_form_tests;

use adm_ipc::{ImportPluginRequest, MessageBody};
use dioxus::prelude::*;

use crate::app::IpcHandle;
use crate::i18n::tr;
use crate::icons::{IconArchive, IconFolderOpen, IconPuzzle, IconRefresh, IconUpload, IconX};
use crate::state::DesktopState;

use detail::PluginDetail;
use list::PluginList;

fn dispatch_import(
    mut state: Signal<DesktopState>,
    ipc: IpcHandle,
    source_path: String,
    overwrite: bool,
    imported_msg: &'static str,
) {
    let trimmed = source_path.trim().to_string();
    if trimmed.is_empty() {
        return;
    }
    spawn(async move {
        match ipc
            .request(MessageBody::ImportPlugin(ImportPluginRequest {
                source_path: trimmed,
                overwrite,
            }))
            .await
        {
            Ok(MessageBody::PluginActionResult(res)) if res.ok => {
                let mut st = state.write();
                st.plugins.import_path_input.clear();
                if res.message.is_none() {
                    st.plugins.last_action_message = Some(imported_msg.to_string());
                }
            }
            Err(err) => {
                let mut st = state.write();
                st.plugins.last_action_ok = Some(false);
                st.plugins.last_action_message = Some(err);
            }
            _ => {}
        }
    });
}

#[component]
pub fn PluginsTab(mut state: Signal<DesktopState>, ipc: IpcHandle) -> Element {
    let mut overwrite = use_signal(|| false);

    let snap = state.read();
    let lang = snap.ui.language;
    let version = snap.plugins.version;
    let count = snap.plugins.plugins.len();
    let import_path = snap.plugins.import_path_input.clone();
    let last_ok = snap.plugins.last_action_ok;
    let last_msg = snap.plugins.last_action_message.clone();
    drop(snap);

    let p = tr(lang).plugins;
    let can_import_text = !import_path.trim().is_empty();

    let ipc_reload = ipc.clone();
    let ipc_folder = ipc.clone();
    let ipc_zip = ipc.clone();
    let ipc_text = ipc.clone();

    let feedback_text = match (last_ok, last_msg) {
        (Some(true), Some(msg)) => Some((true, msg)),
        (Some(true), None) => Some((true, p.action_success.to_string())),
        (Some(false), Some(msg)) => Some((false, msg)),
        (Some(false), None) => Some((false, p.action_failed.to_string())),
        (None, Some(msg)) => Some((true, msg)),
        (None, None) => None,
    };

    rsx! {
        div { class: "adm-settings-pane adm-plugins-pane", "data-testid": "settings-tab-plugins",
            // 1. Top Toolbar: Reload, Import Folder, Import Zip & Manual Path
            section { class: "adm-settings-card", "data-testid": "plugins-toolbar",
                div { class: "adm-settings-card-head",
                    div {
                        h3 { class: "adm-settings-card-title",
                            IconPuzzle { size: 15 }
                            span { "{p.title}" }
                        }
                        p { class: "adm-settings-card-desc", "{p.subtitle}" }
                    }
                    div { class: "adm-plugins-toolbar-actions",
                        span { class: "adm-nav-count num", "{p.version_prefix} v{version} · {count} {p.count_suffix}" }
                        button {
                            class: "adm-btn adm-btn-subtle",
                            "data-testid": "btn-reload-plugins",
                            onclick: move |_| {
                                let ipc_c = ipc_reload.clone();
                                let reloaded_msg = p.action_reloaded;
                                spawn(async move {
                                    match ipc_c.request(MessageBody::ReloadPlugins).await {
                                        Ok(MessageBody::PluginsList(_)) => {
                                            let mut st = state.write();
                                            st.plugins.last_action_ok = Some(true);
                                            st.plugins.last_action_message =
                                                Some(reloaded_msg.to_string());
                                            st.plugins.last_validation_errors.clear();
                                        }
                                        Err(err) => {
                                            let mut st = state.write();
                                            st.plugins.last_action_ok = Some(false);
                                            st.plugins.last_action_message = Some(err);
                                        }
                                        _ => {}
                                    }
                                });
                            },
                            IconRefresh { size: 13 }
                            span { "{p.btn_reload}" }
                        }
                        button {
                            class: "adm-btn adm-btn-subtle",
                            "data-testid": "btn-import-plugin-folder",
                            onclick: move |_| {
                                if let Some(dir) = rfd::FileDialog::new()
                                    .set_title(p.pick_folder_title)
                                    .pick_folder()
                                {
                                    let path_str = dir.display().to_string();
                                    state.write().plugins.import_path_input = path_str.clone();
                                    dispatch_import(
                                        state,
                                        ipc_folder.clone(),
                                        path_str,
                                        *overwrite.read(),
                                        p.action_imported,
                                    );
                                }
                            },
                            IconFolderOpen { size: 13 }
                            span { "{p.btn_import_folder}" }
                        }
                        button {
                            class: "adm-btn adm-btn-subtle",
                            "data-testid": "btn-import-plugin-zip",
                            onclick: move |_| {
                                if let Some(file) = rfd::FileDialog::new()
                                    .set_title(p.pick_zip_title)
                                    .add_filter("Zip", &["zip"])
                                    .pick_file()
                                {
                                    let path_str = file.display().to_string();
                                    state.write().plugins.import_path_input = path_str.clone();
                                    dispatch_import(
                                        state,
                                        ipc_zip.clone(),
                                        path_str,
                                        *overwrite.read(),
                                        p.action_imported,
                                    );
                                }
                            },
                            IconArchive { size: 13 }
                            span { "{p.btn_import_zip}" }
                        }
                    }
                }

                div { class: "adm-plugins-import-row",
                    input {
                        class: "adm-input num",
                        r#type: "text",
                        placeholder: "{p.import_path_placeholder}",
                        "data-testid": "inp-import-plugin-path",
                        value: "{import_path}",
                        oninput: move |evt| {
                            state.write().plugins.import_path_input = evt.value();
                        },
                    }
                    label { class: "adm-check-label",
                        input {
                            r#type: "checkbox",
                            "data-testid": "chk-import-plugin-overwrite",
                            checked: *overwrite.read(),
                            onchange: move |evt| overwrite.set(evt.checked()),
                        }
                        span { "{p.lbl_overwrite}" }
                    }
                    button {
                        class: "adm-btn adm-btn-primary",
                        disabled: !can_import_text,
                        "data-testid": "btn-import-plugin-path",
                        onclick: move |_| {
                            let path = state.read().plugins.import_path_input.clone();
                            dispatch_import(
                                state,
                                ipc_text.clone(),
                                path,
                                *overwrite.read(),
                                p.action_imported,
                            );
                        },
                        IconUpload { size: 13 }
                        span { "{p.btn_import_path}" }
                    }
                }

                if let Some((ok, msg)) = feedback_text {
                    div {
                        class: if ok {
                            "adm-plugins-feedback is-ok"
                        } else {
                            "adm-plugins-feedback is-err"
                        },
                        "data-testid": "plugins-action-feedback",
                        span { "{msg}" }
                        button {
                            class: "adm-btn adm-btn-subtle adm-btn-xs",
                            title: "{p.dismiss_feedback}",
                            onclick: move |_| state.write().plugins.clear_feedback(),
                            IconX { size: 12 }
                        }
                    }
                }
            }

            // 2. Split List + Detail Layout
            div { class: "adm-plugins-split",
                PluginList { state, ipc: ipc.clone() }
                PluginDetail { state, ipc }
            }
        }
    }
}
