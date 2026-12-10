use adm_ipc::{MediaProbeResultDto, MediaSelectionDto, MessageBody, RemuxBackendPreference};
use eframe::egui;
use std::collections::HashMap;

use crate::i18n::{tr, Language};
use crate::ipc_client::DaemonClient;
use crate::widgets::{format_bytes, infer_name};

pub struct AddDialogsState {
    pub show_add_url: bool,
    pub new_url: String,
    pub new_filename: String,
    pub new_referer: String,
    pub new_connections: usize,
    pub new_limit_kbps: String,
    pub new_expected_checksum: String,
    pub show_add_media: bool,
    pub new_media_url: String,
    pub new_media_filename: String,
    pub new_media_referer: String,
    pub new_media_backend: RemuxBackendPreference,
    pub probe_result: Option<MediaProbeResultDto>,
    pub probe_error: Option<String>,
    pub seen_probe_version: u64,
    pub selected_video_id: String,
    pub selected_audio_id: String,
    pub selected_subtitle_id: String,
    pub audio_only: bool,
}

impl AddDialogsState {
    pub fn new(default_connections: usize) -> Self {
        Self {
            show_add_url: false,
            new_url: String::new(),
            new_filename: String::new(),
            new_referer: String::new(),
            new_connections: default_connections,
            new_limit_kbps: "0".into(),
            new_expected_checksum: String::new(),
            show_add_media: false,
            new_media_url: String::new(),
            new_media_filename: String::new(),
            new_media_referer: String::new(),
            new_media_backend: RemuxBackendPreference::Auto,
            probe_result: None,
            probe_error: None,
            seen_probe_version: 0,
            selected_video_id: String::new(),
            selected_audio_id: String::new(),
            selected_subtitle_id: String::new(),
            audio_only: false,
        }
    }

    pub fn sync_probe(
        &mut self,
        version: u64,
        result: Option<&MediaProbeResultDto>,
        error: Option<&str>,
    ) {
        if version == self.seen_probe_version {
            return;
        }
        self.seen_probe_version = version;
        self.probe_error = error.map(String::from);
        self.probe_result = result.cloned();
        if let Some(res) = result {
            if self.new_media_filename.trim().is_empty() {
                self.new_media_filename = res.suggested_title.clone();
            }
            self.selected_video_id = res
                .video_variants
                .first()
                .map(|v| v.id.clone())
                .unwrap_or_default();
            self.selected_audio_id = res
                .audio_tracks
                .first()
                .map(|a| a.id.clone())
                .unwrap_or_default();
            self.selected_subtitle_id.clear();
            self.audio_only = false;
        }
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        lang: Language,
        media_auto_best: bool,
        client: &DaemonClient,
    ) {
        let s = tr(lang);

        if self.show_add_url {
            let mut open = true;
            egui::Window::new(s.dlg_add_url_title)
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(s.field_url);
                    ui.add(egui::TextEdit::singleline(&mut self.new_url).desired_width(430.0));
                    ui.label(s.field_filename_opt);
                    ui.add(egui::TextEdit::singleline(&mut self.new_filename).desired_width(430.0));
                    ui.label(s.field_referer_opt);
                    ui.add(egui::TextEdit::singleline(&mut self.new_referer).desired_width(430.0));
                    ui.horizontal(|ui| {
                        ui.label(s.field_max_conns);
                        ui.add(egui::Slider::new(&mut self.new_connections, 1..=32));
                    });
                    ui.horizontal(|ui| {
                        ui.label(s.field_speed_limit);
                        ui.add(
                            egui::TextEdit::singleline(&mut self.new_limit_kbps)
                                .desired_width(80.0),
                        );
                    });
                    ui.label(s.props_expected_checksum);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_expected_checksum)
                            .desired_width(430.0),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button(s.btn_start_download).clicked()
                            && !self.new_url.trim().is_empty()
                        {
                            let url = self.new_url.trim().to_string();
                            let fname = if self.new_filename.trim().is_empty() {
                                infer_name(&url)
                            } else {
                                self.new_filename.trim().to_string()
                            };
                            let mut headers = HashMap::new();
                            if !self.new_referer.trim().is_empty() {
                                headers
                                    .insert("Referer".into(), self.new_referer.trim().to_string());
                            }
                            let limit = self
                                .new_limit_kbps
                                .trim()
                                .parse::<u64>()
                                .ok()
                                .filter(|&k| k > 0)
                                .map(|k| k * 1024);
                            let expected = {
                                let t = self.new_expected_checksum.trim();
                                (!t.is_empty()).then(|| t.to_string())
                            };
                            client.send(MessageBody::DownloadFile {
                                url,
                                filename: Some(fname),
                                headers,
                                max_connections: Some(self.new_connections),
                                speed_limit_bps: limit,
                                conflict_policy: None,
                                method: None,
                                post_body_b64: None,
                                expected_checksum: expected,
                            });
                            self.new_url.clear();
                            self.new_filename.clear();
                            self.new_referer.clear();
                            self.new_expected_checksum.clear();
                            self.show_add_url = false;
                        }
                        if ui.button(s.btn_cancel).clicked() {
                            self.show_add_url = false;
                        }
                    });
                });
            if !open {
                self.show_add_url = false;
            }
        }

        if self.show_add_media {
            let mut open = true;
            egui::Window::new(s.dlg_add_media_title)
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(s.field_manifest_url);
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.new_media_url)
                                .desired_width(340.0),
                        );
                        if !media_auto_best
                            && ui.button(s.btn_probe_media).clicked()
                            && !self.new_media_url.trim().is_empty()
                        {
                            let mut headers = HashMap::new();
                            if !self.new_media_referer.trim().is_empty() {
                                headers.insert(
                                    "Referer".into(),
                                    self.new_media_referer.trim().to_string(),
                                );
                            }
                            self.probe_error = None;
                            client.send(MessageBody::ProbeMedia {
                                manifest_url: self.new_media_url.trim().to_string(),
                                headers,
                                page_title: None,
                            });
                        }
                    });
                    ui.label(s.field_output_mp4);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_media_filename)
                            .desired_width(480.0),
                    );
                    ui.label(s.field_referer_opt);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_media_referer)
                            .desired_width(480.0),
                    );

                    if let Some(err) = &self.probe_error {
                        ui.colored_label(egui::Color32::from_rgb(248, 113, 113), err);
                    }

                    let mut drm_blocked = false;
                    if let Some(res) = &self.probe_result {
                        ui.add_space(6.0);
                        ui.separator();
                        if res.is_drm_protected {
                            drm_blocked = true;
                            let msg = res.drm_message.as_deref().unwrap_or(s.media_drm_blocked);
                            ui.colored_label(egui::Color32::from_rgb(248, 113, 113), msg);
                        } else if !media_auto_best {
                            ui.checkbox(&mut self.audio_only, s.media_audio_only);
                            if !self.audio_only && !res.video_variants.is_empty() {
                                ui.horizontal(|ui| {
                                    ui.label(s.media_video_track);
                                    let sel_label = res
                                        .video_variants
                                        .iter()
                                        .find(|v| v.id == self.selected_video_id)
                                        .map(|v| format_variant_entry(v))
                                        .unwrap_or_else(|| self.selected_video_id.clone());
                                    egui::ComboBox::from_id_salt("media_video_combo")
                                        .width(340.0)
                                        .selected_text(sel_label)
                                        .show_ui(ui, |ui| {
                                            for v in &res.video_variants {
                                                ui.selectable_value(
                                                    &mut self.selected_video_id,
                                                    v.id.clone(),
                                                    format_variant_entry(v),
                                                );
                                            }
                                        });
                                });
                            }
                            if !res.audio_tracks.is_empty() {
                                ui.horizontal(|ui| {
                                    ui.label(s.media_audio_track);
                                    let sel_label = res
                                        .audio_tracks
                                        .iter()
                                        .find(|a| a.id == self.selected_audio_id)
                                        .map(|a| a.label.clone())
                                        .unwrap_or_else(|| s.media_none.into());
                                    egui::ComboBox::from_id_salt("media_audio_combo")
                                        .width(340.0)
                                        .selected_text(sel_label)
                                        .show_ui(ui, |ui| {
                                            for a in &res.audio_tracks {
                                                ui.selectable_value(
                                                    &mut self.selected_audio_id,
                                                    a.id.clone(),
                                                    &a.label,
                                                );
                                            }
                                        });
                                });
                            }
                            if !res.subtitle_tracks.is_empty() {
                                ui.horizontal(|ui| {
                                    ui.label(s.media_subtitle_track);
                                    let sel_label = res
                                        .subtitle_tracks
                                        .iter()
                                        .find(|st| st.id == self.selected_subtitle_id)
                                        .map(|st| st.label.clone())
                                        .unwrap_or_else(|| s.media_none.into());
                                    egui::ComboBox::from_id_salt("media_sub_combo")
                                        .width(340.0)
                                        .selected_text(sel_label)
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(
                                                &mut self.selected_subtitle_id,
                                                String::new(),
                                                s.media_none,
                                            );
                                            for st in &res.subtitle_tracks {
                                                ui.selectable_value(
                                                    &mut self.selected_subtitle_id,
                                                    st.id.clone(),
                                                    &st.label,
                                                );
                                            }
                                        });
                                });
                            }
                        }
                    }

                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(s.field_remux_backend);
                        ui.selectable_value(
                            &mut self.new_media_backend,
                            RemuxBackendPreference::Auto,
                            s.backend_auto,
                        );
                        ui.selectable_value(
                            &mut self.new_media_backend,
                            RemuxBackendPreference::Native,
                            s.backend_native,
                        );
                        ui.selectable_value(
                            &mut self.new_media_backend,
                            RemuxBackendPreference::Ffmpeg,
                            s.backend_ffmpeg,
                        );
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let can_start = !drm_blocked && !self.new_media_url.trim().is_empty();
                        if ui
                            .add_enabled(can_start, egui::Button::new(s.btn_start_media))
                            .clicked()
                        {
                            let url = self.new_media_url.trim().to_string();
                            let fname = self.new_media_filename.trim();
                            let mut headers = HashMap::new();
                            if !self.new_media_referer.trim().is_empty() {
                                headers.insert(
                                    "Referer".into(),
                                    self.new_media_referer.trim().to_string(),
                                );
                            }
                            let selection = if media_auto_best || self.probe_result.is_none() {
                                None
                            } else {
                                Some(MediaSelectionDto {
                                    video_id: (!self.selected_video_id.is_empty())
                                        .then(|| self.selected_video_id.clone()),
                                    audio_id: (!self.selected_audio_id.is_empty())
                                        .then(|| self.selected_audio_id.clone()),
                                    subtitle_id: (!self.selected_subtitle_id.is_empty())
                                        .then(|| self.selected_subtitle_id.clone()),
                                    audio_only: self.audio_only,
                                })
                            };
                            client.send(MessageBody::DownloadMedia {
                                manifest_url: url,
                                filename: (!fname.is_empty()).then(|| fname.to_string()),
                                headers,
                                remux_backend: self.new_media_backend,
                                selection,
                            });
                            self.new_media_url.clear();
                            self.new_media_filename.clear();
                            self.new_media_referer.clear();
                            self.probe_result = None;
                            self.show_add_media = false;
                        }
                        if ui.button(s.btn_cancel).clicked() {
                            self.show_add_media = false;
                        }
                    });
                });
            if !open {
                self.show_add_media = false;
            }
        }
    }
}

fn format_variant_entry(v: &adm_ipc::MediaVariantDto) -> String {
    match v.estimated_bytes {
        Some(est) if est > 0 => format!("{} (~{})", v.label, format_bytes(est)),
        _ => v.label.clone(),
    }
}
