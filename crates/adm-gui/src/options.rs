use adm_ipc::{
    default_capture_extensions, default_excluded_domains, default_user_agent, AppSettings,
    CategoryRule, ConflictPolicy, HealthDiagnosticsDto, HostConnectionRule, SiteRule,
    DEFAULT_MAIN_QUEUE_MAX_CONCURRENT,
};
use eframe::egui;

use crate::categories_tab::CategoriesEditorState;
use crate::diagnostics_tab::show_diagnostics_tab;
use crate::general_tab::show_general_tab;
use crate::i18n::tr;
use crate::ipc_client::DaemonClient;
use crate::proxy_tab::show_proxy_tab;
use crate::site_logins_tab::SiteLoginsEditorState;
use crate::site_rules_ui::SiteRulesEditorState;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum OptionsTab {
    General,
    Categories,
    FileTypes,
    Download,
    Connection,
    Proxy,
    SiteLogins,
    Integration,
}

pub struct OptionsDialogState {
    pub open: bool,
    pub tab: OptionsTab,
    pub draft: AppSettings,
    pub exts_text: String,
    pub excluded_text: String,
    pub bypass_text: String,
    pub global_limit_text: String,
    pub categories_editor: CategoriesEditorState,
    pub site_logins_editor: SiteLoginsEditorState,
    pub site_rules_editor: SiteRulesEditorState,
    pub new_rule_pattern: String,
    pub new_rule_conns: usize,
    pub main_queue_max_concurrent: usize,
    pub locale_reload_hint: Option<String>,
}

impl OptionsDialogState {
    pub fn from_settings(settings: AppSettings, main_queue_max_concurrent: usize) -> Self {
        let exts_text = settings
            .capture_extensions
            .iter()
            .map(|s| s.to_ascii_uppercase())
            .collect::<Vec<_>>()
            .join(" ");
        let excluded_text = settings.excluded_domains.join(" ");
        let bypass_text = settings.proxy_bypass_list.join(" ");
        let global_limit_text = settings.global_speed_limit_kbps.to_string();
        Self {
            open: false,
            tab: OptionsTab::General,
            draft: settings,
            exts_text,
            excluded_text,
            bypass_text,
            global_limit_text,
            categories_editor: CategoriesEditorState::default(),
            site_logins_editor: SiteLoginsEditorState::default(),
            site_rules_editor: SiteRulesEditorState::default(),
            new_rule_pattern: String::new(),
            new_rule_conns: 2,
            main_queue_max_concurrent: main_queue_max_concurrent.max(1),
            locale_reload_hint: None,
        }
    }

    pub fn open_with(&mut self, settings: AppSettings, main_queue_max_concurrent: usize) {
        *self = Self::from_settings(settings, main_queue_max_concurrent);
        self.open = true;
    }

    /// Renders the IDM-style multi-tab Options window.
    /// Returns `Some((AppSettings, main_queue_max_concurrent))` when user clicks OK.
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        lang: &str,
        categories: &[CategoryRule],
        connected: bool,
        diagnostics: Option<&HealthDiagnosticsDto>,
        site_rules_version: u64,
        site_rules: &[SiteRule],
        client: &DaemonClient,
    ) -> Option<(AppSettings, usize)> {
        if !self.open {
            return None;
        }
        let s = tr(lang);
        let opt = &s.options;
        let com = &s.common;
        let mut keep_open = true;
        let mut saved: Option<(AppSettings, usize)> = None;

        egui::Window::new(opt.title.as_str())
            .open(&mut keep_open)
            .collapsible(false)
            .resizable(false)
            .default_width(560.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.tab, OptionsTab::General, opt.tab_general.as_str());
                    ui.selectable_value(
                        &mut self.tab,
                        OptionsTab::Categories,
                        opt.tab_categories.as_str(),
                    );
                    ui.selectable_value(
                        &mut self.tab,
                        OptionsTab::FileTypes,
                        opt.tab_file_types.as_str(),
                    );
                    ui.selectable_value(
                        &mut self.tab,
                        OptionsTab::Download,
                        opt.tab_download.as_str(),
                    );
                    ui.selectable_value(
                        &mut self.tab,
                        OptionsTab::Connection,
                        opt.tab_connection.as_str(),
                    );
                    ui.selectable_value(&mut self.tab, OptionsTab::Proxy, opt.tab_proxy.as_str());
                    ui.selectable_value(
                        &mut self.tab,
                        OptionsTab::SiteLogins,
                        opt.tab_site_logins.as_str(),
                    );
                    ui.selectable_value(
                        &mut self.tab,
                        OptionsTab::Integration,
                        opt.tab_integration.as_str(),
                    );
                });
                ui.separator();
                ui.add_space(6.0);

                match self.tab {
                    OptionsTab::General => {
                        show_general_tab(
                            ui,
                            lang,
                            &mut self.draft,
                            &mut self.locale_reload_hint,
                        );
                    }
                    OptionsTab::Categories => {
                        self.categories_editor.show(ui, lang, categories, client);
                    }
                    OptionsTab::FileTypes => {
                        ui.label(opt.capture_exts.as_str());
                        ui.add(
                            egui::TextEdit::multiline(&mut self.exts_text)
                                .desired_width(500.0)
                                .desired_rows(3),
                        );
                        ui.horizontal(|ui| {
                            ui.small(opt.space_separated.as_str());
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button(com.btn_reset_default.as_str()).clicked() {
                                    self.exts_text = default_capture_extensions()
                                        .iter()
                                        .map(|e| e.to_ascii_uppercase())
                                        .collect::<Vec<_>>()
                                        .join(" ");
                                }
                            });
                        });
                        ui.add_space(8.0);
                        ui.label(opt.excluded_domains.as_str());
                        ui.add(
                            egui::TextEdit::multiline(&mut self.excluded_text)
                                .desired_width(500.0)
                                .desired_rows(3),
                        );
                        ui.horizontal(|ui| {
                            ui.small(opt.space_separated.as_str());
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button(com.btn_reset_default.as_str()).clicked() {
                                    self.excluded_text = default_excluded_domains().join(" ");
                                }
                            });
                        });
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(opt.force_hotkey.as_str());
                            ui.add(
                                egui::TextEdit::singleline(&mut self.draft.force_capture_hotkey)
                                    .desired_width(140.0),
                            );
                        });
                        self.site_rules_editor
                            .show(ui, lang, site_rules_version, site_rules, client);
                    }
                    OptionsTab::Download => {
                        ui.checkbox(
                            &mut self.draft.silent_download_mode,
                            opt.silent_download_mode.as_str(),
                        );
                        ui.add_space(4.0);
                        ui.checkbox(
                            &mut self.draft.auto_open_progress_window,
                            opt.auto_open_progress.as_str(),
                        );
                        ui.add_space(4.0);
                        ui.checkbox(
                            &mut self.draft.media_auto_best_quality,
                            opt.media_auto_best.as_str(),
                        );
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.label(com.conflict_policy_label.as_str());
                            let selected_label = match self.draft.conflict_policy {
                                ConflictPolicy::AutoRename => com.conflict_auto_rename.as_str(),
                                ConflictPolicy::Overwrite => com.conflict_overwrite.as_str(),
                                ConflictPolicy::Skip => com.conflict_skip.as_str(),
                                ConflictPolicy::Ask => com.conflict_ask.as_str(),
                            };
                            egui::ComboBox::from_id_salt("opt_conflict_policy_combo")
                                .selected_text(selected_label)
                                .width(280.0)
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut self.draft.conflict_policy,
                                        ConflictPolicy::AutoRename,
                                        com.conflict_auto_rename.as_str(),
                                    );
                                    ui.selectable_value(
                                        &mut self.draft.conflict_policy,
                                        ConflictPolicy::Overwrite,
                                        com.conflict_overwrite.as_str(),
                                    );
                                    ui.selectable_value(
                                        &mut self.draft.conflict_policy,
                                        ConflictPolicy::Skip,
                                        com.conflict_skip.as_str(),
                                    );
                                    ui.selectable_value(
                                        &mut self.draft.conflict_policy,
                                        ConflictPolicy::Ask,
                                        com.conflict_ask.as_str(),
                                    );
                                });
                        });
                        ui.add_space(10.0);
                        ui.label(opt.user_agent.as_str());
                        ui.add(
                            egui::TextEdit::singleline(&mut self.draft.default_user_agent)
                                .desired_width(500.0),
                        );
                        ui.add_space(4.0);
                        if ui.button(com.btn_reset_default.as_str()).clicked() {
                            self.draft.default_user_agent = default_user_agent();
                        }
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(6.0);
                        ui.checkbox(
                            &mut self.draft.notifications_enabled,
                            opt.notifications_enabled.as_str(),
                        );
                        ui.add_enabled(
                            self.draft.notifications_enabled,
                            egui::Checkbox::new(
                                &mut self.draft.notification_sound,
                                opt.notification_sound.as_str(),
                            ),
                        );
                        ui.add_space(6.0);
                        ui.checkbox(
                            &mut self.draft.post_process_enabled,
                            opt.post_process_enabled.as_str(),
                        );
                        ui.add_enabled_ui(self.draft.post_process_enabled, |ui| {
                            ui.label(opt.post_process_cmd.as_str());
                            ui.add(
                                egui::TextEdit::singleline(&mut self.draft.post_process_command)
                                    .desired_width(500.0),
                            );
                            ui.small(opt.post_process_hint.as_str());
                        });
                    }
                    OptionsTab::Connection => {
                        ui.horizontal(|ui| {
                            ui.label(opt.default_conns.as_str());
                            egui::ComboBox::from_id_salt("opt_conns_combo")
                                .selected_text(self.draft.default_max_connections.to_string())
                                .show_ui(ui, |ui| {
                                    for n in [1usize, 2, 4, 8, 16, 24, 32] {
                                        ui.selectable_value(
                                            &mut self.draft.default_max_connections,
                                            n,
                                            n.to_string(),
                                        );
                                    }
                                });
                        });
                        ui.add_space(8.0);
                        ui.checkbox(
                            &mut self.draft.speed_limiter_enabled,
                            opt.enable_limiter.as_str(),
                        );
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(opt.max_concurrent.as_str());
                            egui::ComboBox::from_id_salt("opt_queue_max_concurrent_combo")
                                .selected_text(self.main_queue_max_concurrent.to_string())
                                .show_ui(ui, |ui| {
                                    for n in [1usize, 2, 3, 4, 6, 8, 12, 16] {
                                        ui.selectable_value(
                                            &mut self.main_queue_max_concurrent,
                                            n,
                                            n.to_string(),
                                        );
                                    }
                                });
                            if ui.button(com.btn_reset_default.as_str()).clicked() {
                                self.main_queue_max_concurrent = DEFAULT_MAIN_QUEUE_MAX_CONCURRENT;
                            }
                        });
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.label(opt.global_limit.as_str());
                            ui.add(
                                egui::TextEdit::singleline(&mut self.global_limit_text)
                                    .desired_width(90.0),
                            );
                        });
                        ui.add_space(10.0);
                        ui.separator();
                        ui.add_space(6.0);
                        ui.label(opt.host_rules_title.as_str());
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.new_rule_pattern)
                                    .hint_text(opt.host_pattern_hint.as_str())
                                    .desired_width(280.0),
                            );
                            egui::ComboBox::from_id_salt("opt_new_rule_conns")
                                .width(56.0)
                                .selected_text(self.new_rule_conns.to_string())
                                .show_ui(ui, |ui| {
                                    for n in [1usize, 2, 4, 8, 16, 24, 32] {
                                        ui.selectable_value(
                                            &mut self.new_rule_conns,
                                            n,
                                            n.to_string(),
                                        );
                                    }
                                });
                            if ui.button(opt.btn_add_rule.as_str()).clicked() {
                                let pat = self.new_rule_pattern.trim().to_string();
                                if !pat.is_empty() {
                                    if let Some(existing) = self
                                        .draft
                                        .host_connection_rules
                                        .iter_mut()
                                        .find(|r| r.pattern.eq_ignore_ascii_case(&pat))
                                    {
                                        existing.max_connections = self.new_rule_conns.max(1);
                                    } else {
                                        self.draft.host_connection_rules.push(HostConnectionRule {
                                            pattern: pat,
                                            max_connections: self.new_rule_conns.max(1),
                                        });
                                    }
                                    self.new_rule_pattern.clear();
                                }
                            }
                        });
                        ui.add_space(4.0);
                        let mut remove_idx: Option<usize> = None;
                        egui::ScrollArea::vertical()
                            .id_salt("host_rules_scroll")
                            .max_height(120.0)
                            .show(ui, |ui| {
                                for (idx, rule) in
                                    self.draft.host_connection_rules.iter().enumerate()
                                {
                                    ui.horizontal(|ui| {
                                        ui.monospace(&rule.pattern);
                                        ui.label(format!("→ {}", rule.max_connections));
                                        if ui.small_button(opt.btn_remove_rule.as_str()).clicked() {
                                            remove_idx = Some(idx);
                                        }
                                    });
                                }
                            });
                        if let Some(idx) = remove_idx {
                            self.draft.host_connection_rules.remove(idx);
                        }
                    }
                    OptionsTab::Proxy => {
                        show_proxy_tab(ui, lang, &mut self.draft, &mut self.bypass_text);
                    }
                    OptionsTab::SiteLogins => {
                        self.site_logins_editor.show(ui, lang, &mut self.draft);
                    }
                    OptionsTab::Integration => {
                        show_diagnostics_tab(
                            ui,
                            lang,
                            &mut self.draft,
                            connected,
                            diagnostics,
                            client,
                        );
                    }
                }

                ui.add_space(12.0);
                ui.separator();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(com.btn_cancel.as_str()).clicked() {
                        self.open = false;
                    }
                    if ui.button(com.btn_ok.as_str()).clicked() {
                        self.draft.capture_extensions = self
                            .exts_text
                            .split_whitespace()
                            .map(|w| w.trim_start_matches('.').to_ascii_lowercase())
                            .filter(|w| !w.is_empty())
                            .collect();
                        self.draft.excluded_domains = self
                            .excluded_text
                            .split_whitespace()
                            .map(String::from)
                            .collect();
                        self.draft.proxy_bypass_list = self
                            .bypass_text
                            .split_whitespace()
                            .map(String::from)
                            .collect();
                        self.draft.global_speed_limit_kbps =
                            self.global_limit_text.trim().parse().unwrap_or(0);
                        saved = Some((self.draft.clone(), self.main_queue_max_concurrent.max(1)));
                        self.open = false;
                    }
                });
            });

        if !keep_open {
            self.open = false;
        }
        saved
    }
}
