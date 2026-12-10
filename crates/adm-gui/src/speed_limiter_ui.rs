use adm_ipc::{AppSettings, MessageBody, TaskStatusDto};
use eframe::egui;

use crate::i18n::tr;
use crate::ipc_client::DaemonClient;

const DEFAULT_QUICK_LIMIT_KBPS: u64 = 1024;

pub struct SpeedLimiterUiState {
    pub global_kbps_input: String,
    pub task_limit_task_id: Option<String>,
    pub task_limit_kbps_input: String,
}

impl SpeedLimiterUiState {
    pub fn new(initial_kbps: u64) -> Self {
        Self {
            global_kbps_input: initial_kbps.to_string(),
            task_limit_task_id: None,
            task_limit_kbps_input: "0".to_string(),
        }
    }

    pub fn sync_from_settings(&mut self, settings: &AppSettings) {
        self.global_kbps_input = settings.global_speed_limit_kbps.to_string();
    }

    pub fn draw_toolbar_controls(
        &mut self,
        ui: &mut egui::Ui,
        lang: &str,
        settings: &mut AppSettings,
        client: &DaemonClient,
    ) {
        let s = tr(lang);
        let enabled = settings.speed_limiter_enabled;
        let toggle_label = if enabled {
            s.toolbar.btn_limiter_on.as_str()
        } else {
            s.toolbar.btn_limiter_off.as_str()
        };
        let mut toggle_btn = egui::Button::new(toggle_label);
        if enabled {
            toggle_btn = toggle_btn.fill(egui::Color32::from_rgb(217, 119, 6));
        }

        if ui.add(toggle_btn).clicked() {
            let next_enabled = !enabled;
            let mut kbps = self
                .global_kbps_input
                .trim()
                .parse::<u64>()
                .unwrap_or(settings.global_speed_limit_kbps);
            if next_enabled && kbps == 0 {
                kbps = DEFAULT_QUICK_LIMIT_KBPS;
                self.global_kbps_input = kbps.to_string();
            }
            settings.speed_limiter_enabled = next_enabled;
            settings.global_speed_limit_kbps = kbps;
            client.send(MessageBody::SetGlobalSpeedLimiter {
                enabled: next_enabled,
                limit_kbps: kbps,
            });
        }

        let edit_resp = ui.add(
            egui::TextEdit::singleline(&mut self.global_kbps_input)
                .desired_width(56.0)
                .hint_text("KB/s"),
        );
        ui.label("KB/s");

        let committed = (edit_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
            || ui.small_button(s.common.btn_apply.as_str()).clicked();
        if committed {
            let kbps = self.global_kbps_input.trim().parse::<u64>().unwrap_or(0);
            self.global_kbps_input = kbps.to_string();
            settings.global_speed_limit_kbps = kbps;
            client.send(MessageBody::SetGlobalSpeedLimiter {
                enabled: settings.speed_limiter_enabled,
                limit_kbps: kbps,
            });
        }
    }

    pub fn draw_task_limit_control(
        &mut self,
        ui: &mut egui::Ui,
        lang: &str,
        task: &TaskStatusDto,
        client: &DaemonClient,
    ) {
        if self.task_limit_task_id.as_deref() != Some(task.task_id.as_str()) {
            self.task_limit_task_id = Some(task.task_id.clone());
            self.task_limit_kbps_input = task
                .speed_limit_bps
                .map(|b| b / 1024)
                .unwrap_or(0)
                .to_string();
        }
        let s = tr(lang);
        ui.separator();
        ui.label(s.toolbar.task_limit_label.as_str());
        let edit_resp = ui.add(
            egui::TextEdit::singleline(&mut self.task_limit_kbps_input)
                .desired_width(52.0)
                .hint_text("0"),
        );
        ui.label("KB/s");
        let committed = (edit_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
            || ui.small_button(s.common.btn_apply.as_str()).clicked();
        if committed {
            let kbps = self.task_limit_kbps_input.trim().parse::<u64>().unwrap_or(0);
            self.task_limit_kbps_input = kbps.to_string();
            let rate_bps = (kbps > 0).then_some(kbps * 1024);
            client.send(MessageBody::SetTaskSpeedLimit {
                task_id: task.task_id.clone(),
                rate_bps,
            });
        }
    }
}
