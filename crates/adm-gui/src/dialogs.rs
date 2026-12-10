use adm_ipc::{MessageBody, RemuxBackendPreference};
use eframe::egui;
use std::collections::HashMap;

use crate::i18n::{tr, Language};
use crate::ipc_client::DaemonClient;
use crate::widgets::infer_name;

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
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, lang: Language, client: &DaemonClient) {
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
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_media_url).desired_width(430.0),
                    );
                    ui.label(s.field_output_mp4);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_media_filename)
                            .desired_width(430.0),
                    );
                    ui.label(s.field_referer_opt);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_media_referer)
                            .desired_width(430.0),
                    );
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
                        if ui.button(s.btn_start_media).clicked()
                            && !self.new_media_url.trim().is_empty()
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
                            client.send(MessageBody::DownloadMedia {
                                manifest_url: url,
                                filename: (!fname.is_empty()).then(|| fname.to_string()),
                                headers,
                                remux_backend: self.new_media_backend,
                            });
                            self.new_media_url.clear();
                            self.new_media_referer.clear();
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
