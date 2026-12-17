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
        div { class: "flex flex-col gap-2.5 rounded-md border border-border bg-sidebar p-3", "data-testid": "media-probe-result",
            div { class: "flex flex-wrap items-center gap-2",
                span { class: "num inline-flex max-w-full items-center truncate rounded bg-muted px-1.5 py-0.5 text-[11px] font-medium text-foreground", "{info.protocol.to_ascii_uppercase()}" }
                if info.is_live {
                    span { class: "inline-flex shrink-0 items-center gap-1 rounded bg-danger-soft px-1.5 py-0.5 text-[10px] font-bold tracking-wide text-status-danger", "data-testid": "media-live-badge",
                        IconRadio { size: 11 }
                        span { "{d.live_stream_badge}" }
                    }
                }
                if let Some(dur) = info.duration_secs.filter(|&v| v > 0.0) {
                    span { class: "num text-[11px] text-muted-foreground", "{format_duration(dur.round() as u64)}" }
                }
                if !info.suggested_title.is_empty() {
                    span { class: "truncate text-[12.5px] font-semibold", "{info.suggested_title}" }
                }
            }

            if info.is_drm_protected {
                div { class: "flex flex-col gap-1 rounded border border-status-danger/45 bg-danger-soft px-2.5 py-2.5 text-status-danger", "data-testid": "media-drm-notice",
                    div { class: "flex items-center gap-1.5 text-[12.5px]",
                        IconAlertTriangle { size: 15 }
                        strong { "{d.drm_blocked_title}" }
                    }
                    if !info.drm_systems.is_empty() {
                        div { class: "text-[11.5px] text-foreground", "{info.drm_systems.join(\", \")}" }
                    }
                    if let Some(ref msg) = info.drm_message {
                        div { class: "text-[11.5px] text-foreground", "{msg}" }
                    }
                }
            } else {
                div { class: "grid grid-cols-2 gap-2.5",
                    if !info.video_variants.is_empty() {
                        div { class: "flex min-w-0 flex-col gap-1.5",
                            label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.video_variant_label}" }
                            select {
                                class: "h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20 disabled:cursor-not-allowed disabled:opacity-50",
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
                        div { class: "flex min-w-0 flex-col gap-1.5",
                            label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.audio_track_label}" }
                            select {
                                class: "h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20 disabled:cursor-not-allowed disabled:opacity-50",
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

                div { class: "grid grid-cols-2 gap-2.5",
                    if !info.subtitle_tracks.is_empty() {
                        div { class: "flex min-w-0 flex-col gap-1.5",
                            label { class: "text-[11.5px] font-semibold text-muted-foreground", "{d.subtitle_track_label}" }
                            select {
                                class: "h-8 w-full min-w-0 rounded-md border border-input bg-background px-2.5 text-[12.5px] text-foreground transition-colors focus:border-primary focus:outline-none focus:ring-2 focus:ring-primary/20 disabled:cursor-not-allowed disabled:opacity-50",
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
                    div { class: "flex min-w-0 flex-col justify-end gap-1.5 pb-1.5",
                        label { class: "inline-flex cursor-pointer items-center gap-1.5 text-[12.5px]",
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
