use adm_ipc::{
    AppSettings, FetchSubtitlesFromUrlRequest, MessageBody, OpenDownSubRequest,
    SubtitleOutputFormatDto,
};
use dioxus::prelude::*;

use crate::app::IpcHandle;
use crate::i18n::tr;
use crate::icons::{IconDownload, IconFilm, IconGlobe, IconPlus, IconX};
use crate::state::DesktopState;

#[component]
pub fn SubtitlesTab(
    state: Signal<DesktopState>,
    mut draft: Signal<AppSettings>,
    ipc: IpcHandle,
) -> Element {
    let snap = state.read();
    let lang = snap.ui.language;
    let last_fetch = snap.creator.last_subtitle_fetch.clone();
    let last_downsub = snap.creator.last_downsub_session.clone();
    drop(snap);

    let c = tr(lang).creator;
    let prefs = draft.read().subtitle_preferences.clone();
    let mut new_lang_code = use_signal(String::new);
    let mut quick_url = use_signal(String::new);
    let mut quick_langs = use_signal(String::new);

    let fmt_str = match prefs.default_output_format {
        SubtitleOutputFormatDto::Srt => "srt",
        SubtitleOutputFormatDto::Vtt => "vtt",
        SubtitleOutputFormatDto::Raw => "raw",
    };

    let ipc_extract = ipc.clone();
    let ipc_downsub = ipc.clone();

    rsx! {
        div { class: "adm-settings-pane", "data-testid": "settings-tab-subtitles",
            // 1. Subtitle normalization & YouTube auto-translate preferences
            section { class: "adm-settings-card",
                h3 { class: "adm-settings-card-title",
                    IconFilm { size: 15 }
                    span { "{c.sub_title}" }
                }
                p { class: "adm-overview-desc", "{c.sub_desc}" }

                div { class: "adm-field",
                    label { class: "adm-field-label", "{c.sub_output_format}" }
                    select {
                        class: "adm-select",
                        "data-testid": "select-subtitle-format",
                        value: "{fmt_str}",
                        onchange: move |evt| {
                            let next = match evt.value().as_str() {
                                "vtt" => SubtitleOutputFormatDto::Vtt,
                                "raw" => SubtitleOutputFormatDto::Raw,
                                _ => SubtitleOutputFormatDto::Srt,
                            };
                            draft.write().subtitle_preferences.default_output_format = next;
                        },
                        option { value: "srt", "{c.sub_fmt_srt}" }
                        option { value: "vtt", "{c.sub_fmt_vtt}" }
                        option { value: "raw", "{c.sub_fmt_raw}" }
                    }
                }

                div { class: "adm-field",
                    label { class: "adm-field-label", "{c.sub_preferred_langs}" }
                    div { class: "adm-creator-lang-list", "data-testid": "preferred-langs-list",
                        for (idx, code) in prefs.preferred_translate_languages.iter().enumerate() {
                            {
                                let code_owned = code.clone();
                                let total = prefs.preferred_translate_languages.len();
                                rsx! {
                                    div {
                                        key: "lang-{code_owned}-{idx}",
                                        class: "adm-creator-lang-chip",
                                        span { class: "num", "{idx + 1}. {code_owned}" }
                                        div { class: "adm-creator-row",
                                            button {
                                                class: "adm-btn adm-btn-subtle adm-btn-xs",
                                                disabled: idx == 0,
                                                onclick: move |_| {
                                                    let mut d = draft.write();
                                                    let list = &mut d.subtitle_preferences.preferred_translate_languages;
                                                    if idx > 0 && idx < list.len() {
                                                        list.swap(idx, idx - 1);
                                                    }
                                                },
                                                "↑"
                                            }
                                            button {
                                                class: "adm-btn adm-btn-subtle adm-btn-xs",
                                                disabled: idx + 1 >= total,
                                                onclick: move |_| {
                                                    let mut d = draft.write();
                                                    let list = &mut d.subtitle_preferences.preferred_translate_languages;
                                                    if idx + 1 < list.len() {
                                                        list.swap(idx, idx + 1);
                                                    }
                                                },
                                                "↓"
                                            }
                                            button {
                                                class: "adm-btn adm-btn-subtle adm-btn-xs",
                                                onclick: move |_| {
                                                    let mut d = draft.write();
                                                    let list = &mut d.subtitle_preferences.preferred_translate_languages;
                                                    if idx < list.len() {
                                                        list.remove(idx);
                                                    }
                                                },
                                                IconX { size: 11 }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    div { class: "adm-creator-row", style: "margin-top: 6px;",
                        input {
                            class: "adm-input",
                            style: "flex: 1;",
                            placeholder: "{c.sub_add_lang_placeholder}",
                            value: "{new_lang_code}",
                            oninput: move |evt| new_lang_code.set(evt.value()),
                        }
                        button {
                            class: "adm-btn adm-btn-subtle adm-btn-xs",
                            "data-testid": "btn-add-preferred-lang",
                            onclick: move |_| {
                                let code = new_lang_code.read().trim().to_string();
                                if !code.is_empty() {
                                    let mut d = draft.write();
                                    let list = &mut d.subtitle_preferences.preferred_translate_languages;
                                    if !list.iter().any(|existing| existing.eq_ignore_ascii_case(&code)) {
                                        list.push(code);
                                    }
                                    new_lang_code.set(String::new());
                                }
                            },
                            IconPlus { size: 12 }
                            span { "+" }
                        }
                    }
                }

                label { class: "adm-check-row",
                    input {
                        r#type: "checkbox",
                        checked: prefs.default_bilingual_merge,
                        onchange: move |evt| {
                            draft.write().subtitle_preferences.default_bilingual_merge =
                                evt.checked();
                        },
                    }
                    span { "{c.sub_bilingual_default}" }
                }

                label { class: "adm-check-row",
                    input {
                        r#type: "checkbox",
                        checked: prefs.enable_cli_fallback,
                        onchange: move |evt| {
                            draft.write().subtitle_preferences.enable_cli_fallback = evt.checked();
                        },
                    }
                    span { "{c.sub_enable_cli_fallback}" }
                }
            }

            // 2. Desktop quick subtitle extraction & DownSub browser fallback
            section { class: "adm-settings-card",
                h3 { class: "adm-settings-card-title",
                    IconGlobe { size: 15 }
                    span { "{c.sub_quick_title}" }
                }
                p { class: "adm-overview-desc", "{c.sub_quick_desc}" }

                input {
                    class: "adm-input",
                    "data-testid": "input-quick-sub-url",
                    placeholder: "{c.sub_quick_url_placeholder}",
                    value: "{quick_url}",
                    oninput: move |evt| quick_url.set(evt.value()),
                }
                input {
                    class: "adm-input",
                    placeholder: "{c.sub_quick_lang_placeholder}",
                    value: "{quick_langs}",
                    oninput: move |evt| quick_langs.set(evt.value()),
                }

                div { class: "adm-creator-row",
                    button {
                        class: "adm-btn adm-btn-primary adm-btn-xs",
                        "data-testid": "btn-quick-extract-sub",
                        disabled: quick_url.read().trim().is_empty(),
                        onclick: move |_| {
                            let url = quick_url.read().trim().to_string();
                            let langs: Vec<String> = quick_langs
                                .read()
                                .split(',')
                                .map(|s| s.trim().to_string())
                                .filter(|s| !s.is_empty())
                                .collect();
                            ipc_extract.send(MessageBody::FetchSubtitlesFromUrl(
                                FetchSubtitlesFromUrlRequest {
                                    page_url: url,
                                    title: None,
                                    languages: langs,
                                    save_dir: None,
                                    output_format: Some(
                                        draft.read().subtitle_preferences.default_output_format,
                                    ),
                                    bilingual_merge: draft
                                        .read()
                                        .subtitle_preferences
                                        .default_bilingual_merge,
                                },
                            ));
                        },
                        IconDownload { size: 12 }
                        span { "{c.sub_btn_extract}" }
                    }
                    button {
                        class: "adm-btn adm-btn-subtle adm-btn-xs",
                        "data-testid": "btn-quick-downsub",
                        disabled: quick_url.read().trim().is_empty(),
                        onclick: move |_| {
                            let url = quick_url.read().trim().to_string();
                            ipc_downsub.send(MessageBody::OpenDownSubFallback(OpenDownSubRequest {
                                page_url: url,
                                page_title: None,
                                save_dir: None,
                            }));
                        },
                        IconGlobe { size: 12 }
                        span { "{c.sub_btn_downsub}" }
                    }
                }

                if let Some(res) = last_fetch {
                    div { class: "adm-field-hint", "data-testid": "quick-sub-result",
                        if let Some(ref tool) = res.fallback_used {
                            span { "[{tool}] " }
                        }
                        if !res.output_paths.is_empty() {
                            span { "{res.output_paths.join(\", \")}" }
                        } else if let Some(ref ds_url) = res.downsub_url {
                            span { "DownSub: {ds_url}" }
                        }
                    }
                }
                if let Some(ds) = last_downsub {
                    div { class: "adm-field-hint", "DownSub: {ds.downsub_url}" }
                }
            }
        }
    }
}
