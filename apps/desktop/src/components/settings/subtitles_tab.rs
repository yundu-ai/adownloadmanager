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
        div { class: "max-w-[820px] flex flex-col gap-3.5", "data-testid": "settings-tab-subtitles",
            // 1. Subtitle normalization & YouTube auto-translate preferences
            section { class: "px-4 py-3.5 rounded-lg border border-border bg-card text-card-foreground flex flex-col gap-[11px]",
                h3 { class: "m-0 text-[13.5px] font-semibold inline-flex items-center gap-[7px]",
                    IconFilm { size: 15 }
                    span { "{c.sub_title}" }
                }
                p { class: "m-0 text-[12.5px] text-muted-foreground", "{c.sub_desc}" }

                div { class: "flex flex-col gap-[5px] min-w-0",
                    label { class: "text-[11.5px] font-semibold text-muted-foreground", "{c.sub_output_format}" }
                    select {
                        class: "w-full min-w-0 h-8 px-[9px] rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-accent-soft disabled:opacity-50 disabled:cursor-not-allowed",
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

                div { class: "flex flex-col gap-[5px] min-w-0",
                    label { class: "text-[11.5px] font-semibold text-muted-foreground", "{c.sub_preferred_langs}" }
                    div { class: "flex flex-col gap-1.5", "data-testid": "preferred-langs-list",
                        for (idx, code) in prefs.preferred_translate_languages.iter().enumerate() {
                            {
                                let code_owned = code.clone();
                                let total = prefs.preferred_translate_languages.len();
                                rsx! {
                                    div {
                                        key: "lang-{code_owned}-{idx}",
                                        class: "flex items-center justify-between gap-2 px-2.5 py-[5px] border border-border rounded-(--radius) bg-muted",
                                        span { class: "num", "{idx + 1}. {code_owned}" }
                                        div { class: "flex items-center gap-2 flex-wrap",
                                            button {
                                                class: "inline-flex items-center justify-center gap-1 h-6 px-[7px] rounded-(--radius) border border-border bg-card text-foreground text-[11.5px] font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-50 disabled:cursor-not-allowed",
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
                                                class: "inline-flex items-center justify-center gap-1 h-6 px-[7px] rounded-(--radius) border border-border bg-card text-foreground text-[11.5px] font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-50 disabled:cursor-not-allowed",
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
                                                class: "inline-flex items-center justify-center gap-1 h-6 px-[7px] rounded-(--radius) border border-border bg-card text-foreground text-[11.5px] font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-50 disabled:cursor-not-allowed",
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

                    div { class: "flex items-center gap-2 flex-wrap mt-1.5",
                        input {
                            class: "flex-1 min-w-0 h-8 px-[9px] rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-accent-soft disabled:opacity-50 disabled:cursor-not-allowed",
                            placeholder: "{c.sub_add_lang_placeholder}",
                            value: "{new_lang_code}",
                            oninput: move |evt| new_lang_code.set(evt.value()),
                        }
                        button {
                            class: "inline-flex items-center justify-center gap-1 h-6 px-[7px] rounded-(--radius) border border-border bg-card text-foreground text-[11.5px] font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-50 disabled:cursor-not-allowed",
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

                label { class: "inline-flex items-center gap-[7px] text-[12.5px] cursor-pointer",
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

                label { class: "inline-flex items-center gap-[7px] text-[12.5px] cursor-pointer",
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
            section { class: "px-4 py-3.5 rounded-lg border border-border bg-card text-card-foreground flex flex-col gap-[11px]",
                h3 { class: "m-0 text-[13.5px] font-semibold inline-flex items-center gap-[7px]",
                    IconGlobe { size: 15 }
                    span { "{c.sub_quick_title}" }
                }
                p { class: "m-0 text-[12.5px] text-muted-foreground", "{c.sub_quick_desc}" }

                input {
                    class: "w-full min-w-0 h-8 px-[9px] rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-accent-soft disabled:opacity-50 disabled:cursor-not-allowed",
                    "data-testid": "input-quick-sub-url",
                    placeholder: "{c.sub_quick_url_placeholder}",
                    value: "{quick_url}",
                    oninput: move |evt| quick_url.set(evt.value()),
                }
                input {
                    class: "w-full min-w-0 h-8 px-[9px] rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-accent-soft disabled:opacity-50 disabled:cursor-not-allowed",
                    placeholder: "{c.sub_quick_lang_placeholder}",
                    value: "{quick_langs}",
                    oninput: move |evt| quick_langs.set(evt.value()),
                }

                div { class: "flex items-center gap-2 flex-wrap",
                    button {
                        class: "inline-flex items-center justify-center gap-1 h-6 px-[7px] rounded-(--radius) border border-primary/80 bg-primary text-primary-foreground text-[11.5px] font-semibold whitespace-nowrap transition-colors hover:bg-primary/90 disabled:opacity-50 disabled:cursor-not-allowed",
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
                        class: "inline-flex items-center justify-center gap-1 h-6 px-[7px] rounded-(--radius) border border-border bg-card text-foreground text-[11.5px] font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-50 disabled:cursor-not-allowed",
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
                    div { class: "text-[11px] text-muted-foreground", "data-testid": "quick-sub-result",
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
                    div { class: "text-[11px] text-muted-foreground", "DownSub: {ds.downsub_url}" }
                }
            }
        }
    }
}
