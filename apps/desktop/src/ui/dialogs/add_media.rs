//! "Add Media Stream" modal supporting HLS/DASH manifest probing, `MediaVariant`, `SubtitleTrack`,
//! `LiveRecording`, and lossless remux backend selection.

use std::collections::HashMap;
use std::sync::Arc;

use adm_ipc::{MediaSelectionDto, MessageBody, RemuxBackendPreference};
use ironside_core::component::{BuildContext, Component, Event, EventPropagation, WidgetNode};
use ironside_core::style::FlexAlign;
use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;
use ironside_widget::{Select, SelectOption, Switch, TextInput};

use crate::context::AppCtx;
use crate::ui::kit::{
    body_text, card, field_row, grid_cols, hstack, modal_overlay, primary_button, status_badge,
    subtle_button,
};

#[derive(Clone)]
pub struct AddMediaDialog {
    pub ctx: AppCtx,
    manifest_url: Signal<TextEditor>,
    filename: Signal<TextEditor>,
    save_dir: Signal<TextEditor>,
    video_variant: Signal<String>,
    audio_track: Signal<String>,
    subtitle_track: Signal<String>,
    audio_only: Signal<bool>,
    remux_backend: Signal<String>,
    queue_id: Signal<String>,
    start_now: Signal<bool>,
}

impl AddMediaDialog {
    pub fn new(ctx: AppCtx, initial_url: Option<String>) -> Self {
        let st = ctx.state.get();
        let default_q = st
            .queues
            .first()
            .map(|q| q.queue_id.clone())
            .unwrap_or_else(|| "main".into());
        Self {
            ctx,
            manifest_url: Signal::new(TextEditor::with_text(initial_url.unwrap_or_default())),
            filename: Signal::new(TextEditor::new()),
            save_dir: Signal::new(TextEditor::with_text(st.settings.download_dir.clone())),
            video_variant: Signal::new("best".into()),
            audio_track: Signal::new("default".into()),
            subtitle_track: Signal::new("none".into()),
            audio_only: Signal::new(false),
            remux_backend: Signal::new("auto".into()),
            queue_id: Signal::new(default_q),
            start_now: Signal::new(true),
        }
    }
}

impl Component for AddMediaDialog {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let app_close = self.ctx.clone();
        ctx.on_event(move |ev| match ev {
            Event::Dismiss(_) => {
                app_close.update_state(|st| st.close_dialog());
                EventPropagation::Stop
            }
            _ => EventPropagation::Continue,
        });

        let st = self.ctx.state.get();
        let d = self.ctx.strings().dialogs;
        let tokens = ironside_widget::current_theme_tokens();
        let probe_res = self.ctx.async_results.media_probe.get();

        let remux_opts = vec![
            SelectOption::new("auto", d.remux_auto),
            SelectOption::new("native", d.remux_native),
            SelectOption::new("ffmpeg", d.remux_ffmpeg),
        ];
        let mut variant_opts = vec![SelectOption::new("best", "Best Available")];
        let mut audio_opts = vec![SelectOption::new("default", "Default")];
        let mut sub_opts = vec![SelectOption::new("none", d.subtitle_none)];
        if let Some(ref probe) = probe_res {
            for v in &probe.video_variants {
                variant_opts.push(SelectOption::new(v.id.clone(), v.label.clone()));
            }
            for a in &probe.audio_tracks {
                audio_opts.push(SelectOption::new(a.id.clone(), a.label.clone()));
            }
            for sub in &probe.subtitle_tracks {
                sub_opts.push(SelectOption::new(sub.id.clone(), sub.label.clone()));
            }
        }
        let queue_opts: Vec<SelectOption> = if st.queues.is_empty() {
            vec![SelectOption::new("main", "Main")]
        } else {
            st.queues
                .iter()
                .map(|q| SelectOption::new(q.queue_id.clone(), q.name.clone()))
                .collect()
        };

        let ipc_probe = self.ctx.ipc.clone();
        let url_probe = self.manifest_url.clone();

        let ctx_submit = self.ctx.clone();
        let url_sub = self.manifest_url.clone();
        let fn_sub = self.filename.clone();
        let dir_sub = self.save_dir.clone();
        let var_sub = self.video_variant.clone();
        let aud_sub = self.audio_track.clone();
        let sub_sub = self.subtitle_track.clone();
        let audio_only_sub = self.audio_only.clone();
        let remux_sub = self.remux_backend.clone();
        let q_sub = self.queue_id.clone();
        let start_sub = self.start_now.clone();
        let ctx_cancel = self.ctx.clone();

        let host_pick = self.ctx.host.clone();
        let dir_pick = self.save_dir.clone();
        let browse_title = d.save_dir_label;

        let mut body = vec![field_row(
            d.manifest_url_label,
            hstack(
                vec![
                    WidgetNode::component(
                        TextInput::new(self.manifest_url.clone())
                            .placeholder("https://example.com/live/index.m3u8")
                            .clipboard(Arc::clone(&self.ctx.clipboard))
                            .width(380.0),
                    ),
                    subtle_button(d.probe_btn, move || {
                        let url = url_probe.get().text.trim().to_string();
                        if !url.is_empty() {
                            ipc_probe.send(MessageBody::ProbeMedia {
                                manifest_url: url,
                                headers: HashMap::new(),
                                page_title: None,
                            });
                        }
                    }),
                ],
                6.0,
                FlexAlign::Start,
            ),
        )];

        if let Some(ref probe) = probe_res {
            let mut probe_badges = vec![body_text(format!(
                "{} · {}",
                probe.protocol, probe.suggested_title
            ))];
            if probe.is_live {
                probe_badges.push(status_badge(d.live_stream_badge, tokens.status_danger));
            }
            if probe.is_drm_protected {
                probe_badges.push(status_badge(d.drm_blocked_title, tokens.status_danger));
            }
            body.push(card(vec![hstack(probe_badges, 8.0, FlexAlign::Start)], 4.0));
        }

        body.extend([
            hstack(
                vec![
                    field_row(
                        d.filename_label,
                        WidgetNode::component(
                            TextInput::new(self.filename.clone())
                                .placeholder(d.filename_placeholder)
                                .clipboard(Arc::clone(&self.ctx.clipboard))
                                .width(220.0),
                        ),
                    ),
                    field_row(
                        d.save_dir_label,
                        hstack(
                            vec![
                                WidgetNode::component(
                                    TextInput::new(self.save_dir.clone())
                                        .clipboard(Arc::clone(&self.ctx.clipboard))
                                        .width(170.0),
                                ),
                                subtle_button(d.browse, move || {
                                    if let Some(dir) = (host_pick.pick_folder)(browse_title) {
                                        dir_pick.set(TextEditor::with_text(dir));
                                    }
                                }),
                            ],
                            6.0,
                            FlexAlign::Start,
                        ),
                    ),
                ],
                10.0,
                FlexAlign::Start,
            ),
            grid_cols(
                3,
                vec![
                    field_row(
                        d.video_variant_label,
                        WidgetNode::component(
                            Select::new(variant_opts, self.video_variant.clone()).width(170.0),
                        ),
                    ),
                    field_row(
                        d.audio_track_label,
                        WidgetNode::component(
                            Select::new(audio_opts, self.audio_track.clone()).width(170.0),
                        ),
                    ),
                    field_row(
                        d.subtitle_track_label,
                        WidgetNode::component(
                            Select::new(sub_opts, self.subtitle_track.clone()).width(170.0),
                        ),
                    ),
                ],
                10.0,
            ),
            grid_cols(
                2,
                vec![
                    field_row(
                        d.queue_label,
                        WidgetNode::component(
                            Select::new(queue_opts, self.queue_id.clone()).width(260.0),
                        ),
                    ),
                    field_row(
                        d.remux_backend_label,
                        WidgetNode::component(
                            Select::new(remux_opts, self.remux_backend.clone()).width(260.0),
                        ),
                    ),
                ],
                12.0,
            ),
            grid_cols(
                2,
                vec![
                    WidgetNode::component(Switch::new(d.audio_only_label, self.audio_only.clone())),
                    WidgetNode::component(Switch::new(d.start_now, self.start_now.clone())),
                ],
                12.0,
            ),
            hstack(
                vec![
                    subtle_button(d.cancel, move || {
                        ctx_cancel.update_state(|st| st.close_dialog());
                    }),
                    primary_button(d.start_media_btn, move || {
                        let manifest_url = url_sub.get().text.trim().to_string();
                        if manifest_url.is_empty() {
                            return;
                        }
                        let remux = match remux_sub.get().as_str() {
                            "native" => RemuxBackendPreference::Native,
                            "ffmpeg" => RemuxBackendPreference::Ffmpeg,
                            _ => RemuxBackendPreference::Auto,
                        };
                        let variant = var_sub.get();
                        let sub = sub_sub.get();
                        let selection = MediaSelectionDto {
                            video_id: (variant != "best").then_some(variant),
                            audio_id: {
                                let a = aud_sub.get();
                                (a != "default").then_some(a)
                            },
                            subtitle_id: (sub != "none").then_some(sub),
                            audio_only: audio_only_sub.get(),
                            ..MediaSelectionDto::default()
                        };
                        let fn_text = fn_sub.get().text.trim().to_string();
                        let dir_text = dir_sub.get().text.trim().to_string();
                        ctx_submit
                            .ipc
                            .send_and_refresh_tasks(MessageBody::DownloadMedia {
                                manifest_url,
                                filename: (!fn_text.is_empty()).then_some(fn_text),
                                headers: HashMap::new(),
                                remux_backend: remux,
                                selection: Some(selection),
                                proxy_override: None,
                                save_dir: (!dir_text.is_empty()).then_some(dir_text),
                                queue_id: Some(q_sub.get()),
                                start_now: Some(start_sub.get()),
                                completion_action: None,
                            });
                        ctx_submit.update_state(|st| st.close_dialog());
                    }),
                ],
                8.0,
                FlexAlign::End,
            ),
        ]);

        modal_overlay(d.add_media_title, 600.0, body)
    }
}
