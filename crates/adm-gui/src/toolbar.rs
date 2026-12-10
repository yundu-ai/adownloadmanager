use adm_ipc::{AppSettings, MessageBody};
use eframe::egui;

use crate::i18n::{available_locales, display_name, resolve_code, tr};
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
    pub switched_language: Option<String>,
}

#[allow(clippy::too_many_arguments)]
pub fn show_toolbar(
    ctx: &egui::Context,
    lang: &str,
    selected_ids: &[String],
    total_speed: u64,
    settings: &mut AppSettings,
    speed_limiter_ui: &mut SpeedLimiterUiState,
    client: &DaemonClient,
) -> ToolbarEvents {
    let s = tr(lang);
    let tb = &s.toolbar;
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
            if ui.button(format!("+ {}", tb.btn_new_task)).clicked() {
                ev.open_add_url = true;
            }
            if ui.button(tb.btn_media_stream.as_str()).clicked() {
                ev.open_add_media = true;
            }
            if ui.button(tb.btn_batch_io.as_str()).clicked() {
                ev.open_batch_io = true;
            }
            if ui.button(tb.btn_grabber.as_str()).clicked() {
                ev.open_grabber = true;
            }
            ui.separator();

            let has_sel = !selected_ids.is_empty();
            if ui
                .add_enabled(has_sel, egui::Button::new(tb.btn_resume.as_str()))
                .clicked()
            {
                for id in selected_ids {
                    client.send(MessageBody::ResumeTask {
                        task_id: id.clone(),
                    });
                }
            }
            if ui
                .add_enabled(has_sel, egui::Button::new(tb.btn_stop.as_str()))
                .clicked()
            {
                for id in selected_ids {
                    client.send(MessageBody::CancelTask {
                        task_id: id.clone(),
                    });
                }
            }
            if ui.button(tb.btn_stop_all.as_str()).clicked() {
                client.send(MessageBody::PauseAllTasks);
            }
            ui.separator();

            if ui
                .add_enabled(has_sel, egui::Button::new(s.common.btn_delete.as_str()))
                .clicked()
            {
                ev.open_delete_confirm = Some(selected_ids.to_vec());
            }
            if ui.button(tb.btn_delete_all.as_str()).clicked() {
                client.send(MessageBody::DeleteAllTasks {
                    delete_files: false,
                });
                ev.clear_selection = true;
            }
            ui.separator();

            if ui.button(tb.btn_options.as_str()).clicked() {
                ev.open_options = true;
            }
            ui.separator();

            speed_limiter_ui.draw_toolbar_controls(ui, lang, settings, client);
            ui.separator();

            let current_code = resolve_code(lang);
            let mut picked_lang = current_code.clone();
            let locales = available_locales();
            egui::ComboBox::from_id_salt("toolbar_lang")
                .width(104.0)
                .selected_text(display_name(&picked_lang))
                .show_ui(ui, |ui| {
                    for loc in &locales {
                        ui.selectable_value(
                            &mut picked_lang,
                            loc.code.clone(),
                            loc.display_name.as_str(),
                        );
                    }
                });
            if picked_lang != current_code {
                ev.switched_language = Some(picked_lang);
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.colored_label(
                    egui::Color32::from_rgb(74, 222, 128),
                    format!("{}: {}/s", tb.total_speed, format_bytes(total_speed)),
                );
            });
        });
        ui.add_space(4.0);
    });

    ev
}
