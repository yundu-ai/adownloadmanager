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
            class: "adm-modal-backdrop",
            "data-testid": "dialog-add-media",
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
                    h3 { class: "adm-modal-title",
                        IconFilm { size: 16 }
                        span { "{d.add_media_title}" }
                    }
                    button {
                        class: "adm-btn adm-btn-icon adm-btn-subtle",
                        title: "{d.close}",
                        onclick: move |_| state.write().close_dialog(),
                        IconX { size: 15 }
                    }
                }

                div { class: "adm-modal-body",
                    // Manifest URL + Probe button
                    div { class: "adm-field",
                        label { class: "adm-label", "{d.manifest_url_label}" }
                        div { class: "adm-input-row",
                            input {
                                class: "adm-input",
                                r#type: "url",
                                "data-testid": "input-media-url",
                                placeholder: "https://example.com/live/index.m3u8",
                                value: "{manifest_url}",
                                oninput: move |evt| manifest_url.set(evt.value()),
                            }
                            button {
                                class: "adm-btn adm-btn-subtle adm-btn-sm",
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
                        div { class: "adm-inline-error", "{err}" }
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
                    div { class: "adm-form-grid-2",
                        div { class: "adm-field",
                            label { class: "adm-label", "{d.filename_label}" }
                            input {
                                class: "adm-input",
                                r#type: "text",
                                placeholder: "{d.filename_placeholder}",
                                value: "{filename_input}",
                                oninput: move |evt| filename_input.set(evt.value()),
                            }
                        }
                        div { class: "adm-field",
                            label { class: "adm-label", "{d.remux_backend_label}" }
                            select {
                                class: "adm-select",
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
                    div { class: "adm-form-grid-2",
                        div { class: "adm-field",
                            label { class: "adm-label", "{d.save_dir_label}" }
                            div { class: "adm-input-row",
                                input {
                                    class: "adm-input",
                                    r#type: "text",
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
                        div { class: "adm-field",
                            label { class: "adm-label", "{d.queue_label}" }
                            select {
                                class: "adm-select",
                                value: "{queue_id}",
                                onchange: move |evt| queue_id.set(evt.value()),
                                for q in queues.iter() {
                                    option { key: "mq-opt-{q.queue_id}", value: "{q.queue_id}", "{q.name}" }
                                }
                            }
                        }
                    }

                    // Start Now vs Later + Audio-Only toggle when not yet probed
                    div { class: "adm-form-row-between",
                        div { class: "adm-radio-group",
                            button {
                                class: if *start_now.read() { "adm-chip is-active" } else { "adm-chip" },
                                onclick: move |_| start_now.set(true),
                                "{d.start_now}"
                            }
                            button {
                                class: if !*start_now.read() { "adm-chip is-active" } else { "adm-chip" },
                                onclick: move |_| start_now.set(false),
                                "{d.download_later}"
                            }
                        }
                        if probe_snap.is_none() {
                            label { class: "adm-check-label",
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
                    div { class: "adm-collapsible",
                        button {
                            class: "adm-collapsible-trigger",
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
                            div { class: "adm-collapsible-body",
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
                                    label { class: "adm-label", "{d.custom_headers_label}" }
                                    textarea {
                                        class: "adm-textarea num",
                                        rows: "2",
                                        placeholder: "{d.custom_headers_placeholder}",
                                        value: "{custom_headers_input}",
                                        oninput: move |evt| custom_headers_input.set(evt.value()),
                                    }
                                }
                            }
                        }
                    }
                    label { class: "adm-check-row",
                        input {
                            r#type: "checkbox",
                            "data-testid": "chk-open-publish-draft",
                            checked: *open_publish_on_complete.read(),
                            onchange: move |evt| open_publish_on_complete.set(evt.checked()),
                        }
                        span { "{tr(lang).creator.chk_open_publish_on_complete}" }
                    }
                }

                div { class: "adm-modal-footer",
                    div {}
                    div { class: "adm-modal-footer-right",
                        button {
                            class: "adm-btn adm-btn-subtle",
                            onclick: move |_| state.write().close_dialog(),
                            "{d.cancel}"
                        }
                        button {
                            class: "adm-btn adm-btn-primary",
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
