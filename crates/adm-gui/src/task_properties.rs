use adm_ipc::{MessageBody, TaskStatusDto};
use eframe::egui;

use crate::i18n::{tr, translate_category, translate_status, Language};
use crate::ipc_client::DaemonClient;
use crate::task_table::format_timestamp;
use crate::widgets::format_bytes;

#[derive(Default)]
pub struct TaskPropertiesDialogState {
    pub open: bool,
    pub task_id: String,
    pub url: String,
    pub filename: String,
    pub referer: String,
    pub description: String,
    pub speed_limit_kbps: String,
    pub output_path: String,
    pub category: String,
    pub queue_id: String,
    pub status: String,
    pub created_at: i64,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
}

impl TaskPropertiesDialogState {
    pub fn open_for(&mut self, task: &TaskStatusDto) {
        self.open = true;
        self.task_id = task.task_id.clone();
        self.url = task.url.clone();
        self.filename = task.filename.clone();
        self.referer = task.referer.clone().unwrap_or_default();
        self.description = task.description.clone().unwrap_or_default();
        self.speed_limit_kbps = task
            .speed_limit_bps
            .map(|b| (b / 1024).to_string())
            .unwrap_or_else(|| "0".into());
        self.output_path = task.output_path.clone();
        self.category = task.category.clone();
        self.queue_id = task.queue_id.clone();
        self.status = task.status.clone();
        self.created_at = task.created_at;
        self.downloaded_bytes = task.downloaded_bytes;
        self.total_bytes = task.total_bytes;
    }

    pub fn show(&mut self, ctx: &egui::Context, lang: Language, client: &DaemonClient) {
        if !self.open {
            return;
        }
        let s = tr(lang);
        let mut keep_open = true;

        egui::Window::new(s.props_title)
            .open(&mut keep_open)
            .collapsible(false)
            .resizable(false)
            .default_width(520.0)
            .show(ctx, |ui| {
                egui::Grid::new("task_props_grid")
                    .num_columns(2)
                    .spacing([10.0, 6.0])
                    .show(ui, |ui| {
                        ui.strong(s.field_url);
                        ui.add(egui::TextEdit::singleline(&mut self.url).desired_width(370.0));
                        ui.end_row();

                        ui.strong(s.offer_filename_label);
                        ui.add(egui::TextEdit::singleline(&mut self.filename).desired_width(370.0));
                        ui.end_row();

                        ui.strong(s.field_referer_opt);
                        ui.add(egui::TextEdit::singleline(&mut self.referer).desired_width(370.0));
                        ui.end_row();

                        ui.strong(s.props_description);
                        ui.add(
                            egui::TextEdit::singleline(&mut self.description).desired_width(370.0),
                        );
                        ui.end_row();

                        ui.strong(s.field_speed_limit);
                        ui.add(
                            egui::TextEdit::singleline(&mut self.speed_limit_kbps)
                                .desired_width(100.0),
                        );
                        ui.end_row();

                        ui.strong(s.save_path_label);
                        ui.label(&self.output_path);
                        ui.end_row();

                        ui.strong(s.col_category);
                        ui.label(translate_category(lang, &self.category));
                        ui.end_row();

                        ui.strong(s.col_status);
                        ui.label(translate_status(lang, &self.status));
                        ui.end_row();

                        ui.strong(s.col_size);
                        let size_text = match self.total_bytes {
                            Some(tot) => {
                                format!("{} / {}", format_bytes(self.downloaded_bytes), format_bytes(tot))
                            }
                            None => format_bytes(self.downloaded_bytes),
                        };
                        ui.label(size_text);
                        ui.end_row();

                        ui.strong(s.col_added_at);
                        ui.label(format_timestamp(self.created_at));
                        ui.end_row();
                    });

                ui.add_space(10.0);
                ui.separator();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(s.btn_cancel).clicked() {
                        self.open = false;
                    }
                    if ui.button(s.btn_ok).clicked() {
                        let speed_limit = self
                            .speed_limit_kbps
                            .trim()
                            .parse::<u64>()
                            .ok()
                            .filter(|&k| k > 0)
                            .map(|k| k * 1024);
                        client.send(MessageBody::UpdateTaskProperties {
                            task_id: self.task_id.clone(),
                            url: Some(self.url.trim().to_string()),
                            filename: Some(self.filename.trim().to_string()),
                            referer: Some(self.referer.trim().to_string()),
                            description: Some(self.description.trim().to_string()),
                            headers: None,
                            speed_limit_bps: Some(speed_limit),
                        });
                        self.open = false;
                    }
                });
            });

        if !keep_open {
            self.open = false;
        }
    }
}
