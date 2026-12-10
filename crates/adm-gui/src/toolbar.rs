use adm_ipc::{AppSettings, MessageBody};
use eframe::egui;

use crate::i18n::{tr, Language};
use crate::ipc_client::DaemonClient;
use crate::speed_limiter_ui::SpeedLimiterUiState;
use crate::widgets::format_bytes;

pub struct ToolbarEvents {
    pub open_add_url: bool,
    pub open_add_media: bool,
    pub open_batch_io: bool,
    pub open_grabber: bool,
    pub open_options: bool,
    pub open_delete_confirm: Option<Vec<String>>,
    pub clear_selection: bool,
    pub switched_language: Option<Language>,
}

#[allow(clippy::too_many_arguments)]
pub fn show_toolbar(
    ctx: &egui::Context,
    lang: Language,
    selected_ids: &[String],
    total_speed: u64,
    settings: &mut AppSettings,
    speed_limiter_ui: &mut SpeedLimiterUiState,
    client: &DaemonClient,
) -> ToolbarEvents {
    let s = tr(lang);
    let mut ev = ToolbarEvents {
        open_add_url: false,
        open_add_media: false,
        open_batch_io: false,
        open_grabber: false,
        open_options: false,
        open_delete_confirm: None,
        clear_selection: false,
        switched_language: None,
    };

    egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.button(format!("+ {}", s.btn_new_task)).clicked() {
                ev.open_add_url = true;
            }
            if ui.button(s.btn_media_stream).clicked() {
                ev.open_add_media = true;
            }
            if ui.button(s.btn_batch_io).clicked() {
                ev.open_batch_io = true;
            }
            if ui.button(s.btn_grabber).clicked() {
                ev.open_grabber = true;
            }
            ui.separator();

            let has_sel = !selected_ids.is_empty();
            if ui.add_enabled(has_sel, egui::Button::new(s.btn_resume)).clicked() {
                for id in selected_ids {
                    client.send(MessageBody::ResumeTask {
                        task_id: id.clone(),
                    });
                }
            }
            if ui.add_enabled(has_sel, egui::Button::new(s.btn_stop)).clicked() {
                for id in selected_ids {
                    client.send(MessageBody::CancelTask {
                        task_id: id.clone(),
                    });
                }
            }
            if ui.button(s.btn_stop_all).clicked() {
                client.send(MessageBody::PauseAllTasks);
            }
            ui.separator();

            if ui.add_enabled(has_sel, egui::Button::new(s.btn_delete)).clicked() {
                ev.open_delete_confirm = Some(selected_ids.to_vec());
            }
            if ui.button(s.btn_delete_all).clicked() {
                client.send(MessageBody::DeleteAllTasks {
                    delete_files: false,
                });
                ev.clear_selection = true;
            }
            ui.separator();

            if ui.button(s.btn_options).clicked() {
                ev.open_options = true;
            }
            ui.separator();

            speed_limiter_ui.draw_toolbar_controls(ui, lang, settings, client);
            ui.separator();

            let mut picked_lang = lang;
            egui::ComboBox::from_id_salt("toolbar_lang")
                .width(92.0)
                .selected_text(picked_lang.display_name())
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut picked_lang, Language::ZhCn, "简体中文");
                    ui.selectable_value(&mut picked_lang, Language::En, "English");
                });
            if picked_lang != lang {
                ev.switched_language = Some(picked_lang);
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.colored_label(
                    egui::Color32::from_rgb(74, 222, 128),
                    format!("{}: {}/s", s.total_speed, format_bytes(total_speed)),
                );
            });
        });
        ui.add_space(4.0);
    });

    ev
}
