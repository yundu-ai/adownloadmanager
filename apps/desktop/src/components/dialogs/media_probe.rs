use adm_ipc::{MediaProbeResultDto, MediaVariantDto};
use dioxus::prelude::*;

use crate::format::{format_bytes, format_duration};
use crate::i18n::{tr, Language};
use crate::icons::{IconAlertTriangle, IconRadio};

pub fn pick_default_id(list: &[MediaVariantDto]) -> String {
    list.iter()
        .find(|v| v.is_default)
        .or_else(|| list.first())
        .map(|v| v.id.clone())
        .unwrap_or_default()
}

pub fn format_variant_option(v: &MediaVariantDto) -> String {
    let mut parts = Vec::new();
    if !v.label.is_empty() {
        parts.push(v.label.clone());
    }
    if let (Some(w), Some(h)) = (v.width, v.height) {
        let res = format!("{w}x{h}");
        if !v.label.contains(&res) {
            parts.push(res);
        }
    }
    if let Some(ref lang) = v.language.as_deref().filter(|s| !s.is_empty()) {
        parts.push(lang.to_string());
    }
    if v.bandwidth_bps > 0 {
        parts.push(format!("{} kbps", v.bandwidth_bps / 1000));
    }
    if let Some(bytes) = v.estimated_bytes.filter(|&b| b > 0) {
        parts.push(format!("~{}", format_bytes(bytes)));
    }
    if parts.is_empty() {
        v.id.clone()
    } else {
        parts.join(" · ")
    }
}

pub fn render_probe_result_card(
    info: &MediaProbeResultDto,
    lang: Language,
    mut selected_video: Signal<String>,
    mut selected_audio: Signal<String>,
    mut selected_subtitle: Signal<String>,
    mut audio_only: Signal<bool>,
) -> Element {
    let d = tr(lang).dialogs;

    rsx! {
        div { class: "adm-media-probe-card", "data-testid": "media-probe-result",
            div { class: "adm-media-meta-row",
                span { class: "adm-cat-pill num", "{info.protocol.to_ascii_uppercase()}" }
                if info.is_live {
                    span { class: "adm-badge-live", "data-testid": "media-live-badge",
                        IconRadio { size: 11 }
                        span { "{d.live_stream_badge}" }
                    }
                }
                if let Some(dur) = info.duration_secs.filter(|&v| v > 0.0) {
                    span { class: "adm-insp-stat num", "{format_duration(dur.round() as u64)}" }
                }
                if !info.suggested_title.is_empty() {
                    span { class: "adm-media-title", "{info.suggested_title}" }
                }
            }

            if info.is_drm_protected {
                div { class: "adm-drm-banner", "data-testid": "media-drm-notice",
                    div { class: "adm-insp-banner-head",
                        IconAlertTriangle { size: 15 }
                        strong { "{d.drm_blocked_title}" }
                    }
                    if !info.drm_systems.is_empty() {
                        div { class: "adm-drm-detail", "{info.drm_systems.join(\", \")}" }
                    }
                    if let Some(ref msg) = info.drm_message {
                        div { class: "adm-drm-detail", "{msg}" }
                    }
                }
            } else {
                div { class: "adm-form-grid-2",
                    if !info.video_variants.is_empty() {
                        div { class: "adm-field",
                            label { class: "adm-label", "{d.video_variant_label}" }
                            select {
                                class: "adm-select",
                                disabled: *audio_only.read(),
                                value: "{selected_video}",
                                onchange: move |evt| selected_video.set(evt.value()),
                                for v in info.video_variants.iter() {
                                    option {
                                        key: "vid-{v.id}",
                                        value: "{v.id}",
                                        "{format_variant_option(v)}"
                                    }
                                }
                            }
                        }
                    }
                    if !info.audio_tracks.is_empty() {
                        div { class: "adm-field",
                            label { class: "adm-label", "{d.audio_track_label}" }
                            select {
                                class: "adm-select",
                                value: "{selected_audio}",
                                onchange: move |evt| selected_audio.set(evt.value()),
                                for a in info.audio_tracks.iter() {
                                    option {
                                        key: "aud-{a.id}",
                                        value: "{a.id}",
                                        "{format_variant_option(a)}"
                                    }
                                }
                            }
                        }
                    }
                }

                div { class: "adm-form-grid-2",
                    if !info.subtitle_tracks.is_empty() {
                        div { class: "adm-field",
                            label { class: "adm-label", "{d.subtitle_track_label}" }
                            select {
                                class: "adm-select",
                                value: "{selected_subtitle}",
                                onchange: move |evt| selected_subtitle.set(evt.value()),
                                option { value: "", "{d.subtitle_none}" }
                                for sub in info.subtitle_tracks.iter() {
                                    option {
                                        key: "sub-{sub.id}",
                                        value: "{sub.id}",
                                        "{format_variant_option(sub)}"
                                    }
                                }
                            }
                        }
                    }
                    div { class: "adm-field adm-field-check-align",
                        label { class: "adm-check-label",
                            input {
                                r#type: "checkbox",
                                "data-testid": "chk-audio-only",
                                checked: *audio_only.read(),
                                onchange: move |evt| audio_only.set(evt.checked()),
                            }
                            span { "{d.audio_only_label}" }
                        }
                    }
                }
            }
        }
    }
}
