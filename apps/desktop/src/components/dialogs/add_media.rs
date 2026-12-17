use adm_ipc::{
    MediaProbeResultDto, MediaSelectionDto, MessageBody, RemuxBackendPreference, MAIN_QUEUE_ID,
};
use dioxus::prelude::*;
use std::path::Path;

use crate::app::IpcHandle;
use crate::components::dialogs::media_probe::{pick_default_id, render_probe_result_card};
use crate::headers::build_request_headers;
use crate::i18n::tr;
use crate::icons::{IconChevronDown, IconChevronUp, IconFilm, IconFolderOpen, IconX};
use crate::prefs::save_prefs;
use crate::state::DesktopState;
use crate::window_ops::pick_directory;

#[component]
pub fn AddMediaDialog(
    mut state: Signal<DesktopState>,
    ipc: IpcHandle,
    initial_url: Option<String>,
) -> Element {
    let defaults = {
        let snap = state.read();
        (
            snap.settings.download_dir.clone(),
            snap.queues
                .first()
                .map(|q| q.queue_id.clone())
                .unwrap_or_else(|| MAIN_QUEUE_ID.to_string()),
        )
    };

    let mut manifest_url = use_signal(move || initial_url.unwrap_or_default());
    let mut filename_input = use_signal(String::new);
    let mut save_dir_input = use_signal(move || defaults.0);
    let mut queue_id = use_signal(move || defaults.1);
    let mut start_now = use_signal(|| true);
    let mut open_publish_on_complete = use_signal(|| false);
    let mut remux_backend = use_signal(|| RemuxBackendPreference::Auto);

    let mut probing = use_signal(|| false);
    let mut probe_error = use_signal(|| Option::<String>::None);
    let mut probe_result = use_signal(|| Option::<MediaProbeResultDto>::None);

    let mut selected_video = use_signal(String::new);
    let mut selected_audio = use_signal(String::new);
    let mut selected_subtitle = use_signal(String::new);
    let mut audio_only = use_signal(|| false);

    let mut headers_open = use_signal(|| false);
    let mut referer_input = use_signal(String::new);
    let mut custom_headers_input = use_signal(String::new);

    let snap = state.read();
    let lang = snap.ui.language;
    let queues = snap.queues.clone();
    drop(snap);

    let d = tr(lang).dialogs;
    let probe_snap = probe_result.read().clone();
    let is_drm = probe_snap.as_ref().is_some_and(|p| p.is_drm_protected);
    let has_url = !manifest_url.read().trim().is_empty();
    let can_submit = has_url && !is_drm;
    let remux_str = remux_to_str(*remux_backend.read());

    let ipc_probe = ipc.clone();
    let ipc_submit = ipc.clone();

    rsx! {
        div {
            class: "adm-modal-backdrop fixed inset-0 z-80 flex items-center justify-center bg-black/45 p-5 backdrop-blur-[2px]",
            "data-testid": "dialog-add-media",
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
                    h3 { class: "m-0 inline-flex items-center gap-1.5 text-[14.5px] font-semibold",
                        IconFilm { size: 16 }
                        span { "{d.add_media_title}" }
                    }
                    button {
                        class: "inline-flex h-8 w-8 items-center justify-center whitespace-nowrap rounded-md border border-border bg-card p-0 text-[12.5px] font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                        title: "{d.close}",
                        onclick: move |_| state.write().close_dialog(),
                        IconX { size: 15 }
                    }
                }

                div { class: "flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-4",
                    // Manifest URL + Probe button
                    div { class: "flex min-w-0 flex-col gap-1.5",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.manifest_url_label}" }
                        div { class: "flex w-full items-center gap-1.5",
                            input {
                                class: "h-8 min-w-0 flex-1 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20 disabled:cursor-not-allowed disabled:opacity-50",
                                r#type: "url",
                                "data-testid": "input-media-url",
                                placeholder: "https://example.com/live/index.m3u8",
                                value: "{manifest_url}",
                                oninput: move |evt| manifest_url.set(evt.value()),
                            }
                            button {
                                class: "inline-flex h-7 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-border bg-card px-2.5 text-xs font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                                "data-testid": "btn-probe-media",
                                disabled: !has_url || *probing.read(),
                                onclick: move |_| {
                                    let url = manifest_url.read().trim().to_string();
                                    let headers = build_request_headers(
                                        &custom_headers_input.read(),
                                        &referer_input.read(),
                                        "",
                                        "",
                                    );
                                    let client = ipc_probe.clone();
                                    probing.set(true);
                                    probe_error.set(None);
                                    spawn(async move {
                                        let resp = client
                                            .request(MessageBody::ProbeMedia {
                                                manifest_url: url,
                                                headers,
                                                page_title: None,
                                            })
                                            .await;
                                        probing.set(false);
                                        match resp {
                                            Ok(MessageBody::MediaProbeResult { result }) => {
                                                if filename_input.read().trim().is_empty()
                                                    && !result.suggested_title.trim().is_empty()
                                                {
                                                    filename_input.set(result.suggested_title.clone());
                                                }
                                                selected_video.set(pick_default_id(&result.video_variants));
                                                selected_audio.set(pick_default_id(&result.audio_tracks));
                                                selected_subtitle.set(String::new());
                                                probe_result.set(Some(result));
                                            }
                                            Ok(MessageBody::Error { message, .. }) => {
                                                probe_error.set(Some(message));
                                            }
                                            Err(e) => probe_error.set(Some(e)),
                                            _ => {}
                                        }
                                    });
                                },
                                if *probing.read() { "{d.probing_label}" } else { "{d.probe_btn}" }
                            }
                        }
                    }

                    if let Some(err) = probe_error.read().as_ref() {
                        div { class: "rounded bg-danger-soft px-2 py-1.5 text-[11.5px] text-status-danger", "{err}" }
                    }

                    if let Some(ref info) = probe_snap {
                        {render_probe_result_card(
                            info,
                            lang,
                            selected_video,
                            selected_audio,
                            selected_subtitle,
                            audio_only,
                        )}
                    }

                    // Filename + Remux Backend
                    div { class: "grid grid-cols-2 gap-2.5",
                        div { class: "flex min-w-0 flex-col gap-1.5",
                            label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.filename_label}" }
                            input {
                                class: "h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                                r#type: "text",
                                placeholder: "{d.filename_placeholder}",
                                value: "{filename_input}",
                                oninput: move |evt| filename_input.set(evt.value()),
                            }
                        }
                        div { class: "flex min-w-0 flex-col gap-1.5",
                            label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.remux_backend_label}" }
                            select {
                                class: "h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                                "data-testid": "select-remux-backend",
                                value: "{remux_str}",
                                onchange: move |evt| remux_backend.set(str_to_remux(&evt.value())),
                                option { value: "auto", "{d.remux_auto}" }
                                option { value: "native", "{d.remux_native}" }
                                option { value: "ffmpeg", "{d.remux_ffmpeg}" }
                            }
                        }
                    }

                    // Save Dir + Queue
                    div { class: "grid grid-cols-2 gap-2.5",
                        div { class: "flex min-w-0 flex-col gap-1.5",
                            label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.save_dir_label}" }
                            div { class: "flex w-full items-center gap-1.5",
                                input {
                                    class: "h-8 min-w-0 flex-1 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                                    r#type: "text",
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
                        div { class: "flex min-w-0 flex-col gap-1.5",
                            label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.queue_label}" }
                            select {
                                class: "h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                                value: "{queue_id}",
                                onchange: move |evt| queue_id.set(evt.value()),
                                for q in queues.iter() {
                                    option { key: "mq-opt-{q.queue_id}", value: "{q.queue_id}", "{q.name}" }
                                }
                            }
                        }
                    }

                    // Start Now vs Later + Audio-Only toggle when not yet probed
                    div { class: "flex flex-wrap items-center justify-between gap-2.5",
                        div { class: "inline-flex items-center gap-1.5",
                            button {
                                class: if *start_now.read() {
                                    "h-7 rounded-md border border-primary bg-accent-soft px-2.5 text-xs font-semibold text-primary transition-colors"
                                } else {
                                    "h-7 rounded-md border border-border bg-background px-2.5 text-xs text-foreground transition-colors hover:bg-accent"
                                },
                                onclick: move |_| start_now.set(true),
                                "{d.start_now}"
                            }
                            button {
                                class: if !*start_now.read() {
                                    "h-7 rounded-md border border-primary bg-accent-soft px-2.5 text-xs font-semibold text-primary transition-colors"
                                } else {
                                    "h-7 rounded-md border border-border bg-background px-2.5 text-xs text-foreground transition-colors hover:bg-accent"
                                },
                                onclick: move |_| start_now.set(false),
                                "{d.download_later}"
                            }
                        }
                        if probe_snap.is_none() {
                            label { class: "inline-flex cursor-pointer items-center gap-1.5 text-[12.5px]",
                                input {
                                    r#type: "checkbox",
                                    checked: *audio_only.read(),
                                    onchange: move |evt| audio_only.set(evt.checked()),
                                }
                                span { "{d.audio_only_label}" }
                            }
                        }
                    }

                    // Collapsible Headers / Referer
                    div { class: "overflow-hidden rounded-md border border-border bg-sidebar",
                        button {
                            class: "flex w-full items-center justify-between border-0 bg-transparent px-3 py-2 text-xs font-semibold text-foreground transition-colors hover:bg-accent",
                            onclick: move |_| {
                                let next = !*headers_open.read();
                                headers_open.set(next);
                            },
                            span { "{d.advanced_headers_toggle}" }
                            if *headers_open.read() {
                                IconChevronUp { size: 14 }
                            } else {
                                IconChevronDown { size: 14 }
                            }
                        }
                        if *headers_open.read() {
                            div { class: "flex flex-col gap-2.5 border-t border-border px-3 py-2.5",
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
                                    label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.custom_headers_label}" }
                                    textarea {
                                        class: "num w-full min-w-0 resize-y rounded-md border border-input bg-background px-2.5 py-1.5 text-[12.5px] leading-snug text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20",
                                        rows: "2",
                                        placeholder: "{d.custom_headers_placeholder}",
                                        value: "{custom_headers_input}",
                                        oninput: move |evt| custom_headers_input.set(evt.value()),
                                    }
                                }
                            }
                        }
                    }
                    label { class: "inline-flex cursor-pointer items-center gap-1.5 text-[12.5px]",
                        input {
                            r#type: "checkbox",
                            "data-testid": "chk-open-publish-draft",
                            checked: *open_publish_on_complete.read(),
                            onchange: move |evt| open_publish_on_complete.set(evt.checked()),
                        }
                        span { "{tr(lang).creator.chk_open_publish_on_complete}" }
                    }
                }

                div { class: "flex shrink-0 items-center justify-between gap-2.5 border-t border-border bg-sidebar px-4 py-3",
                    div {}
                    div { class: "flex items-center gap-2",
                        button {
                            class: "inline-flex h-8 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-border bg-card px-2.5 text-[12.5px] font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                            onclick: move |_| state.write().close_dialog(),
                            "{d.cancel}"
                        }
                        button {
                            class: "inline-flex h-8 items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-primary/80 bg-primary px-3 text-[12.5px] font-semibold text-primary-foreground transition-colors hover:bg-primary/90 disabled:cursor-not-allowed disabled:opacity-50",
                            "data-testid": "btn-submit-add-media",
                            disabled: !can_submit,
                            onclick: move |_| {
                                let url = manifest_url.read().trim().to_string();
                                if url.is_empty() || is_drm {
                                    return;
                                }
                                let mut headers = build_request_headers(
                                    &custom_headers_input.read(),
                                    &referer_input.read(),
                                    "",
                                    "",
                                );
                                if *open_publish_on_complete.read() {
                                    headers.insert(
                                        "X-ADM-Publish-Draft-On-Complete".into(),
                                        "1".into(),
                                    );
                                }
                                let vid = trim_opt(&selected_video.read());
                                let aud = trim_opt(&selected_audio.read());
                                let sub = trim_opt(&selected_subtitle.read());
                                let ao = *audio_only.read();
                                let selection = if vid.is_some() || aud.is_some() || sub.is_some() || ao {
                                    Some(MediaSelectionDto {
                                        video_id: if ao { None } else { vid },
                                        audio_id: aud,
                                        subtitle_id: sub,
                                        audio_only: ao,
                                        subtitle_attachments: None,
                                        ..Default::default()
                                    })
                                } else {
                                    None
                                };
                                let prefs = {
                                    let mut st = state.write();
                                    st.prefs.push_url_history(&url);
                                    st.close_dialog();
                                    st.prefs.clone()
                                };
                                save_prefs(&prefs);

                                ipc_submit.send_and_refresh_tasks(MessageBody::DownloadMedia {
                                    manifest_url: url,
                                    filename: trim_opt(&filename_input.read()),
                                    headers,
                                    remux_backend: *remux_backend.read(),
                                    selection,
                                    proxy_override: None,
                                    save_dir: trim_opt(&save_dir_input.read()),
                                    queue_id: trim_opt(&queue_id.read()),
                                    start_now: Some(*start_now.read()),
                                    completion_action: None,
                                });
                            },
                            "{d.start_media_btn}"
                        }
                    }
                }
            }
        }
    }
}

fn remux_to_str(pref: RemuxBackendPreference) -> &'static str {
    match pref {
        RemuxBackendPreference::Auto => "auto",
        RemuxBackendPreference::Native => "native",
        RemuxBackendPreference::Ffmpeg => "ffmpeg",
    }
}

fn str_to_remux(raw: &str) -> RemuxBackendPreference {
    match raw {
        "native" => RemuxBackendPreference::Native,
        "ffmpeg" => RemuxBackendPreference::Ffmpeg,
        _ => RemuxBackendPreference::Auto,
    }
}

fn trim_opt(raw: &str) -> Option<String> {
    let t = raw.trim();
    if t.is_empty() { None } else { Some(t.to_string()) }
}
