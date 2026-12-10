use adm_ipc::{is_active_task_status, MessageBody, TaskCompletionAction, TaskStatusDto};
use eframe::egui;
use std::collections::{HashMap, HashSet};

use crate::i18n::{tr, translate_status, Language};
use crate::ipc_client::DaemonClient;
use crate::task_table::{format_eta, task_progress_fraction};
use crate::widgets::{draw_segment_visualizer, format_bytes};

struct ProgressWindowDraft {
    limiter_enabled: bool,
    limit_kbps_text: String,
    synced_limit_bps: Option<u64>,
}

#[derive(Default)]
pub struct TaskProgressWindowsState {
    open_ids: Vec<String>,
    seen_active: HashSet<String>,
    drafts: HashMap<String, ProgressWindowDraft>,
}

impl TaskProgressWindowsState {
    pub fn open_task(&mut self, task_id: String) {
        if !self.open_ids.contains(&task_id) {
            self.open_ids.push(task_id);
        }
    }

    pub fn sync_auto_open(&mut self, tasks: &[TaskStatusDto], auto_open: bool) {
        let existing: HashSet<&str> = tasks.iter().map(|t| t.task_id.as_str()).collect();
        self.open_ids.retain(|id| existing.contains(id.as_str()));
        self.drafts.retain(|id, _| existing.contains(id.as_str()));
        self.seen_active.retain(|id| existing.contains(id.as_str()));

        for t in tasks {
            if is_active_task_status(&t.status) {
                if self.seen_active.insert(t.task_id.clone()) && auto_open {
                    self.open_task(t.task_id.clone());
                }
            }
        }
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        lang: Language,
        tasks: &[TaskStatusDto],
        client: &DaemonClient,
    ) {
        let s = tr(lang);
        let mut to_close: Vec<String> = Vec::new();
        let open_snapshot = self.open_ids.clone();

        for task_id in open_snapshot {
            let Some(task) = tasks.iter().find(|t| t.task_id == task_id) else {
                to_close.push(task_id);
                continue;
            };

            let draft = self
                .drafts
                .entry(task_id.clone())
                .or_insert_with(|| ProgressWindowDraft {
                    limiter_enabled: task.speed_limit_bps.is_some(),
                    limit_kbps_text: task
                        .speed_limit_bps
                        .map(|b| (b / 1024).to_string())
                        .unwrap_or_else(|| "500".into()),
                    synced_limit_bps: task.speed_limit_bps,
                });
            if draft.synced_limit_bps != task.speed_limit_bps {
                draft.synced_limit_bps = task.speed_limit_bps;
                draft.limiter_enabled = task.speed_limit_bps.is_some();
                if let Some(bps) = task.speed_limit_bps {
                    draft.limit_kbps_text = (bps / 1024).to_string();
                }
            }

            let frac = task_progress_fraction(task);
            let pct = (frac * 100.0) as u32;
            let title = format!("{pct}% — {}", task.filename);
            let viewport_id = egui::ViewportId::from_hash_of(("adm_progress_vp", &task.task_id));
            let builder = egui::ViewportBuilder::default()
                .with_title(title)
                .with_inner_size([600.0, 440.0])
                .with_min_inner_size([480.0, 360.0]);

            let mut close_this = false;

            ctx.show_viewport_immediate(viewport_id, builder, |vp_ctx, _class| {
                if vp_ctx.input(|i| i.viewport().close_requested()) {
                    close_this = true;
                }

                egui::CentralPanel::default().show(vp_ctx, |ui| {
                    ui.strong(&task.filename);
                    ui.add(
                        egui::Label::new(egui::RichText::new(&task.url).small().monospace())
                            .truncate(),
                    );
                    ui.add_space(6.0);

                    // Status & primary metrics
                    let size_text = match task.total_bytes {
                        Some(tot) => format!(
                            "{} / {}",
                            format_bytes(task.downloaded_bytes),
                            format_bytes(tot)
                        ),
                        None => format_bytes(task.downloaded_bytes),
                    };
                    let eta_text = format_eta(task.downloaded_bytes, task.total_bytes, task.speed_bps);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(format!("{}: {}", s.col_status, translate_status(lang, &task.status)));
                        ui.separator();
                        ui.label(format!("{}: {size_text}", s.col_size));
                        ui.separator();
                        ui.label(format!("{}/s", format_bytes(task.speed_bps)));
                        ui.separator();
                        ui.label(format!("{}: {eta_text}", s.col_eta));
                    });
                    ui.add_space(4.0);
                    ui.add(egui::ProgressBar::new(frac).show_percentage());
                    ui.add_space(6.0);

                    // Segment visualizer bar
                    draw_segment_visualizer(ui, lang, task.total_bytes, &task.segments);
                    ui.add_space(6.0);
                    ui.separator();

                    // Per-task Speed Limiter inline controls
                    ui.horizontal(|ui| {
                        let prev_en = draft.limiter_enabled;
                        ui.checkbox(&mut draft.limiter_enabled, s.prog_enable_limit);
                        ui.add_enabled(
                            draft.limiter_enabled,
                            egui::TextEdit::singleline(&mut draft.limit_kbps_text)
                                .desired_width(72.0),
                        );
                        ui.label("KB/s");
                        let apply_clicked = ui.small_button(s.btn_apply).clicked();
                        if apply_clicked || (draft.limiter_enabled != prev_en) {
                            let next_bps = if draft.limiter_enabled {
                                draft
                                    .limit_kbps_text
                                    .trim()
                                    .parse::<u64>()
                                    .ok()
                                    .filter(|&k| k > 0)
                                    .map(|k| k * 1024)
                            } else {
                                None
                            };
                            draft.synced_limit_bps = next_bps;
                            client.send(MessageBody::SetTaskSpeedLimit {
                                task_id: task.task_id.clone(),
                                rate_bps: next_bps,
                            });
                        }
                    });

                    // Post-completion action selector
                    ui.horizontal_wrapped(|ui| {
                        ui.label(s.prog_on_complete_label);
                        let mut act = task.completion_action;
                        let changed = ui
                            .radio_value(&mut act, TaskCompletionAction::None, s.prog_action_none)
                            .changed()
                            || ui
                                .radio_value(
                                    &mut act,
                                    TaskCompletionAction::OpenFile,
                                    s.prog_action_open_file,
                                )
                                .changed()
                            || ui
                                .radio_value(
                                    &mut act,
                                    TaskCompletionAction::RevealInFolder,
                                    s.prog_action_open_folder,
                                )
                                .changed()
                            || ui
                                .radio_value(&mut act, TaskCompletionAction::ExitApp, s.power_exit)
                                .changed()
                            || ui
                                .radio_value(&mut act, TaskCompletionAction::Sleep, s.power_sleep)
                                .changed()
                            || ui
                                .radio_value(
                                    &mut act,
                                    TaskCompletionAction::Shutdown,
                                    s.power_shutdown,
                                )
                                .changed();
                        if changed {
                            client.send(MessageBody::SetTaskCompletionAction {
                                task_id: task.task_id.clone(),
                                action: act,
                            });
                        }
                    });

                    ui.add_space(4.0);
                    ui.separator();
                    ui.strong(s.prog_connections_heading);
                    ui.add_space(2.0);

                    // Per-connection live table
                    egui::ScrollArea::vertical()
                        .id_salt(("prog_conns_scroll", &task.task_id))
                        .max_height(150.0)
                        .show(ui, |ui| {
                            egui::Grid::new(("prog_conns_grid", &task.task_id))
                                .striped(true)
                                .num_columns(5)
                                .spacing([12.0, 4.0])
                                .show(ui, |ui| {
                                    ui.strong("#");
                                    ui.strong(s.col_status);
                                    ui.strong(s.prog_col_downloaded);
                                    ui.strong(s.prog_col_speed);
                                    ui.strong(s.prog_col_range);
                                    ui.end_row();

                                    for seg in &task.segments {
                                        let detail = if seg.detail_state.is_empty() {
                                            seg.state.as_str()
                                        } else {
                                            seg.detail_state.as_str()
                                        };
                                        let dl = if seg.downloaded_bytes > 0 {
                                            seg.downloaded_bytes
                                        } else {
                                            seg.current.saturating_sub(seg.start)
                                        };
                                        ui.monospace(format!("#{}", seg.id));
                                        ui.label(translate_conn_state(lang, detail));
                                        ui.label(format_bytes(dl));
                                        ui.label(format!("{}/s", format_bytes(seg.speed_bps)));
                                        ui.monospace(format!("{}..{}", seg.start, seg.end));
                                        ui.end_row();
                                    }
                                });
                        });

                    ui.add_space(6.0);
                    ui.separator();
                    ui.horizontal(|ui| {
                        if is_active_task_status(&task.status) {
                            if ui.button(s.btn_stop).clicked() {
                                client.send(MessageBody::CancelTask {
                                    task_id: task.task_id.clone(),
                                });
                            }
                        } else if !task.status.starts_with("completed") {
                            if ui.button(s.btn_resume).clicked() {
                                client.send(MessageBody::ResumeTask {
                                    task_id: task.task_id.clone(),
                                });
                            }
                        } else {
                            if ui.button(s.ctx_open_file).clicked() {
                                client.send(MessageBody::OpenTaskFile {
                                    task_id: task.task_id.clone(),
                                });
                            }
                            if ui.button(s.ctx_open_folder).clicked() {
                                client.send(MessageBody::RevealTaskInFolder {
                                    task_id: task.task_id.clone(),
                                });
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button(s.btn_close).clicked() {
                                close_this = true;
                            }
                        });
                    });
                });
            });

            if close_this {
                to_close.push(task_id);
            }
        }

        if !to_close.is_empty() {
            self.open_ids.retain(|id| !to_close.contains(id));
        }
    }
}

fn translate_conn_state(lang: Language, state: &str) -> &'static str {
    let s = tr(lang);
    match state {
        "connecting" => s.conn_connecting,
        "receiving" | "active" => s.conn_receiving,
        "completed" => s.conn_completed,
        _ => s.conn_pending,
    }
}
