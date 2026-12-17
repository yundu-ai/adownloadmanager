use adm_ipc::{
    AppSettings, ExternalToolStatusDto, InstallExternalToolRequest, MessageBody,
    SetExternalToolPathRequest, ToolPathSourceDto,
};
use dioxus::prelude::*;
use std::collections::HashMap;

use crate::app::IpcHandle;
use crate::i18n::tr;
use crate::icons::{IconCheckCircle, IconDownload, IconFolder, IconRefresh, IconSliders};
use crate::state::DesktopState;
use crate::window_ops::{pick_open_file, write_clipboard_text};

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
        div { class: "max-w-[820px] flex flex-col gap-3.5", "data-testid": "settings-tab-external_tools",
            section { class: "px-4 py-3.5 rounded-lg border border-border bg-card text-card-foreground flex flex-col gap-[11px]",
                div { class: "flex items-start justify-between gap-2.5 flex-wrap",
                    div {
                        h3 { class: "m-0 text-[13.5px] font-semibold inline-flex items-center gap-[7px]",
                            IconSliders { size: 15 }
                            span { "{c.tools_title}" }
                        }
                        p { class: "m-0 text-[12.5px] text-muted-foreground", "{c.tools_desc}" }
                    }
                    button {
                        class: "inline-flex items-center justify-center gap-1 h-6 px-[7px] rounded-(--radius) border border-border bg-card text-foreground text-[11.5px] font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-50 disabled:cursor-not-allowed",
                        "data-testid": "btn-refresh-tools",
                        onclick: move |_| ipc_refresh.send(MessageBody::ListExternalTools),
                        IconRefresh { size: 12 }
                        span { "{c.tool_btn_redetect}" }
                    }
                }

                div { class: "grid grid-cols-[repeat(auto-fill,minmax(320px,1fr))] gap-3",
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
            class: "bg-card border border-border rounded-(--radius) px-3.5 py-3 flex flex-col gap-2",
            "data-testid": "tool-card-{key}",
            div { class: "flex items-center justify-between gap-2",
                strong { "{tool.display_name}" }
                div { class: "flex items-center gap-1.5 flex-wrap",
                    span {
                        class: if tool.installed {
                            "text-[11px] px-2 py-0.5 rounded-full border border-status-ok/45 bg-accent-soft text-status-ok"
                        } else {
                            "text-[11px] px-2 py-0.5 rounded-full border border-status-warn/45 bg-warning-soft text-status-warn"
                        },
                        if tool.installed { "{c.tool_installed}" } else { "{c.tool_not_found}" }
                    }
                    span { class: "text-[11px] px-2 py-0.5 rounded-full border border-border bg-muted text-foreground", "{src_label}" }
                }
            }

            if let Some(ref ver) = tool.version {
                div { class: "text-[11px] text-muted-foreground num", "{ver}" }
            }
            if let Some(ref resolved) = tool.resolved_path {
                div { class: "text-[11px] text-muted-foreground num", "{resolved}" }
            }
            if let Some(ref py_ver) = tool.python_version {
                div { class: "text-[11px] text-muted-foreground num", "{py_ver}" }
            }
            if let Some(ref note) = tool.platform_note {
                div { class: "text-xs px-2.5 py-2 rounded-(--radius) border border-status-warn/40 bg-warning-soft", "{note}" }
            }
            if let Some(ref hint) = tool.install_hint {
                div { class: "text-[11px] text-muted-foreground", "{hint}" }
            }

            if let Some(ev) = prog {
                div { class: "flex items-center gap-2 flex-wrap", "data-testid": "tool-progress-{key}",
                    span { class: "text-[11px] text-muted-foreground", "{ev.stage}: {ev.message}" }
                }
            }

            div { class: "flex items-center gap-2 flex-wrap",
                if tool.managed_install_supported {
                    button {
                        class: "inline-flex items-center justify-center gap-1 h-6 px-[7px] rounded-(--radius) border border-primary/80 bg-primary text-primary-foreground text-[11.5px] font-semibold whitespace-nowrap transition-colors hover:bg-primary/90 disabled:opacity-50 disabled:cursor-not-allowed",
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
                        class: "inline-flex items-center justify-center gap-1 h-6 px-[7px] rounded-(--radius) border border-border bg-card text-foreground text-[11.5px] font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-50 disabled:cursor-not-allowed",
                        "data-testid": "btn-copy-cmd-{key}",
                        onclick: move |_| {
                            let cmd = if hint_cmd.contains("uv tool install bilibili-cli") {
                                "uv tool install bilibili-cli"
                            } else {
                                hint_cmd.as_str()
                            };
                            let _ = write_clipboard_text(cmd);
                            state.write().ui.transient_notice = Some(c.tool_copied_toast.to_string());
                        },
                        IconCheckCircle { size: 12 }
                        span { "{c.tool_btn_copy_cmd}" }
                    }
                }
            }

            div { class: "flex items-center gap-2 flex-wrap",
                input {
                    class: "flex-1 min-w-[140px] h-8 px-[9px] rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-accent-soft disabled:opacity-50 disabled:cursor-not-allowed",
                    placeholder: "{c.tool_custom_path_placeholder}",
                    value: "{custom_val}",
                    oninput: move |evt| {
                        custom_inputs
                            .write()
                            .insert(key_input.clone(), evt.value());
                    },
                }
                button {
                    class: "inline-flex items-center justify-center gap-1 h-6 px-[7px] rounded-(--radius) border border-border bg-card text-foreground text-[11.5px] font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-50 disabled:cursor-not-allowed",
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
                    class: "inline-flex items-center justify-center gap-1 h-6 px-[7px] rounded-(--radius) border border-border bg-card text-foreground text-[11.5px] font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-50 disabled:cursor-not-allowed",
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
                        class: "inline-flex items-center justify-center gap-1 h-6 px-[7px] rounded-(--radius) border border-border bg-card text-foreground text-[11.5px] font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-50 disabled:cursor-not-allowed",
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
