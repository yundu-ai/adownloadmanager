use adm_ipc::{
    AppSettings, ExternalToolStatusDto, InstallExternalToolRequest, MessageBody,
    SetExternalToolPathRequest, ToolPathSourceDto,
};
use adm_platform::{OsPlatform, RealOsPlatform};
use dioxus::prelude::*;
use std::collections::HashMap;

use crate::app::IpcHandle;
use crate::i18n::tr;
use crate::icons::{IconCheckCircle, IconDownload, IconFolder, IconRefresh, IconSliders};
use crate::state::DesktopState;
use crate::window_ops::pick_open_file;

#[component]
pub fn ExternalToolsTab(
    mut state: Signal<DesktopState>,
    mut draft: Signal<AppSettings>,
    ipc: IpcHandle,
) -> Element {
    let snap = state.read();
    let lang = snap.ui.language;
    let tools = snap.creator.external_tools.clone();
    let progress_map = snap.creator.tool_progress.clone();
    drop(snap);

    let c = tr(lang).creator;
    let custom_inputs = use_signal(|| draft.read().external_tools.custom_paths.clone());
    let ipc_refresh = ipc.clone();

    rsx! {
        div { class: "adm-settings-pane", "data-testid": "settings-tab-external_tools",
            section { class: "adm-settings-card",
                div { class: "adm-settings-card-head",
                    div {
                        h3 { class: "adm-settings-card-title",
                            IconSliders { size: 15 }
                            span { "{c.tools_title}" }
                        }
                        p { class: "adm-overview-desc", "{c.tools_desc}" }
                    }
                    button {
                        class: "adm-btn adm-btn-subtle adm-btn-xs",
                        "data-testid": "btn-refresh-tools",
                        onclick: move |_| ipc_refresh.send(MessageBody::ListExternalTools),
                        IconRefresh { size: 12 }
                        span { "{c.tool_btn_redetect}" }
                    }
                }

                div { class: "adm-creator-grid",
                    for tool in tools {
                        {
                            let tool_kind = tool.tool;
                            let tool_key = tool_kind.as_key().to_string();
                            let prog = progress_map.get(&tool_kind).cloned();
                            let custom_val = custom_inputs
                                .read()
                                .get(&tool_key)
                                .cloned()
                                .unwrap_or_default();
                            render_tool_card(
                                tool,
                                prog,
                                custom_val,
                                state,
                                draft,
                                custom_inputs,
                                ipc.clone(),
                                c,
                            )
                        }
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_tool_card(
    tool: ExternalToolStatusDto,
    prog: Option<adm_ipc::ExternalToolProgressEvent>,
    custom_val: String,
    mut state: Signal<DesktopState>,
    mut draft: Signal<AppSettings>,
    mut custom_inputs: Signal<HashMap<String, String>>,
    ipc: IpcHandle,
    c: &'static crate::i18n::CreatorStrings,
) -> Element {
    let tool_kind = tool.tool;
    let key = tool_kind.as_key().to_string();
    let src_label = match tool.source {
        ToolPathSourceDto::Custom => c.tool_source_custom,
        ToolPathSourceDto::Managed => c.tool_source_managed,
        ToolPathSourceDto::SystemPath => c.tool_source_path,
        ToolPathSourceDto::NotFound => c.tool_source_missing,
    };

    let ipc_install = ipc.clone();
    let ipc_save_path = ipc.clone();
    let ipc_clear_path = ipc.clone();
    let key_input = key.clone();
    let key_browse = key.clone();
    let key_save = key.clone();
    let key_clear = key.clone();
    let hint_to_copy = tool.install_hint.clone();

    rsx! {
        div {
            key: "tool-{key}",
            class: "adm-creator-card",
            "data-testid": "tool-card-{key}",
            div { class: "adm-creator-card-head",
                strong { "{tool.display_name}" }
                div { class: "adm-creator-badges",
                    span {
                        class: if tool.installed { "adm-creator-pill is-ok" } else { "adm-creator-pill is-warn" },
                        if tool.installed { "{c.tool_installed}" } else { "{c.tool_not_found}" }
                    }
                    span { class: "adm-creator-pill", "{src_label}" }
                }
            }

            if let Some(ref ver) = tool.version {
                div { class: "adm-field-hint num", "{ver}" }
            }
            if let Some(ref resolved) = tool.resolved_path {
                div { class: "adm-field-hint num", "{resolved}" }
            }
            if let Some(ref py_ver) = tool.python_version {
                div { class: "adm-field-hint num", "{py_ver}" }
            }
            if let Some(ref note) = tool.platform_note {
                div { class: "adm-creator-notice", "{note}" }
            }
            if let Some(ref hint) = tool.install_hint {
                div { class: "adm-field-hint", "{hint}" }
            }

            if let Some(ev) = prog {
                div { class: "adm-creator-row", "data-testid": "tool-progress-{key}",
                    span { class: "adm-field-hint", "{ev.stage}: {ev.message}" }
                }
            }

            div { class: "adm-creator-row",
                if tool.managed_install_supported {
                    button {
                        class: "adm-btn adm-btn-primary adm-btn-xs",
                        "data-testid": "btn-install-{key}",
                        onclick: move |_| {
                            ipc_install.send(MessageBody::InstallExternalTool(
                                InstallExternalToolRequest {
                                    tool: tool_kind,
                                    download_url_override: None,
                                    expected_sha256_override: None,
                                    force: tool.installed,
                                },
                            ));
                        },
                        IconDownload { size: 12 }
                        span {
                            if tool.installed { "{c.tool_btn_upgrade}" } else { "{c.tool_btn_install}" }
                        }
                    }
                } else if let Some(hint_cmd) = hint_to_copy {
                    button {
                        class: "adm-btn adm-btn-subtle adm-btn-xs",
                        "data-testid": "btn-copy-cmd-{key}",
                        onclick: move |_| {
                            let cmd = if hint_cmd.contains("uv tool install bilibili-cli") {
                                "uv tool install bilibili-cli"
                            } else {
                                hint_cmd.as_str()
                            };
                            let _ = RealOsPlatform.copy_to_clipboard(cmd);
                            state.write().ui.transient_notice = Some(c.tool_copied_toast.to_string());
                        },
                        IconCheckCircle { size: 12 }
                        span { "{c.tool_btn_copy_cmd}" }
                    }
                }
            }

            div { class: "adm-creator-row",
                input {
                    class: "adm-input",
                    style: "flex: 1; min-width: 140px;",
                    placeholder: "{c.tool_custom_path_placeholder}",
                    value: "{custom_val}",
                    oninput: move |evt| {
                        custom_inputs
                            .write()
                            .insert(key_input.clone(), evt.value());
                    },
                }
                button {
                    class: "adm-btn adm-btn-subtle adm-btn-xs",
                    onclick: move |_| {
                        if let Some(p) = pick_open_file("Select CLI executable", "All", &[]) {
                            custom_inputs
                                .write()
                                .insert(key_browse.clone(), p.display().to_string());
                        }
                    },
                    IconFolder { size: 12 }
                    span { "{c.tool_btn_browse}" }
                }
                button {
                    class: "adm-btn adm-btn-subtle adm-btn-xs",
                    onclick: move |_| {
                        let val = custom_inputs
                            .read()
                            .get(&key_save)
                            .cloned()
                            .unwrap_or_default();
                        draft
                            .write()
                            .external_tools
                            .custom_paths
                            .insert(key_save.clone(), val.clone());
                        ipc_save_path.send(MessageBody::SetExternalToolPath(
                            SetExternalToolPathRequest {
                                tool: tool_kind,
                                custom_path: val,
                            },
                        ));
                    },
                    "{c.tool_btn_save_path}"
                }
                if !custom_val.is_empty() {
                    button {
                        class: "adm-btn adm-btn-subtle adm-btn-xs",
                        onclick: move |_| {
                            custom_inputs.write().remove(&key_clear);
                            draft.write().external_tools.custom_paths.remove(&key_clear);
                            ipc_clear_path.send(MessageBody::SetExternalToolPath(
                                SetExternalToolPathRequest {
                                    tool: tool_kind,
                                    custom_path: String::new(),
                                },
                            ));
                        },
                        "{c.tool_btn_clear_path}"
                    }
                }
            }
        }
    }
}
