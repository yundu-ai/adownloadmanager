//! Settings Tabs: Subtitles Preferences & Quick Extractor, and External CLI Tools Center.

use std::sync::Arc;

use adm_ipc::{
    AppSettings, ExternalToolKindDto, FetchSubtitlesFromUrlRequest, InstallExternalToolRequest,
    MessageBody, OpenDownSubRequest, SetExternalToolPathRequest, SubtitleOutputFormatDto,
    ToolPathSourceDto,
};
use ironside_core::component::WidgetNode;
use ironside_core::style::FlexAlign;
use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;
use ironside_widget::{Select, SelectOption, Switch, TextInput, current_theme_tokens};

use crate::context::AppCtx;
use crate::ui::kit::{
    body_text, card, field_row, hstack, muted_text, primary_button, status_badge, subtle_button,
    title_text, vstack,
};
use crate::ui::settings::fields::SettingsTextFields;

#[derive(Clone)]
pub struct MediaToolsState {
    pub quick_url: Signal<TextEditor>,
    pub quick_lang: Signal<TextEditor>,
}

impl MediaToolsState {
    pub fn new() -> Self {
        Self {
            quick_url: Signal::new(TextEditor::new()),
            quick_lang: Signal::new(TextEditor::with_text("zh-Hans")),
        }
    }
}

impl Default for MediaToolsState {
    fn default() -> Self {
        Self::new()
    }
}

pub fn subtitles_tab_node(
    ctx: &AppCtx,
    draft: &Signal<AppSettings>,
    local: &MediaToolsState,
    fields: &SettingsTextFields,
) -> WidgetNode {
    let cs = ctx.strings().creator;
    let d = draft.get();

    let fmt_sig = Signal::new(
        match d.subtitle_preferences.default_output_format {
            SubtitleOutputFormatDto::Srt => "srt",
            SubtitleOutputFormatDto::Vtt => "vtt",
            SubtitleOutputFormatDto::Raw => "raw",
        }
        .to_string(),
    );
    let d_fmt = draft.clone();
    let fmt_opts = vec![
        SelectOption::new("srt", cs.sub_fmt_srt),
        SelectOption::new("vtt", cs.sub_fmt_vtt),
        SelectOption::new("raw", cs.sub_fmt_raw),
    ];

    let langs_ed = fields.subtitle_langs.clone();
    let d_langs = draft.clone();
    let bi_sig = Signal::new(d.subtitle_preferences.default_bilingual_merge);
    let d_bi = draft.clone();
    let cli_sig = Signal::new(d.subtitle_preferences.enable_cli_fallback);
    let d_cli = draft.clone();

    let ipc_ext = ctx.ipc.clone();
    let url_ext = local.quick_url.clone();
    let lang_ext = local.quick_lang.clone();
    let ipc_ds = ctx.ipc.clone();
    let url_ds = local.quick_url.clone();

    vstack(
        vec![
            card(
                vec![
                    title_text(cs.sub_title, 13.5),
                    muted_text(cs.sub_desc),
                    field_row(
                        cs.sub_output_format,
                        WidgetNode::component(
                            Select::new(fmt_opts, fmt_sig)
                                .width(300.0)
                                .on_change(move |val| {
                                    let mut n = d_fmt.get();
                                    n.subtitle_preferences.default_output_format =
                                        match val.as_str() {
                                            "vtt" => SubtitleOutputFormatDto::Vtt,
                                            "raw" => SubtitleOutputFormatDto::Raw,
                                            _ => SubtitleOutputFormatDto::Srt,
                                        };
                                    d_fmt.set(n);
                                }),
                        ),
                    ),
                    field_row(
                        cs.sub_preferred_langs,
                        WidgetNode::component(
                            TextInput::new(langs_ed)
                                .placeholder(cs.sub_add_lang_placeholder)
                                .clipboard(Arc::clone(&ctx.clipboard))
                                .width(420.0)
                                .on_change(move |raw| {
                                    let mut n = d_langs.get();
                                    n.subtitle_preferences.preferred_translate_languages = raw
                                        .split([',', ' '])
                                        .map(str::trim)
                                        .filter(|s| !s.is_empty())
                                        .map(String::from)
                                        .collect();
                                    d_langs.set(n);
                                }),
                        ),
                    ),
                    WidgetNode::component(Switch::new(cs.sub_bilingual_default, bi_sig).on_change(
                        move |v| {
                            let mut n = d_bi.get();
                            n.subtitle_preferences.default_bilingual_merge = v;
                            d_bi.set(n);
                        },
                    )),
                    WidgetNode::component(
                        Switch::new(cs.sub_enable_cli_fallback, cli_sig).on_change(move |v| {
                            let mut n = d_cli.get();
                            n.subtitle_preferences.enable_cli_fallback = v;
                            d_cli.set(n);
                        }),
                    ),
                ],
                8.0,
            ),
            card(
                vec![
                    title_text(cs.sub_quick_title, 13.0),
                    muted_text(cs.sub_quick_desc),
                    hstack(
                        vec![
                            WidgetNode::component(
                                TextInput::new(local.quick_url.clone())
                                    .placeholder(cs.sub_quick_url_placeholder)
                                    .clipboard(Arc::clone(&ctx.clipboard))
                                    .width(300.0),
                            ),
                            WidgetNode::component(
                                TextInput::new(local.quick_lang.clone())
                                    .placeholder(cs.sub_quick_lang_placeholder)
                                    .clipboard(Arc::clone(&ctx.clipboard))
                                    .width(100.0),
                            ),
                        ],
                        8.0,
                        FlexAlign::Start,
                    ),
                    hstack(
                        vec![
                            primary_button(cs.sub_btn_extract, move || {
                                let url = url_ext.get().text.trim().to_string();
                                if !url.is_empty() {
                                    let lang = lang_ext.get().text.trim().to_string();
                                    ipc_ext.send(MessageBody::FetchSubtitlesFromUrl(
                                        FetchSubtitlesFromUrlRequest {
                                            page_url: url,
                                            languages: (!lang.is_empty())
                                                .then_some(vec![lang])
                                                .unwrap_or_default(),
                                            output_format: Some(SubtitleOutputFormatDto::Srt),
                                            bilingual_merge: false,
                                            title: None,
                                            save_dir: None,
                                        },
                                    ));
                                }
                            }),
                            subtle_button(cs.sub_btn_downsub, move || {
                                let url = url_ds.get().text.trim().to_string();
                                if !url.is_empty() {
                                    ipc_ds.send(MessageBody::OpenDownSubFallback(
                                        OpenDownSubRequest {
                                            page_url: url,
                                            page_title: None,
                                            save_dir: None,
                                        },
                                    ));
                                }
                            }),
                        ],
                        8.0,
                        FlexAlign::Start,
                    ),
                ],
                6.0,
            ),
        ],
        10.0,
    )
}

pub fn external_tools_tab_node(ctx: &AppCtx) -> WidgetNode {
    let st = ctx.state.get();
    let cs = ctx.strings().creator;
    let tokens = current_theme_tokens();

    let ipc_redetect = ctx.ipc.clone();
    let mut rows = vec![card(
        vec![
            hstack(
                vec![
                    title_text(cs.tools_title, 13.5),
                    subtle_button(cs.tool_btn_redetect, move || {
                        ipc_redetect.send(MessageBody::ListExternalTools);
                    }),
                ],
                8.0,
                FlexAlign::SpaceBetween,
            ),
            muted_text(cs.tools_desc),
        ],
        6.0,
    )];

    for kind in ExternalToolKindDto::all() {
        let status = st.creator.external_tools.iter().find(|t| t.tool == kind);
        let installed = status.is_some_and(|t| t.installed);
        let source_label = status
            .map(|t| match t.source {
                ToolPathSourceDto::Custom => cs.tool_source_custom,
                ToolPathSourceDto::Managed => cs.tool_source_managed,
                ToolPathSourceDto::SystemPath => cs.tool_source_path,
                ToolPathSourceDto::NotFound => cs.tool_source_missing,
            })
            .unwrap_or(cs.tool_source_missing);
        let resolved = status
            .and_then(|t| t.resolved_path.clone())
            .unwrap_or_default();

        let path_ed = Signal::new(TextEditor::with_text(resolved));
        let ipc_inst = ctx.ipc.clone();
        let ipc_path = ctx.ipc.clone();
        let path_s = path_ed.clone();

        let mut btns = Vec::new();
        if kind.supports_managed_install() {
            let lbl = if installed {
                cs.tool_btn_upgrade
            } else {
                cs.tool_btn_install
            };
            btns.push(primary_button(lbl, move || {
                ipc_inst.send(MessageBody::InstallExternalTool(
                    InstallExternalToolRequest {
                        tool: kind,
                        download_url_override: None,
                        expected_sha256_override: None,
                        force: installed,
                    },
                ));
            }));
        }
        btns.push(subtle_button(cs.tool_btn_save_path, move || {
            let p = path_s.get().text.trim().to_string();
            ipc_path.send(MessageBody::SetExternalToolPath(
                SetExternalToolPathRequest {
                    tool: kind,
                    custom_path: p,
                },
            ));
        }));

        let mut card_nodes = vec![
            hstack(
                vec![
                    body_text(kind.display_name()),
                    status_badge(
                        if installed {
                            format!("{} ({source_label})", cs.tool_installed)
                        } else {
                            cs.tool_not_found.to_string()
                        },
                        if installed {
                            tokens.status_success
                        } else {
                            tokens.status_warning
                        },
                    ),
                ],
                8.0,
                FlexAlign::SpaceBetween,
            ),
        ];
        if let Some(version) = status.and_then(|t| t.version.as_deref()).filter(|v| !v.is_empty()) {
            card_nodes.push(muted_text(version));
        }
        if let Some(hint) = status
            .and_then(|t| t.install_hint.as_deref())
            .filter(|h| !h.is_empty())
        {
            card_nodes.push(muted_text(hint));
        }
        card_nodes.push(hstack(
            vec![
                WidgetNode::component(
                    TextInput::new(path_ed)
                        .placeholder(cs.tool_custom_path_placeholder)
                        .clipboard(Arc::clone(&ctx.clipboard))
                        .width(310.0),
                ),
                hstack(btns, 6.0, FlexAlign::Start),
            ],
            6.0,
            FlexAlign::Start,
        ));
        rows.push(card(card_nodes, 6.0));
    }

    vstack(rows, 8.0)
}
