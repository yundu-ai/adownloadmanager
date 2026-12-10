use adm_ipc::{
    expand_batch_pattern, parse_import_file, BatchDownloadItem, BatchTransferEntry, CategoryRule,
    MessageBody, QueueDto, DEFAULT_MAX_BATCH_ITEMS, MAIN_QUEUE_ID,
};
use eframe::egui;
use std::collections::HashMap;
use std::path::PathBuf;

use crate::i18n::{tr, translate_category};
use crate::ipc_client::DaemonClient;
use crate::picker::{pick_open_batch_file, pick_save_batch_file};

#[derive(Clone, Copy, PartialEq, Eq)]
enum BatchTab {
    Pattern,
    Import,
    Export,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ExportScope {
    Selected,
    Queue,
    All,
}

pub struct BatchDialogState {
    pub open: bool,
    tab: BatchTab,
    pattern_url: String,
    pattern_referer: String,
    target_category: String,
    target_queue_id: String,
    import_raw: String,
    import_entries: Vec<(bool, BatchTransferEntry)>,
    import_error: Option<String>,
    export_scope: ExportScope,
    export_format: String,
    export_queue_id: String,
    pending_export_path: Option<PathBuf>,
    seen_export_version: u64,
    feedback: Option<String>,
}

impl Default for BatchDialogState {
    fn default() -> Self {
        Self {
            open: false,
            tab: BatchTab::Pattern,
            pattern_url: "https://example.com/file_[001-010].zip".into(),
            pattern_referer: String::new(),
            target_category: String::new(),
            target_queue_id: MAIN_QUEUE_ID.into(),
            import_raw: String::new(),
            import_entries: Vec::new(),
            import_error: None,
            export_scope: ExportScope::All,
            export_format: "ef2".into(),
            export_queue_id: MAIN_QUEUE_ID.into(),
            pending_export_path: None,
            seen_export_version: 0,
            feedback: None,
        }
    }
}

impl BatchDialogState {
    pub fn sync_export(&mut self, version: u64, exported: Option<&(String, String, usize)>) {
        if version == self.seen_export_version {
            return;
        }
        self.seen_export_version = version;
        if let (Some(dest), Some((fmt, content, count))) =
            (self.pending_export_path.take(), exported)
        {
            match std::fs::write(&dest, content) {
                Ok(()) => {
                    self.feedback = Some(format!(
                        "Exported {count} tasks ({fmt}) -> {}",
                        dest.display()
                    ));
                }
                Err(e) => {
                    self.feedback = Some(format!("Save failed: {e}"));
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        lang: &str,
        categories: &[CategoryRule],
        queues: &[QueueDto],
        selected_task_ids: &[String],
        client: &DaemonClient,
    ) {
        if !self.open {
            return;
        }
        let s = tr(lang);
        let b = &s.batch;
        let mut keep_open = true;

        egui::Window::new(b.title.as_str())
            .open(&mut keep_open)
            .collapsible(false)
            .resizable(true)
            .default_width(600.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.tab, BatchTab::Pattern, b.tab_pattern.as_str());
                    ui.selectable_value(&mut self.tab, BatchTab::Import, b.tab_import.as_str());
                    ui.selectable_value(&mut self.tab, BatchTab::Export, b.tab_export.as_str());
                });
                ui.separator();
                ui.add_space(6.0);

                match self.tab {
                    BatchTab::Pattern => {
                        self.show_pattern_tab(ui, lang, categories, queues, client);
                    }
                    BatchTab::Import => {
                        self.show_import_tab(ui, lang, categories, queues, client);
                    }
                    BatchTab::Export => {
                        self.show_export_tab(ui, lang, queues, selected_task_ids, client);
                    }
                }

                if let Some(fb) = &self.feedback {
                    ui.add_space(6.0);
                    ui.colored_label(egui::Color32::from_rgb(74, 222, 128), fb);
                }
            });

        if !keep_open {
            self.open = false;
        }
    }

    fn show_pattern_tab(
        &mut self,
        ui: &mut egui::Ui,
        lang: &str,
        categories: &[CategoryRule],
        queues: &[QueueDto],
        client: &DaemonClient,
    ) {
        let s = tr(lang);
        let b = &s.batch;
        ui.label(b.pattern_hint.as_str());
        ui.add(egui::TextEdit::singleline(&mut self.pattern_url).desired_width(540.0));
        ui.label(s.dialogs.field_referer_opt.as_str());
        ui.add(egui::TextEdit::singleline(&mut self.pattern_referer).desired_width(540.0));
        ui.add_space(4.0);
        self.draw_target_pickers(ui, lang, categories, queues, "pat");
        ui.add_space(6.0);

        match expand_batch_pattern(&self.pattern_url, DEFAULT_MAX_BATCH_ITEMS) {
            Ok(urls) => {
                ui.strong(format!("{} ({})", b.preview_heading, urls.len()));
                egui::ScrollArea::vertical()
                    .id_salt("batch_pat_preview")
                    .max_height(150.0)
                    .show(ui, |ui| {
                        for u in urls.iter().take(100) {
                            ui.monospace(u);
                        }
                        if urls.len() > 100 {
                            ui.small(format!("... +{} more", urls.len() - 100));
                        }
                    });
                ui.add_space(8.0);
                if ui.button(b.btn_enqueue.as_str()).clicked() && !urls.is_empty() {
                    let ref_opt = {
                        let t = self.pattern_referer.trim();
                        (!t.is_empty()).then(|| t.to_string())
                    };
                    let items: Vec<BatchDownloadItem> = urls
                        .into_iter()
                        .map(|url| BatchDownloadItem {
                            url,
                            filename: None,
                            referer: ref_opt.clone(),
                            cookies: None,
                            user_agent: None,
                            username: None,
                            password: None,
                            description: None,
                            headers: HashMap::new(),
                        })
                        .collect();
                    let count = items.len();
                    client.send(MessageBody::BatchDownloadFiles {
                        items,
                        queue_id: Some(self.target_queue_id.clone()),
                        category: (!self.target_category.is_empty())
                            .then(|| self.target_category.clone()),
                    });
                    self.feedback = Some(format!("Submitted {count} tasks."));
                }
            }
            Err(err) => {
                ui.colored_label(egui::Color32::from_rgb(248, 113, 113), err);
            }
        }
    }

    fn show_import_tab(
        &mut self,
        ui: &mut egui::Ui,
        lang: &str,
        categories: &[CategoryRule],
        queues: &[QueueDto],
        client: &DaemonClient,
    ) {
        let s = tr(lang);
        let b = &s.batch;
        ui.horizontal(|ui| {
            if ui.button(b.btn_pick_file.as_str()).clicked() {
                if let Some(path) = pick_open_batch_file() {
                    match std::fs::read_to_string(&path) {
                        Ok(content) => {
                            self.import_raw = content;
                            let hint = path.file_name().and_then(|n| n.to_str());
                            self.parse_import_buffer(hint);
                        }
                        Err(e) => self.import_error = Some(e.to_string()),
                    }
                }
            }
            if ui.button(b.btn_parse.as_str()).clicked() {
                self.parse_import_buffer(None);
            }
        });
        ui.add(
            egui::TextEdit::multiline(&mut self.import_raw)
                .desired_width(540.0)
                .desired_rows(4)
                .hint_text("Paste .txt URLs or .ef2 blocks..."),
        );
        if let Some(err) = &self.import_error {
            ui.colored_label(egui::Color32::from_rgb(248, 113, 113), err);
        }
        if !self.import_entries.is_empty() {
            ui.add_space(4.0);
            self.draw_target_pickers(ui, lang, categories, queues, "imp");
            egui::ScrollArea::vertical()
                .id_salt("batch_imp_preview")
                .max_height(140.0)
                .show(ui, |ui| {
                    for (checked, entry) in &mut self.import_entries {
                        ui.checkbox(checked, &entry.url);
                    }
                });
            let chosen_count = self.import_entries.iter().filter(|(c, _)| *c).count();
            if ui
                .add_enabled(
                    chosen_count > 0,
                    egui::Button::new(format!("{} ({chosen_count})", b.btn_import_selected)),
                )
                .clicked()
            {
                let items: Vec<BatchDownloadItem> = self
                    .import_entries
                    .iter()
                    .filter(|(c, _)| *c)
                    .map(|(_, e)| BatchDownloadItem {
                        url: e.url.clone(),
                        filename: e.filename.clone(),
                        referer: e.referer.clone(),
                        cookies: e.cookies.clone(),
                        user_agent: e.user_agent.clone(),
                        username: e.username.clone(),
                        password: e.password.clone(),
                        description: e.description.clone(),
                        headers: e.headers.clone(),
                    })
                    .collect();
                client.send(MessageBody::BatchDownloadFiles {
                    items,
                    queue_id: Some(self.target_queue_id.clone()),
                    category: (!self.target_category.is_empty())
                        .then(|| self.target_category.clone()),
                });
                self.feedback = Some(format!("Imported {chosen_count} tasks."));
            }
        }
    }

    fn show_export_tab(
        &mut self,
        ui: &mut egui::Ui,
        lang: &str,
        queues: &[QueueDto],
        selected_task_ids: &[String],
        client: &DaemonClient,
    ) {
        let s = tr(lang);
        let b = &s.batch;
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.export_scope, ExportScope::All, b.scope_all.as_str());
            ui.radio_value(
                &mut self.export_scope,
                ExportScope::Selected,
                format!("{} ({})", b.scope_selected, selected_task_ids.len()),
            );
            ui.radio_value(
                &mut self.export_scope,
                ExportScope::Queue,
                b.scope_queue.as_str(),
            );
        });
        if self.export_scope == ExportScope::Queue {
            egui::ComboBox::from_id_salt("batch_exp_queue")
                .selected_text(&self.export_queue_id)
                .show_ui(ui, |ui| {
                    for q in queues {
                        ui.selectable_value(&mut self.export_queue_id, q.queue_id.clone(), &q.name);
                    }
                });
        }
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.export_format, "ef2".into(), "IDM (.ef2)");
            ui.radio_value(&mut self.export_format, "txt".into(), "Plain URLs (.txt)");
        });
        ui.add_space(6.0);
        let can_export =
            self.export_scope != ExportScope::Selected || !selected_task_ids.is_empty();
        if !can_export {
            ui.colored_label(
                egui::Color32::from_rgb(250, 204, 21),
                b.export_select_hint.as_str(),
            );
        }
        if ui
            .add_enabled(can_export, egui::Button::new(b.btn_export.as_str()))
            .clicked()
        {
            let ext = self.export_format.as_str();
            if let Some(dest) = pick_save_batch_file(&format!("adm_tasks.{ext}"), ext) {
                self.pending_export_path = Some(dest);
                let (task_ids, queue_id) = match self.export_scope {
                    ExportScope::Selected => (selected_task_ids.to_vec(), None),
                    ExportScope::Queue => (Vec::new(), Some(self.export_queue_id.clone())),
                    ExportScope::All => (Vec::new(), None),
                };
                client.send(MessageBody::ExportTasks {
                    format: self.export_format.clone(),
                    task_ids,
                    queue_id,
                });
            }
        }
    }

    fn parse_import_buffer(&mut self, hint: Option<&str>) {
        match parse_import_file(&self.import_raw, hint) {
            Ok(list) => {
                self.import_error = None;
                self.import_entries = list.into_iter().map(|e| (true, e)).collect();
            }
            Err(e) => {
                self.import_error = Some(e);
                self.import_entries.clear();
            }
        }
    }

    fn draw_target_pickers(
        &mut self,
        ui: &mut egui::Ui,
        lang: &str,
        categories: &[CategoryRule],
        queues: &[QueueDto],
        salt: &str,
    ) {
        let s = tr(lang);
        ui.horizontal(|ui| {
            ui.label(s.table.col_category.as_str());
            let cat_label = if self.target_category.is_empty() {
                s.dialogs.backend_auto.clone()
            } else {
                translate_category(lang, &self.target_category)
            };
            egui::ComboBox::from_id_salt((salt, "cat"))
                .selected_text(cat_label)
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut self.target_category,
                        String::new(),
                        s.dialogs.backend_auto.as_str(),
                    );
                    for c in categories {
                        ui.selectable_value(
                            &mut self.target_category,
                            c.name.clone(),
                            translate_category(lang, &c.name),
                        );
                    }
                });
            ui.label(s.sidebar.queues_heading.as_str());
            let q_label = queues
                .iter()
                .find(|q| q.queue_id == self.target_queue_id)
                .map(|q| q.name.as_str())
                .unwrap_or(s.sidebar.main_queue_name.as_str());
            egui::ComboBox::from_id_salt((salt, "queue"))
                .selected_text(q_label)
                .show_ui(ui, |ui| {
                    for q in queues {
                        ui.selectable_value(&mut self.target_queue_id, q.queue_id.clone(), &q.name);
                    }
                });
        });
    }
}
