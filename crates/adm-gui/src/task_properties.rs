use adm_ipc::{MessageBody, TaskStatusDto};
use eframe::egui;

use crate::i18n::{tr, translate_category, translate_status};
use crate::ipc_client::DaemonClient;
use crate::task_table::format_timestamp;
use crate::widgets::format_bytes;

pub struct TaskPropertiesDialogState {
    pub open: bool,
    pub task_id: String,
    pub url: String,
    pub filename: String,
    pub referer: String,
    pub description: String,
    pub headers_text: String,
    pub speed_limit_kbps: String,
    pub expected_checksum: String,
    pub hash_algo: String,
    pub output_path: String,
    pub category: String,
    pub queue_id: String,
    pub status: String,
    pub created_at: i64,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub actual_checksum: Option<String>,
    pub checksum_status: Option<String>,
    pub post_process_result: Option<String>,
    pub awaiting_address_refresh: bool,
}

impl Default for TaskPropertiesDialogState {
    fn default() -> Self {
        Self {
            open: false,
            task_id: String::new(),
            url: String::new(),
            filename: String::new(),
            referer: String::new(),
            description: String::new(),
            headers_text: String::new(),
            speed_limit_kbps: "0".into(),
            expected_checksum: String::new(),
            hash_algo: "sha256".into(),
            output_path: String::new(),
            category: String::new(),
            queue_id: String::new(),
            status: String::new(),
            created_at: 0,
            downloaded_bytes: 0,
            total_bytes: None,
            actual_checksum: None,
            checksum_status: None,
            post_process_result: None,
            awaiting_address_refresh: false,
        }
    }
}

impl TaskPropertiesDialogState {
    pub fn open_for(&mut self, task: &TaskStatusDto) {
        self.open = true;
        self.task_id = task.task_id.clone();
        self.url = task.url.clone();
        self.filename = task.filename.clone();
        self.referer = task.referer.clone().unwrap_or_default();
        self.description = task.description.clone().unwrap_or_default();
        let mut hdr_lines: Vec<String> = task
            .headers
            .iter()
            .filter(|(k, _)| !k.eq_ignore_ascii_case("referer"))
            .map(|(k, v)| format!("{k}: {v}"))
            .collect();
        hdr_lines.sort();
        self.headers_text = hdr_lines.join("\n");
        self.speed_limit_kbps = task
            .speed_limit_bps
            .map(|b| (b / 1024).to_string())
            .unwrap_or_else(|| "0".into());
        self.expected_checksum = task.expected_checksum.clone().unwrap_or_default();
        self.output_path = task.output_path.clone();
        self.category = task.category.clone();
        self.queue_id = task.queue_id.clone();
        self.status = task.status.clone();
        self.created_at = task.created_at;
        self.downloaded_bytes = task.downloaded_bytes;
        self.total_bytes = task.total_bytes;
        self.actual_checksum = task.actual_checksum.clone();
        self.checksum_status = task.checksum_status.clone();
        self.post_process_result = task.post_process_result.clone();
        self.awaiting_address_refresh = task.awaiting_address_refresh;
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        lang: &str,
        tasks: &[TaskStatusDto],
        client: &DaemonClient,
    ) {
        if !self.open {
            return;
        }
        if let Some(live) = tasks.iter().find(|t| t.task_id == self.task_id) {
            self.output_path = live.output_path.clone();
            self.status = live.status.clone();
            self.downloaded_bytes = live.downloaded_bytes;
            self.total_bytes = live.total_bytes;
            self.actual_checksum = live.actual_checksum.clone();
            self.checksum_status = live.checksum_status.clone();
            self.post_process_result = live.post_process_result.clone();
            self.awaiting_address_refresh = live.awaiting_address_refresh;
        }

        let s = tr(lang);
        let dlg = &s.dialogs;
        let tbl = &s.table;
        let com = &s.common;
        let mut keep_open = true;

        egui::Window::new(dlg.props_title.as_str())
            .open(&mut keep_open)
            .collapsible(false)
            .resizable(false)
            .default_width(560.0)
            .show(ctx, |ui| {
                egui::Grid::new("task_props_grid")
                    .num_columns(2)
                    .spacing([10.0, 6.0])
                    .show(ui, |ui| {
                        ui.strong(dlg.field_url.as_str());
                        ui.add(egui::TextEdit::singleline(&mut self.url).desired_width(380.0));
                        ui.end_row();

                        ui.strong(dlg.offer_filename_label.as_str());
                        ui.add(egui::TextEdit::singleline(&mut self.filename).desired_width(380.0));
                        ui.end_row();

                        ui.strong(dlg.field_referer_opt.as_str());
                        ui.add(egui::TextEdit::singleline(&mut self.referer).desired_width(380.0));
                        ui.end_row();

                        ui.strong(dlg.props_description.as_str());
                        ui.add(
                            egui::TextEdit::singleline(&mut self.description).desired_width(380.0),
                        );
                        ui.end_row();

                        ui.strong(dlg.props_headers_label.as_str());
                        ui.add(
                            egui::TextEdit::multiline(&mut self.headers_text)
                                .hint_text("Cookie: ...\nAuthorization: ...")
                                .desired_width(380.0)
                                .desired_rows(2),
                        );
                        ui.end_row();

                        ui.strong(dlg.field_speed_limit.as_str());
                        ui.add(
                            egui::TextEdit::singleline(&mut self.speed_limit_kbps)
                                .desired_width(100.0),
                        );
                        ui.end_row();

                        ui.strong(dlg.props_expected_checksum.as_str());
                        ui.add(
                            egui::TextEdit::singleline(&mut self.expected_checksum)
                                .desired_width(380.0),
                        );
                        ui.end_row();

                        ui.strong(dlg.props_actual_checksum.as_str());
                        ui.horizontal(|ui| {
                            egui::ComboBox::from_id_salt("props_hash_algo")
                                .width(78.0)
                                .selected_text(self.hash_algo.to_ascii_uppercase())
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut self.hash_algo, "md5".into(), "MD5");
                                    ui.selectable_value(
                                        &mut self.hash_algo,
                                        "sha1".into(),
                                        "SHA-1",
                                    );
                                    ui.selectable_value(
                                        &mut self.hash_algo,
                                        "sha256".into(),
                                        "SHA-256",
                                    );
                                });
                            if ui.small_button(dlg.btn_verify_checksum.as_str()).clicked() {
                                let exp = {
                                    let t = self.expected_checksum.trim();
                                    (!t.is_empty()).then(|| t.to_string())
                                };
                                client.send(MessageBody::VerifyTaskChecksum {
                                    task_id: self.task_id.clone(),
                                    expected_checksum: exp,
                                    algorithm: Some(self.hash_algo.clone()),
                                });
                            }
                        });
                        ui.end_row();

                        if let Some(actual) = &self.actual_checksum {
                            ui.strong(dlg.props_checksum_status.as_str());
                            ui.vertical(|ui| {
                                if let Some(st) = &self.checksum_status {
                                    let (label, color) = match st.as_str() {
                                        "verified" => (
                                            dlg.checksum_verified.as_str(),
                                            egui::Color32::from_rgb(74, 222, 128),
                                        ),
                                        "mismatch" => (
                                            dlg.checksum_mismatch.as_str(),
                                            egui::Color32::from_rgb(248, 113, 113),
                                        ),
                                        "computed" => (
                                            dlg.checksum_computed.as_str(),
                                            egui::Color32::from_rgb(125, 211, 252),
                                        ),
                                        other => (other, egui::Color32::from_rgb(250, 204, 21)),
                                    };
                                    ui.colored_label(color, label);
                                }
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(actual).small().monospace(),
                                    )
                                    .wrap(),
                                );
                            });
                            ui.end_row();
                        }

                        if let Some(pp) = &self.post_process_result {
                            ui.strong(dlg.props_post_process_result.as_str());
                            ui.label(pp);
                            ui.end_row();
                        }

                        ui.strong(com.save_path_label.as_str());
                        ui.label(&self.output_path);
                        ui.end_row();

                        ui.strong(tbl.col_category.as_str());
                        ui.label(translate_category(lang, &self.category));
                        ui.end_row();

                        ui.strong(tbl.col_status.as_str());
                        ui.label(translate_status(lang, &self.status));
                        ui.end_row();

                        ui.strong(tbl.col_size.as_str());
                        let size_text = match self.total_bytes {
                            Some(tot) => {
                                format!(
                                    "{} / {}",
                                    format_bytes(self.downloaded_bytes),
                                    format_bytes(tot)
                                )
                            }
                            None => format_bytes(self.downloaded_bytes),
                        };
                        ui.label(size_text);
                        ui.end_row();

                        ui.strong(tbl.col_added_at.as_str());
                        ui.label(format_timestamp(self.created_at));
                        ui.end_row();
                    });

                ui.add_space(10.0);
                ui.separator();
                ui.horizontal(|ui| {
                    if !self.status.starts_with("completed") {
                        if self.awaiting_address_refresh {
                            if ui.button(tbl.ctx_cancel_refresh.as_str()).clicked() {
                                client.send(MessageBody::CancelAddressRefresh {
                                    task_id: self.task_id.clone(),
                                });
                            }
                        } else if ui.button(tbl.ctx_refresh_address.as_str()).clicked() {
                            client.send(MessageBody::BeginAddressRefresh {
                                task_id: self.task_id.clone(),
                            });
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(com.btn_cancel.as_str()).clicked() {
                            self.open = false;
                        }
                        if ui.button(com.btn_ok.as_str()).clicked() {
                            let speed_limit = self
                                .speed_limit_kbps
                                .trim()
                                .parse::<u64>()
                                .ok()
                                .filter(|&k| k > 0)
                                .map(|k| k * 1024);
                            let parsed_headers = parse_header_lines(&self.headers_text);
                            client.send(MessageBody::UpdateTaskProperties {
                                task_id: self.task_id.clone(),
                                url: Some(self.url.trim().to_string()),
                                filename: Some(self.filename.trim().to_string()),
                                save_dir: None,
                                referer: Some(self.referer.trim().to_string()),
                                description: Some(self.description.trim().to_string()),
                                headers: (!parsed_headers.is_empty()).then_some(parsed_headers),
                                speed_limit_bps: Some(speed_limit),
                                expected_checksum: Some(self.expected_checksum.trim().to_string()),
                                force_sync_without_validator: None,
                                ignore_quota: None,
                            });
                            self.open = false;
                        }
                    });
                });
            });

        if !keep_open {
            self.open = false;
        }
    }
}

fn parse_header_lines(raw: &str) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    for line in raw.lines() {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim();
            let val = v.trim();
            if !key.is_empty() && !val.is_empty() {
                map.insert(key.to_string(), val.to_string());
            }
        }
    }
    map
}
