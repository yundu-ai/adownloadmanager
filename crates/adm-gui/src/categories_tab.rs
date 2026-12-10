use adm_ipc::{CategoryRule, MessageBody};
use eframe::egui;

use crate::i18n::{tr, translate_category};
use crate::ipc_client::DaemonClient;
use crate::picker::pick_folder;

#[derive(Default)]
pub struct CategoriesEditorState {
    selected_id: Option<String>,
    edit_id: String,
    edit_name: String,
    edit_exts: String,
    edit_save_dir: String,
    edit_sort_order: i32,
}

impl CategoriesEditorState {
    pub fn load_from_rule(&mut self, rule: &CategoryRule) {
        self.selected_id = Some(rule.id.clone());
        self.edit_id = rule.id.clone();
        self.edit_name = rule.name.clone();
        self.edit_exts = rule.extensions.join(" ");
        self.edit_save_dir = rule.save_dir.clone();
        self.edit_sort_order = rule.sort_order;
    }

    pub fn start_new(&mut self, next_sort: i32) {
        self.selected_id = None;
        self.edit_id.clear();
        self.edit_name.clear();
        self.edit_exts.clear();
        self.edit_save_dir.clear();
        self.edit_sort_order = next_sort;
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        lang: &str,
        categories: &[CategoryRule],
        client: &DaemonClient,
    ) {
        let s = tr(lang);
        let opt = &s.options;

        if self.selected_id.is_none() && self.edit_name.is_empty() {
            if let Some(first) = categories.first() {
                self.load_from_rule(first);
            }
        }

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width(165.0);
                egui::ScrollArea::vertical()
                    .id_salt("categories_list_scroll")
                    .max_height(190.0)
                    .show(ui, |ui| {
                        for cat in categories {
                            let is_sel = self.selected_id.as_deref() == Some(cat.id.as_str());
                            let label = translate_category(lang, &cat.name);
                            if ui.selectable_label(is_sel, label).clicked() {
                                self.load_from_rule(cat);
                            }
                        }
                    });
                ui.add_space(6.0);
                if ui.button(format!("+ {}", opt.btn_add_category)).clicked() {
                    let next_order = categories
                        .iter()
                        .map(|c| c.sort_order)
                        .filter(|&o| o < 100)
                        .max()
                        .unwrap_or(50)
                        + 5;
                    self.start_new(next_order);
                }
            });

            ui.separator();

            ui.vertical(|ui| {
                ui.label(opt.cat_field_name.as_str());
                ui.add(egui::TextEdit::singleline(&mut self.edit_name).desired_width(320.0));
                ui.add_space(4.0);

                ui.label(opt.cat_field_exts.as_str());
                ui.add(egui::TextEdit::singleline(&mut self.edit_exts).desired_width(320.0));
                ui.add_space(4.0);

                ui.label(opt.cat_field_save_dir.as_str());
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.edit_save_dir).desired_width(245.0));
                    if ui.button(s.common.btn_browse.as_str()).clicked() {
                        if let Some(picked) = pick_folder(&self.edit_save_dir) {
                            self.edit_save_dir = picked;
                        }
                    }
                });
                ui.add_space(8.0);

                let is_builtin_general = self.edit_id.eq_ignore_ascii_case("general");
                ui.horizontal(|ui| {
                    let can_save = !self.edit_name.trim().is_empty();
                    if ui
                        .add_enabled(can_save, egui::Button::new(opt.btn_save_category.as_str()))
                        .clicked()
                    {
                        let exts = self
                            .edit_exts
                            .split_whitespace()
                            .map(|w| w.trim_start_matches('.').to_ascii_lowercase())
                            .filter(|w| !w.is_empty())
                            .collect();
                        let save_dir = if self.edit_save_dir.trim().is_empty() {
                            self.edit_name.trim().to_string()
                        } else {
                            self.edit_save_dir.trim().to_string()
                        };
                        let existing_domains = categories
                            .iter()
                            .find(|c| c.id == self.edit_id.trim())
                            .map(|c| c.domain_patterns.clone())
                            .unwrap_or_default();
                        client.send(MessageBody::UpsertCategory {
                            category: CategoryRule {
                                id: self.edit_id.trim().to_string(),
                                name: self.edit_name.trim().to_string(),
                                extensions: exts,
                                domain_patterns: existing_domains,
                                save_dir,
                                sort_order: self.edit_sort_order,
                            },
                        });
                    }

                    let can_delete = !self.edit_id.is_empty() && !is_builtin_general;
                    if ui
                        .add_enabled(
                            can_delete,
                            egui::Button::new(opt.btn_delete_category.as_str()),
                        )
                        .clicked()
                    {
                        let id = self.edit_id.clone();
                        client.send(MessageBody::DeleteCategory { id });
                        self.selected_id = None;
                        self.edit_id.clear();
                        self.edit_name.clear();
                        self.edit_exts.clear();
                        self.edit_save_dir.clear();
                    }
                });

                if is_builtin_general {
                    ui.add_space(4.0);
                    ui.small(opt.cat_builtin_hint.as_str());
                }
            });
        });
    }
}
