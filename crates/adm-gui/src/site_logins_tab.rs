use adm_ipc::{AppSettings, SiteLogin, REDACTED_SECRET};
use eframe::egui;

use crate::i18n::{tr, Language};

#[derive(Default)]
pub struct SiteLoginsEditorState {
    pub editing_idx: Option<usize>,
    pub pattern: String,
    pub protocol: String,
    pub username: String,
    pub password: String,
    pub domain: String,
}

impl SiteLoginsEditorState {
    fn clear_form(&mut self) {
        self.editing_idx = None;
        self.pattern.clear();
        self.protocol = "all".into();
        self.username.clear();
        self.password.clear();
        self.domain.clear();
    }

    pub fn show(&mut self, ui: &mut egui::Ui, lang: Language, draft: &mut AppSettings) {
        if self.protocol.is_empty() {
            self.protocol = "all".into();
        }
        let s = tr(lang);
        let zh = lang == Language::ZhCn;
        ui.label(s.site_logins_hint);
        ui.add_space(4.0);

        egui::Grid::new("site_logins_add_grid")
            .num_columns(2)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                ui.label(s.opt_host_pattern_hint);
                ui.add(
                    egui::TextEdit::singleline(&mut self.pattern)
                        .hint_text("*.example.com / ftp.mirror.org")
                        .desired_width(300.0),
                );
                ui.end_row();

                ui.label(s.opt_proxy_scheme);
                egui::ComboBox::from_id_salt("site_login_proto")
                    .selected_text(self.protocol.to_ascii_uppercase())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.protocol, "all".into(), "ALL (HTTP + FTP)");
                        ui.selectable_value(&mut self.protocol, "http".into(), "HTTP / HTTPS");
                        ui.selectable_value(&mut self.protocol, "ftp".into(), "FTP / FTPS");
                    });
                ui.end_row();

                ui.label(s.opt_proxy_user);
                ui.add(egui::TextEdit::singleline(&mut self.username).desired_width(220.0));
                ui.end_row();

                ui.label(s.opt_proxy_pass);
                ui.add(
                    egui::TextEdit::singleline(&mut self.password)
                        .password(true)
                        .hint_text(if self.editing_idx.is_some() {
                            if zh {
                                "(留空保持原密码)"
                            } else {
                                "(leave blank to keep)"
                            }
                        } else {
                            ""
                        })
                        .desired_width(220.0),
                );
                ui.end_row();

                ui.label(s.site_login_ntlm_domain);
                ui.add(
                    egui::TextEdit::singleline(&mut self.domain)
                        .hint_text("(optional)")
                        .desired_width(220.0),
                );
                ui.end_row();
            });

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let save_lbl = if self.editing_idx.is_some() {
                if zh {
                    "保存修改"
                } else {
                    "Update"
                }
            } else {
                s.btn_add_rule
            };
            if ui.button(save_lbl).clicked()
                && !self.pattern.trim().is_empty()
                && !self.username.trim().is_empty()
            {
                let pat = self.pattern.trim().to_string();
                let proto = self.protocol.trim().to_ascii_lowercase();
                let user = self.username.trim().to_string();
                let dom = {
                    let d = self.domain.trim();
                    (!d.is_empty()).then(|| d.to_string())
                };
                if let Some(idx) = self.editing_idx.filter(|&i| i < draft.site_logins.len()) {
                    let next_pass = if self.password.is_empty() {
                        draft.site_logins[idx].password.clone()
                    } else {
                        self.password.clone()
                    };
                    draft.site_logins[idx] = SiteLogin {
                        pattern: pat,
                        protocol: proto,
                        username: user,
                        password: next_pass,
                        domain: dom,
                    };
                } else if let Some(existing) = draft.site_logins.iter_mut().find(|l| {
                    l.pattern.eq_ignore_ascii_case(&pat)
                        && l.protocol.eq_ignore_ascii_case(&proto)
                        && l.username == user
                }) {
                    if !self.password.is_empty() {
                        existing.password = self.password.clone();
                    }
                    existing.domain = dom;
                } else {
                    draft.site_logins.push(SiteLogin {
                        pattern: pat,
                        protocol: proto,
                        username: user,
                        password: self.password.clone(),
                        domain: dom,
                    });
                }
                self.clear_form();
            }
            if self.editing_idx.is_some()
                && ui.button(if zh { "取消" } else { "Cancel" }).clicked()
            {
                self.clear_form();
            }
        });

        ui.add_space(6.0);
        ui.separator();

        let mut remove_idx: Option<usize> = None;
        let mut edit_pick: Option<usize> = None;
        egui::ScrollArea::vertical()
            .id_salt("site_logins_scroll")
            .max_height(150.0)
            .show(ui, |ui| {
                egui::Grid::new("site_logins_table")
                    .striped(true)
                    .num_columns(6)
                    .spacing([10.0, 4.0])
                    .show(ui, |ui| {
                        for (idx, login) in draft.site_logins.iter().enumerate() {
                            ui.monospace(&login.pattern);
                            ui.label(login.protocol.to_ascii_uppercase());
                            ui.label(&login.username);
                            ui.label("••••••");
                            if ui
                                .small_button(if zh { "编辑" } else { "Edit" })
                                .clicked()
                            {
                                edit_pick = Some(idx);
                            }
                            if ui.small_button(s.btn_remove_rule).clicked() {
                                remove_idx = Some(idx);
                            }
                            ui.end_row();
                        }
                    });
            });
        if let Some(idx) = edit_pick {
            if let Some(login) = draft.site_logins.get(idx) {
                self.editing_idx = Some(idx);
                self.pattern = login.pattern.clone();
                self.protocol = login.protocol.clone();
                self.username = login.username.clone();
                self.password = if login.password == REDACTED_SECRET {
                    String::new()
                } else {
                    login.password.clone()
                };
                self.domain = login.domain.clone().unwrap_or_default();
            }
        }
        if let Some(idx) = remove_idx {
            draft.site_logins.remove(idx);
            if self.editing_idx == Some(idx) {
                self.clear_form();
            } else if let Some(ed) = self.editing_idx.as_mut() {
                if *ed > idx {
                    *ed -= 1;
                }
            }
        }
    }
}
