use adm_ipc::{
    MessageBody, QueueCompletionAction, QueueDto, QueueScheduleDto, TaskStatusDto, MAIN_QUEUE_ID,
};
use eframe::egui;

use crate::i18n::{tr, Language};
use crate::ipc_client::{DaemonClient, PowerCountdownSnapshot};

pub struct QueueSchedulerUiState {
    pub open: bool,
    selected_queue_id: String,
    new_queue_name: String,
    edit_name: String,
    edit_max_concurrent: usize,
    edit_schedule: QueueScheduleDto,
    edit_action: QueueCompletionAction,
    loaded_queue_id: String,
}

impl Default for QueueSchedulerUiState {
    fn default() -> Self {
        Self {
            open: false,
            selected_queue_id: MAIN_QUEUE_ID.into(),
            new_queue_name: String::new(),
            edit_name: String::new(),
            edit_max_concurrent: 4,
            edit_schedule: QueueScheduleDto::default(),
            edit_action: QueueCompletionAction::None,
            loaded_queue_id: String::new(),
        }
    }
}

impl QueueSchedulerUiState {
    pub fn open_dialog(&mut self, queues: &[QueueDto]) {
        self.open = true;
        if let Some(q) = queues
            .iter()
            .find(|q| q.queue_id == self.selected_queue_id)
            .or_else(|| queues.first())
        {
            self.load_queue(q);
        }
    }

    fn load_queue(&mut self, q: &QueueDto) {
        self.selected_queue_id = q.queue_id.clone();
        self.loaded_queue_id = q.queue_id.clone();
        self.edit_name = q.name.clone();
        self.edit_max_concurrent = q.max_concurrent.max(1);
        self.edit_schedule = q.schedule.clone();
        self.edit_action = q.completion_action;
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        lang: Language,
        queues: &[QueueDto],
        tasks: &[TaskStatusDto],
        client: &DaemonClient,
    ) {
        if !self.open {
            return;
        }
        if self.loaded_queue_id != self.selected_queue_id {
            if let Some(q) = queues.iter().find(|q| q.queue_id == self.selected_queue_id) {
                self.load_queue(q);
            }
        }

        let s = tr(lang);
        let mut keep_open = true;

        egui::Window::new(s.sched_title)
            .open(&mut keep_open)
            .collapsible(false)
            .resizable(true)
            .default_width(660.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    // Left queue selector + create
                    ui.vertical(|ui| {
                        ui.set_width(185.0);
                        ui.strong(s.queues_heading);
                        egui::ScrollArea::vertical()
                            .id_salt("sched_q_list")
                            .max_height(210.0)
                            .show(ui, |ui| {
                                for q in queues {
                                    let sel = self.selected_queue_id == q.queue_id;
                                    let label = if q.queue_id == MAIN_QUEUE_ID {
                                        s.main_queue_name
                                    } else {
                                        q.name.as_str()
                                    };
                                    if ui.selectable_label(sel, label).clicked() {
                                        self.load_queue(q);
                                    }
                                }
                            });
                        ui.add_space(6.0);
                        ui.add(
                            egui::TextEdit::singleline(&mut self.new_queue_name)
                                .hint_text(s.sched_new_queue_hint)
                                .desired_width(175.0),
                        );
                        ui.horizontal(|ui| {
                            if ui.small_button(s.sched_btn_create).clicked()
                                && !self.new_queue_name.trim().is_empty()
                            {
                                client.send(MessageBody::CreateQueue {
                                    name: self.new_queue_name.trim().to_string(),
                                    max_concurrent: Some(2),
                                });
                                self.new_queue_name.clear();
                            }
                            let can_del = self.selected_queue_id != MAIN_QUEUE_ID;
                            if ui
                                .add_enabled(can_del, egui::Button::new(s.btn_delete).small())
                                .clicked()
                            {
                                client.send(MessageBody::DeleteQueue {
                                    queue_id: self.selected_queue_id.clone(),
                                });
                                self.selected_queue_id = MAIN_QUEUE_ID.into();
                                self.loaded_queue_id.clear();
                            }
                        });
                    });

                    ui.separator();

                    // Right queue configuration + schedule + task ordering
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(s.sched_queue_name);
                            ui.add_enabled(
                                self.selected_queue_id != MAIN_QUEUE_ID,
                                egui::TextEdit::singleline(&mut self.edit_name)
                                    .desired_width(180.0),
                            );
                            ui.label(s.opt_max_concurrent);
                            ui.add(egui::DragValue::new(&mut self.edit_max_concurrent).range(1..=16));
                        });
                        ui.add_space(6.0);

                        ui.horizontal(|ui| {
                            ui.checkbox(&mut self.edit_schedule.start_enabled, s.sched_start_at);
                            ui.add_enabled(
                                self.edit_schedule.start_enabled,
                                egui::TextEdit::singleline(&mut self.edit_schedule.start_time)
                                    .hint_text("23:00")
                                    .desired_width(64.0),
                            );
                            ui.checkbox(&mut self.edit_schedule.stop_enabled, s.sched_stop_at);
                            ui.add_enabled(
                                self.edit_schedule.stop_enabled,
                                egui::TextEdit::singleline(&mut self.edit_schedule.stop_time)
                                    .hint_text("06:00")
                                    .desired_width(64.0),
                            );
                        });

                        ui.horizontal(|ui| {
                            ui.checkbox(&mut self.edit_schedule.recurring, s.sched_weekly_repeat);
                            for (bit, label) in [
                                (0u8, "Mo"),
                                (1, "Tu"),
                                (2, "We"),
                                (3, "Th"),
                                (4, "Fr"),
                                (5, "Sa"),
                                (6, "Su"),
                            ] {
                                let mut on = (self.edit_schedule.days_mask & (1 << bit)) != 0;
                                if ui.checkbox(&mut on, label).changed() {
                                    if on {
                                        self.edit_schedule.days_mask |= 1 << bit;
                                    } else {
                                        self.edit_schedule.days_mask &= !(1 << bit);
                                    }
                                }
                            }
                        });

                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(s.prog_on_complete_label);
                            ui.radio_value(
                                &mut self.edit_action,
                                QueueCompletionAction::None,
                                s.prog_action_none,
                            );
                            ui.radio_value(
                                &mut self.edit_action,
                                QueueCompletionAction::ExitApp,
                                s.power_exit,
                            );
                            ui.radio_value(
                                &mut self.edit_action,
                                QueueCompletionAction::Sleep,
                                s.power_sleep,
                            );
                            ui.radio_value(
                                &mut self.edit_action,
                                QueueCompletionAction::Shutdown,
                                s.power_shutdown,
                            );
                        });

                        ui.add_space(6.0);
                        if ui.button(s.sched_btn_save).clicked() {
                            client.send(MessageBody::ConfigureQueue {
                                queue_id: self.selected_queue_id.clone(),
                                name: (self.selected_queue_id != MAIN_QUEUE_ID)
                                    .then(|| self.edit_name.trim().to_string()),
                                max_concurrent: Some(self.edit_max_concurrent.max(1)),
                                schedule: Some(self.edit_schedule.clone()),
                                completion_action: Some(self.edit_action),
                            });
                        }

                        ui.add_space(6.0);
                        ui.separator();
                        ui.strong(s.sched_order_heading);

                        let mut q_tasks: Vec<&TaskStatusDto> = tasks
                            .iter()
                            .filter(|t| t.queue_id == self.selected_queue_id)
                            .collect();
                        q_tasks.sort_by_key(|t| t.queue_order);
                        let ids: Vec<String> = q_tasks.iter().map(|t| t.task_id.clone()).collect();

                        let mut drag_swap: Option<(usize, usize)> = None;
                        egui::ScrollArea::vertical()
                            .id_salt("sched_task_order")
                            .max_height(130.0)
                            .show(ui, |ui| {
                                for (idx, t) in q_tasks.iter().enumerate() {
                                    let row_id = egui::Id::new(("sched_dnd", &self.selected_queue_id, idx));
                                    let row_resp = ui
                                        .horizontal(|ui| {
                                            ui.dnd_drag_source(row_id, idx, |ui| {
                                                ui.small("☰");
                                            });
                                            if ui.add_enabled(idx > 0, egui::Button::new("▲").small()).clicked() {
                                                let mut next = ids.clone();
                                                next.swap(idx, idx - 1);
                                                client.send(MessageBody::ReorderQueueTasks {
                                                    queue_id: self.selected_queue_id.clone(),
                                                    task_ids: next,
                                                });
                                            }
                                            if ui
                                                .add_enabled(idx + 1 < ids.len(), egui::Button::new("▼").small())
                                                .clicked()
                                            {
                                                let mut next = ids.clone();
                                                next.swap(idx, idx + 1);
                                                client.send(MessageBody::ReorderQueueTasks {
                                                    queue_id: self.selected_queue_id.clone(),
                                                    task_ids: next,
                                                });
                                            }
                                            ui.label(format!("{}. {}", idx + 1, t.filename));
                                        })
                                        .response;
                                    if let Some(src_idx) = row_resp.dnd_release_payload::<usize>() {
                                        if *src_idx != idx {
                                            drag_swap = Some((*src_idx, idx));
                                        }
                                    }
                                }
                            });
                        if let Some((from, to)) = drag_swap {
                            let mut next = ids.clone();
                            let moved = next.remove(from);
                            next.insert(to.min(next.len()), moved);
                            client.send(MessageBody::ReorderQueueTasks {
                                queue_id: self.selected_queue_id.clone(),
                                task_ids: next,
                            });
                        }
                    });
                });
            });

        if !keep_open {
            self.open = false;
        }
    }
}

pub fn show_power_countdown_modal(
    ctx: &egui::Context,
    lang: Language,
    countdown: Option<&PowerCountdownSnapshot>,
    client: &DaemonClient,
) {
    let Some(cd) = countdown else {
        return;
    };
    let s = tr(lang);
    let act_label = match cd.action {
        QueueCompletionAction::ExitApp => s.power_exit,
        QueueCompletionAction::Sleep => s.power_sleep,
        QueueCompletionAction::Shutdown => s.power_shutdown,
        QueueCompletionAction::None => return,
    };

    egui::Window::new(s.power_countdown_title)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.colored_label(
                egui::Color32::from_rgb(250, 204, 21),
                format!(
                    "{} [{}] ({}s)",
                    act_label, cd.source, cd.remaining_secs
                ),
            );
            ui.add_space(8.0);
            if ui.button(s.btn_cancel).clicked() {
                client.send(MessageBody::CancelPowerAction {
                    countdown_id: cd.countdown_id.clone(),
                });
            }
        });
}
