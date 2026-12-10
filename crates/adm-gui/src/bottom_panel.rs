use adm_ipc::{ConflictPolicy, MessageBody, TaskStatusDto};
use eframe::egui;

use crate::i18n::{tr, translate_status};
use crate::ipc_client::DaemonClient;
use crate::speed_limiter_ui::SpeedLimiterUiState;
use crate::widgets::draw_segment_visualizer;

#[allow(clippy::too_many_arguments)]
pub fn show_bottom_panel(
    ctx: &egui::Context,
    lang: &str,
    selected: Option<&TaskStatusDto>,
    status_line: &str,
    proxy_text: &str,
    download_dir: &str,
    speed_limiter_ui: &mut SpeedLimiterUiState,
    client: &DaemonClient,
) {
    let s = tr(lang);
    let prog = &s.progress;
    let com = &s.common;
    egui::TopBottomPanel::bottom("segment_panel")
        .min_height(130.0)
        .show(ctx, |ui| {
            ui.add_space(4.0);
            if let Some(task) = selected {
                ui.horizontal(|ui| {
                    ui.strong(&task.filename);
                    ui.label(format!(
                        "| {}: {} | {}: {} | {}: {}",
                        prog.workers_label,
                        task.active_workers,
                        prog.splits_label,
                        task.total_splits,
                        com.save_path_label,
                        task.output_path
                    ));
                    speed_limiter_ui.draw_task_limit_control(ui, lang, task, client);
                });
                if task.status == "conflict" {
                    ui.horizontal(|ui| {
                        ui.colored_label(
                            egui::Color32::from_rgb(250, 204, 21),
                            translate_status(lang, &task.status),
                        );
                        for (label, policy) in [
                            (com.conflict_auto_rename.as_str(), ConflictPolicy::AutoRename),
                            (com.conflict_overwrite.as_str(), ConflictPolicy::Overwrite),
                            (com.conflict_skip.as_str(), ConflictPolicy::Skip),
                        ] {
                            if ui.small_button(label).clicked() {
                                client.send(MessageBody::ResolveConflict {
                                    task_id: task.task_id.clone(),
                                    policy,
                                });
                            }
                        }
                    });
                }
                if task.awaiting_address_refresh {
                    ui.horizontal(|ui| {
                        ui.colored_label(
                            egui::Color32::from_rgb(56, 189, 248),
                            s.table.ctx_refresh_address.as_str(),
                        );
                        if ui.small_button(s.table.ctx_cancel_refresh.as_str()).clicked() {
                            client.send(MessageBody::CancelAddressRefresh {
                                task_id: task.task_id.clone(),
                            });
                        }
                    });
                }
                if task.status.starts_with("failed:") {
                    ui.colored_label(
                        egui::Color32::from_rgb(248, 113, 113),
                        translate_status(lang, &task.status),
                    );
                }
                ui.add_space(4.0);
                draw_segment_visualizer(ui, lang, task.total_bytes, &task.segments);
            } else {
                ui.label(prog.select_task_hint.as_str());
            }
            ui.separator();
            ui.small(format!(
                "{} | {}: {} | {}: {}",
                status_line, prog.proxy_label, proxy_text, com.save_path_label, download_dir
            ));
        });
}
