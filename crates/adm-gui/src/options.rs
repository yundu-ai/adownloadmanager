use adm_ipc::{
    default_capture_extensions, default_excluded_domains, default_user_agent, AppSettings,
    CategoryRule, ConflictPolicy, HealthDiagnosticsDto, HostConnectionRule, SiteRule,
    DEFAULT_MAIN_QUEUE_MAX_CONCURRENT,
};
use eframe::egui;

use crate::categories_tab::CategoriesEditorState;
use crate::diagnostics_tab::show_diagnostics_tab;
use crate::i18n::{tr, Language};
use crate::ipc_client::DaemonClient;
use crate::picker::pick_folder;
use crate::site_rules_ui::SiteRulesEditorState;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum OptionsTab {
    General,
    Categories,
    FileTypes,
    Download,
    Connection,
    Proxy,
    Integration,
}

pub struct OptionsDialogState {
    pub open: bool,
    pub tab: OptionsTab,
    pub draft: AppSettings,
    pub exts_text: String,
    pub excluded_text: String,
    pub global_limit_text: String,
    pub categories_editor: CategoriesEditorState,
    pub site_rules_editor: SiteRulesEditorState,
    pub new_rule_pattern: String,
    pub new_rule_conns: usize,
    pub main_queue_max_concurrent: usize,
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
        let global_limit_text = settings.global_speed_limit_kbps.to_string();
        Self {
            open: false,
            tab: OptionsTab::General,
            draft: settings,
            exts_text,
            excluded_text,
            global_limit_text,
            categories_editor: CategoriesEditorState::default(),
            site_rules_editor: SiteRulesEditorState::default(),
            new_rule_pattern: String::new(),
            new_rule_conns: 2,
            main_queue_max_concurrent: main_queue_max_concurrent.max(1),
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
        lang: Language,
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
        let mut keep_open = true;
        let mut saved: Option<(AppSettings, usize)> = None;

        egui::Window::new(s.options_title)
            .open(&mut keep_open)
            .collapsible(false)
            .resizable(false)
            .default_width(560.0)
            .show(ctx, |ui| {
                // IDM-style top tab strip
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.tab, OptionsTab::General, s.tab_general);
                    ui.selectable_value(&mut self.tab, OptionsTab::Categories, s.tab_categories);
                    ui.selectable_value(&mut self.tab, OptionsTab::FileTypes, s.tab_file_types);
                    ui.selectable_value(&mut self.tab, OptionsTab::Download, s.tab_download);
                    ui.selectable_value(&mut self.tab, OptionsTab::Connection, s.tab_connection);
                    ui.selectable_value(&mut self.tab, OptionsTab::Proxy, s.tab_proxy);
                    ui.selectable_value(
                        &mut self.tab,
                        OptionsTab::Integration,
                        s.tab_integration,
                    );
                });
                ui.separator();
                ui.add_space(6.0);

                match self.tab {
                    OptionsTab::General => {
                        ui.horizontal(|ui| {
                            ui.label(s.opt_language);
                            let mut draft_lang = Language::from_code(&self.draft.language);
                            egui::ComboBox::from_id_salt("opt_lang_combo")
                                .selected_text(draft_lang.display_name())
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut draft_lang, Language::ZhCn, "简体中文");
                                    ui.selectable_value(&mut draft_lang, Language::En, "English");
                                });
                            self.draft.language = draft_lang.code().to_string();
                        });
                        ui.add_space(8.0);
                        ui.label(s.opt_save_dir);
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.draft.download_dir)
                                    .desired_width(420.0),
                            );
                            if ui.button(s.btn_browse).clicked() {
                                if let Some(picked) = pick_folder(&self.draft.download_dir) {
                                    self.draft.download_dir = picked;
                                }
                            }
                        });
                        ui.add_space(8.0);
                        ui.checkbox(&mut self.draft.close_to_tray, s.opt_close_to_tray);
                        ui.add_space(4.0);
                        ui.checkbox(
                            &mut self.draft.clipboard_monitor_enabled,
                            s.opt_clipboard_monitor,
                        );
                        ui.add_space(4.0);
                        ui.checkbox(&mut self.draft.drop_target_enabled, s.opt_drop_target);
                    }
                    OptionsTab::Categories => {
                        self.categories_editor.show(ui, lang, categories, client);
                    }
                    OptionsTab::FileTypes => {
                        ui.label(s.opt_capture_exts);
                        ui.add(
                            egui::TextEdit::multiline(&mut self.exts_text)
                                .desired_width(500.0)
                                .desired_rows(3),
                        );
                        ui.horizontal(|ui| {
                            ui.small(s.opt_space_separated);
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button(s.btn_reset_default).clicked() {
                                    self.exts_text = default_capture_extensions()
                                        .iter()
                                        .map(|e| e.to_ascii_uppercase())
                                        .collect::<Vec<_>>()
                                        .join(" ");
                                }
                            });
                        });
                        ui.add_space(8.0);
                        ui.label(s.opt_excluded_domains);
                        ui.add(
                            egui::TextEdit::multiline(&mut self.excluded_text)
                                .desired_width(500.0)
                                .desired_rows(3),
                        );
                        ui.horizontal(|ui| {
                            ui.small(s.opt_space_separated);
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button(s.btn_reset_default).clicked() {
                                    self.excluded_text = default_excluded_domains().join(" ");
                                }
                            });
                        });
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(s.opt_force_hotkey);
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
                            s.opt_silent_download_mode,
                        );
                        ui.add_space(4.0);
                        ui.checkbox(
                            &mut self.draft.auto_open_progress_window,
                            s.opt_auto_open_progress,
                        );
                        ui.add_space(4.0);
                        ui.checkbox(
                            &mut self.draft.media_auto_best_quality,
                            s.opt_media_auto_best,
                        );
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.label(s.opt_conflict_policy);
                            let selected_label = match self.draft.conflict_policy {
                                ConflictPolicy::AutoRename => s.conflict_auto_rename,
                                ConflictPolicy::Overwrite => s.conflict_overwrite,
                                ConflictPolicy::Skip => s.conflict_skip,
                                ConflictPolicy::Ask => s.conflict_ask,
                            };
                            egui::ComboBox::from_id_salt("opt_conflict_policy_combo")
                                .selected_text(selected_label)
                                .width(280.0)
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut self.draft.conflict_policy,
                                        ConflictPolicy::AutoRename,
                                        s.conflict_auto_rename,
                                    );
                                    ui.selectable_value(
                                        &mut self.draft.conflict_policy,
                                        ConflictPolicy::Overwrite,
                                        s.conflict_overwrite,
                                    );
                                    ui.selectable_value(
                                        &mut self.draft.conflict_policy,
                                        ConflictPolicy::Skip,
                                        s.conflict_skip,
                                    );
                                    ui.selectable_value(
                                        &mut self.draft.conflict_policy,
                                        ConflictPolicy::Ask,
                                        s.conflict_ask,
                                    );
                                });
                        });
                        ui.add_space(10.0);
                        ui.label(s.opt_user_agent);
                        ui.add(
                            egui::TextEdit::singleline(&mut self.draft.default_user_agent)
                                .desired_width(500.0),
                        );
                        ui.add_space(4.0);
                        if ui.button(s.btn_reset_default).clicked() {
                            self.draft.default_user_agent = default_user_agent();
                        }
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(6.0);
                        ui.checkbox(
                            &mut self.draft.notifications_enabled,
                            s.opt_notifications_enabled,
                        );
                        ui.add_enabled(
                            self.draft.notifications_enabled,
                            egui::Checkbox::new(
                                &mut self.draft.notification_sound,
                                s.opt_notification_sound,
                            ),
                        );
                        ui.add_space(6.0);
                        ui.checkbox(
                            &mut self.draft.post_process_enabled,
                            s.opt_post_process_enabled,
                        );
                        ui.add_enabled_ui(self.draft.post_process_enabled, |ui| {
                            ui.label(s.opt_post_process_cmd);
                            ui.add(
                                egui::TextEdit::singleline(&mut self.draft.post_process_command)
                                    .desired_width(500.0),
                            );
                            ui.small(s.opt_post_process_hint);
                        });
                    }
                    OptionsTab::Connection => {
                        ui.horizontal(|ui| {
                            ui.label(s.opt_default_conns);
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
                        ui.checkbox(&mut self.draft.speed_limiter_enabled, s.opt_enable_limiter);
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(s.opt_max_concurrent);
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
                            if ui.button(s.btn_reset_default).clicked() {
                                self.main_queue_max_concurrent = DEFAULT_MAIN_QUEUE_MAX_CONCURRENT;
                            }
                        });
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.label(s.opt_global_limit);
                            ui.add(
                                egui::TextEdit::singleline(&mut self.global_limit_text)
                                    .desired_width(90.0),
                            );
                        });
                        ui.add_space(10.0);
                        ui.separator();
                        ui.add_space(6.0);
                        ui.label(s.opt_host_rules_title);
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.new_rule_pattern)
                                    .hint_text(s.opt_host_pattern_hint)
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
                            if ui.button(s.btn_add_rule).clicked() {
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
                                        if ui.small_button(s.btn_remove_rule).clicked() {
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
                        ui.radio_value(
                            &mut self.draft.proxy_mode,
                            "direct".to_string(),
                            s.opt_proxy_direct,
                        );
                        ui.radio_value(
                            &mut self.draft.proxy_mode,
                            "system".to_string(),
                            s.opt_proxy_system,
                        );
                        ui.radio_value(
                            &mut self.draft.proxy_mode,
                            "manual".to_string(),
                            s.opt_proxy_manual,
                        );

                        ui.add_space(6.0);
                        ui.add_enabled_ui(self.draft.proxy_mode == "manual", |ui| {
                            ui.horizontal(|ui| {
                                ui.label(s.opt_proxy_scheme);
                                egui::ComboBox::from_id_salt("opt_proxy_scheme")
                                    .selected_text(&self.draft.proxy_scheme)
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(
                                            &mut self.draft.proxy_scheme,
                                            "http".into(),
                                            "http",
                                        );
                                        ui.selectable_value(
                                            &mut self.draft.proxy_scheme,
                                            "https".into(),
                                            "https",
                                        );
                                        ui.selectable_value(
                                            &mut self.draft.proxy_scheme,
                                            "socks5h".into(),
                                            "socks5h",
                                        );
                                    });
                                ui.label(s.opt_proxy_host);
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.draft.proxy_host)
                                        .desired_width(150.0),
                                );
                                ui.label(s.opt_proxy_port);
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.draft.proxy_port)
                                        .desired_width(60.0),
                                );
                            });
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(s.opt_proxy_user);
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.draft.proxy_username)
                                        .desired_width(140.0),
                                );
                                ui.label(s.opt_proxy_pass);
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.draft.proxy_password)
                                        .password(true)
                                        .desired_width(140.0),
                                );
                            });
                        });
                    }
                    OptionsTab::Integration => {
                        show_diagnostics_tab(ui, lang, &mut self.draft, connected, diagnostics, client);
                    }
                }

                ui.add_space(12.0);
                ui.separator();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(s.btn_cancel).clicked() {
                        self.open = false;
                    }
                    if ui.button(s.btn_ok).clicked() {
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
