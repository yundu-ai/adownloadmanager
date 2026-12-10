pub mod query;

use adm_ipc::{CategoryRule, MessageBody, QueueDto, TaskStatusDto, MAIN_QUEUE_ID};
use eframe::egui;
use std::collections::HashSet;

use crate::i18n::{tr, translate_category, translate_status};
use crate::ipc_client::DaemonClient;
use crate::sidebar::SidebarFilter;
use crate::widgets::format_bytes;

pub use query::{
    filter_and_sort_tasks, format_eta, format_timestamp, task_progress_fraction, SortColumn,
    SortDir,
};

pub enum TableAction {
    OpenProperties(TaskStatusDto),
    OpenProgressWindow(String),
}

pub struct TaskTableState {
    pub search_query: String,
    pub sort_col: SortColumn,
    pub sort_dir: SortDir,
    pub selected_ids: HashSet<String>,
    pub primary_selected: Option<String>,
    pub pending_delete_ids: Vec<String>,
    pub delete_local_files: bool,
}

impl Default for TaskTableState {
    fn default() -> Self {
        Self {
            search_query: String::new(),
            sort_col: SortColumn::AddedAt,
            sort_dir: SortDir::Desc,
            selected_ids: HashSet::new(),
            primary_selected: None,
            pending_delete_ids: Vec::new(),
            delete_local_files: false,
        }
    }
}

impl TaskTableState {
    pub fn selected_list(&self) -> Vec<String> {
        if !self.selected_ids.is_empty() {
            return self.selected_ids.iter().cloned().collect();
        }
        self.primary_selected.iter().cloned().collect()
    }

    pub fn clear_selection(&mut self) {
        self.selected_ids.clear();
        self.primary_selected = None;
    }

    pub fn open_delete_confirm(&mut self, ids: Vec<String>) {
        if !ids.is_empty() {
            self.pending_delete_ids = ids;
            self.delete_local_files = false;
        }
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        lang: &str,
        tasks_all: &[TaskStatusDto],
        categories_all: &[CategoryRule],
        queues_all: &[QueueDto],
        filter: &SidebarFilter,
        client: &DaemonClient,
    ) -> Option<TableAction> {
        let s = tr(lang);
        let tbl = &s.table;
        let mut action: Option<TableAction> = None;

        let existing_ids: HashSet<&str> = tasks_all.iter().map(|t| t.task_id.as_str()).collect();
        self.selected_ids
            .retain(|id| existing_ids.contains(id.as_str()));
        if self
            .primary_selected
            .as_deref()
            .is_some_and(|id| !existing_ids.contains(id))
        {
            self.primary_selected = self.selected_ids.iter().next().cloned();
        }

        ui.horizontal(|ui| {
            ui.label(tbl.search_label.as_str());
            ui.add(
                egui::TextEdit::singleline(&mut self.search_query)
                    .hint_text(tbl.search_hint.as_str())
                    .desired_width(260.0),
            );
            if !self.search_query.is_empty() && ui.small_button("×").clicked() {
                self.search_query.clear();
            }
            if !self.selected_ids.is_empty() {
                ui.separator();
                ui.small(format!(
                    "{}: {}",
                    tbl.selected_count_label,
                    self.selected_ids.len()
                ));
            }
        });
        ui.separator();

        let visible = filter_and_sort_tasks(
            tasks_all,
            filter,
            &self.search_query,
            self.sort_col,
            self.sort_dir,
        );

        if visible.is_empty() {
            ui.centered_and_justified(|ui| {
                ui.label(tbl.empty_list_hint.as_str());
            });
            self.show_delete_confirm_modal(ctx, lang, client);
            return None;
        }

        let visible_ids: Vec<String> = visible.iter().map(|t| t.task_id.clone()).collect();

        egui::ScrollArea::both().show(ui, |ui| {
            egui::Grid::new("tasks_grid")
                .striped(true)
                .num_columns(8)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    self.sort_header(ui, tbl.col_file.as_str(), SortColumn::Filename);
                    self.sort_header(ui, tbl.col_category.as_str(), SortColumn::Category);
                    self.sort_header(ui, tbl.col_size.as_str(), SortColumn::Size);
                    self.sort_header(ui, tbl.col_progress.as_str(), SortColumn::Progress);
                    self.sort_header(ui, tbl.col_speed_splits.as_str(), SortColumn::Speed);
                    self.sort_header(ui, tbl.col_eta.as_str(), SortColumn::Eta);
                    self.sort_header(ui, tbl.col_added_at.as_str(), SortColumn::AddedAt);
                    self.sort_header(ui, tbl.col_status.as_str(), SortColumn::Status);
                    ui.end_row();

                    for (row_idx, t) in visible.iter().enumerate() {
                        let is_sel = self.selected_ids.contains(&t.task_id)
                            || self.primary_selected.as_deref() == Some(t.task_id.as_str());
                        let resp = ui.selectable_label(is_sel, &t.filename);

                        if resp.clicked() {
                            self.handle_row_click(ctx, &visible_ids, row_idx, &t.task_id);
                        }
                        if resp.double_clicked() {
                            action = Some(TableAction::OpenProgressWindow(t.task_id.clone()));
                        }

                        resp.context_menu(|ui| {
                            if let Some(a) = self.draw_context_menu(
                                ui,
                                ctx,
                                lang,
                                t,
                                categories_all,
                                queues_all,
                                client,
                            ) {
                                action = Some(a);
                            }
                        });

                        ui.label(translate_category(lang, &t.category));
                        let size_str = match t.total_bytes {
                            Some(tot)
                                if t.task_kind == "media"
                                    && !t.status.starts_with("completed") =>
                            {
                                format!(
                                    "{} / ~{}",
                                    format_bytes(t.downloaded_bytes),
                                    format_bytes(tot)
                                )
                            }
                            Some(tot) => format!(
                                "{} / {}",
                                format_bytes(t.downloaded_bytes),
                                format_bytes(tot)
                            ),
                            None => format_bytes(t.downloaded_bytes),
                        };
                        ui.label(size_str);
                        ui.add(
                            egui::ProgressBar::new(task_progress_fraction(t))
                                .desired_width(130.0)
                                .show_percentage(),
                        );
                        ui.label(format!(
                            "{}/s | {} / {}",
                            format_bytes(t.speed_bps),
                            t.active_workers,
                            t.total_splits
                        ));
                        ui.label(format_eta(t.downloaded_bytes, t.total_bytes, t.speed_bps));
                        ui.label(format_timestamp(t.created_at));
                        let status_label = translate_status(lang, &t.status);
                        if t.status == "queued" {
                            ui.colored_label(
                                egui::Color32::from_rgb(250, 204, 21),
                                status_label,
                            );
                        } else {
                            ui.label(status_label);
                        }
                        ui.end_row();
                    }
                });
        });

        self.show_delete_confirm_modal(ctx, lang, client);
        action
    }

    fn handle_row_click(
        &mut self,
        ctx: &egui::Context,
        visible_ids: &[String],
        row_idx: usize,
        task_id: &str,
    ) {
        let modifiers = ctx.input(|i| i.modifiers);
        if modifiers.command || modifiers.ctrl {
            if !self.selected_ids.remove(task_id) {
                self.selected_ids.insert(task_id.to_string());
            }
            self.primary_selected = Some(task_id.to_string());
        } else if modifiers.shift {
            if let Some(anchor) = self.primary_selected.as_deref() {
                if let Some(a_idx) = visible_ids.iter().position(|id| id == anchor) {
                    let (lo, hi) = if a_idx <= row_idx {
                        (a_idx, row_idx)
                    } else {
                        (row_idx, a_idx)
                    };
                    for id in &visible_ids[lo..=hi] {
                        self.selected_ids.insert(id.clone());
                    }
                }
            } else {
                self.selected_ids.insert(task_id.to_string());
                self.primary_selected = Some(task_id.to_string());
            }
        } else {
            self.selected_ids.clear();
            self.selected_ids.insert(task_id.to_string());
            self.primary_selected = Some(task_id.to_string());
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_context_menu(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        lang: &str,
        t: &TaskStatusDto,
        categories_all: &[CategoryRule],
        queues_all: &[QueueDto],
        client: &DaemonClient,
    ) -> Option<TableAction> {
        let s = tr(lang);
        let tbl = &s.table;
        if !self.selected_ids.contains(&t.task_id) {
            self.selected_ids.clear();
            self.selected_ids.insert(t.task_id.clone());
            self.primary_selected = Some(t.task_id.clone());
        }
        let batch_ids = self.selected_list();
        let mut action = None;

        if ui.button(tbl.ctx_progress_window.as_str()).clicked() {
            action = Some(TableAction::OpenProgressWindow(t.task_id.clone()));
            ui.close_menu();
        }
        if ui.button(tbl.ctx_open_file.as_str()).clicked() {
            client.send(MessageBody::OpenTaskFile {
                task_id: t.task_id.clone(),
            });
            ui.close_menu();
        }
        if ui.button(tbl.ctx_open_folder.as_str()).clicked() {
            client.send(MessageBody::RevealTaskInFolder {
                task_id: t.task_id.clone(),
            });
            ui.close_menu();
        }
        if ui.button(tbl.ctx_copy_url.as_str()).clicked() {
            ctx.copy_text(t.url.clone());
            ui.close_menu();
        }
        ui.separator();
        if ui.button(tbl.ctx_properties.as_str()).clicked() {
            action = Some(TableAction::OpenProperties(t.clone()));
            ui.close_menu();
        }
        if !t.status.starts_with("completed") {
            if t.awaiting_address_refresh {
                if ui.button(tbl.ctx_cancel_refresh.as_str()).clicked() {
                    client.send(MessageBody::CancelAddressRefresh {
                        task_id: t.task_id.clone(),
                    });
                    ui.close_menu();
                }
            } else if ui.button(tbl.ctx_refresh_address.as_str()).clicked() {
                client.send(MessageBody::BeginAddressRefresh {
                    task_id: t.task_id.clone(),
                });
                ui.close_menu();
            }
        }
        if ui.button(tbl.ctx_redownload.as_str()).clicked() {
            for id in &batch_ids {
                client.send(MessageBody::RedownloadTask {
                    task_id: id.clone(),
                });
            }
            ui.close_menu();
        }
        ui.menu_button(tbl.ctx_move_category.as_str(), |ui| {
            for cat in categories_all {
                if ui.button(translate_category(lang, &cat.name)).clicked() {
                    for id in &batch_ids {
                        client.send(MessageBody::MoveTask {
                            task_id: id.clone(),
                            category: Some(cat.name.clone()),
                            queue_id: None,
                        });
                    }
                    ui.close_menu();
                }
            }
        });
        ui.menu_button(tbl.ctx_move_queue.as_str(), |ui| {
            for q in queues_all {
                let q_label = if q.queue_id == MAIN_QUEUE_ID {
                    s.sidebar.main_queue_name.clone()
                } else {
                    q.name.clone()
                };
                if ui.button(q_label).clicked() {
                    for id in &batch_ids {
                        client.send(MessageBody::MoveTask {
                            task_id: id.clone(),
                            category: None,
                            queue_id: Some(q.queue_id.clone()),
                        });
                    }
                    ui.close_menu();
                }
            }
        });
        ui.separator();
        if ui.button(tbl.ctx_delete.as_str()).clicked() {
            self.open_delete_confirm(batch_ids);
            ui.close_menu();
        }
        action
    }

    fn sort_header(&mut self, ui: &mut egui::Ui, label: &str, col: SortColumn) {
        let arrow = if self.sort_col == col {
            match self.sort_dir {
                SortDir::Asc => " ▲",
                SortDir::Desc => " ▼",
            }
        } else {
            ""
        };
        if ui
            .add(
                egui::Button::new(egui::RichText::new(format!("{label}{arrow}")).strong())
                    .frame(false),
            )
            .clicked()
        {
            if self.sort_col == col {
                self.sort_dir = match self.sort_dir {
                    SortDir::Asc => SortDir::Desc,
                    SortDir::Desc => SortDir::Asc,
                };
            } else {
                self.sort_col = col;
                self.sort_dir = SortDir::Asc;
            }
        }
    }

    fn show_delete_confirm_modal(
        &mut self,
        ctx: &egui::Context,
        lang: &str,
        client: &DaemonClient,
    ) {
        if self.pending_delete_ids.is_empty() {
            return;
        }
        let s = tr(lang);
        let tbl = &s.table;
        let com = &s.common;
        let mut keep_open = true;
        let count = self.pending_delete_ids.len();

        egui::Window::new(tbl.dlg_delete_title.as_str())
            .open(&mut keep_open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.label(format!("{} ({count})", tbl.dlg_delete_prompt));
                ui.add_space(6.0);
                ui.checkbox(&mut self.delete_local_files, tbl.dlg_delete_with_file.as_str());
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button(com.btn_ok.as_str()).clicked() {
                        let delete_file = self.delete_local_files;
                        for id in self.pending_delete_ids.drain(..) {
                            self.selected_ids.remove(&id);
                            if self.primary_selected.as_deref() == Some(id.as_str()) {
                                self.primary_selected = None;
                            }
                            client.send(MessageBody::DeleteTask {
                                task_id: id,
                                delete_file,
                            });
                        }
                    }
                    if ui.button(com.btn_cancel.as_str()).clicked() {
                        self.pending_delete_ids.clear();
                    }
                });
            });

        if !keep_open {
            self.pending_delete_ids.clear();
        }
    }
}
