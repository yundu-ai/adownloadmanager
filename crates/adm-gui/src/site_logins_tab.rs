use adm_ipc::{AppSettings, SiteLogin};
use eframe::egui;

use crate::i18n::{tr, Language};

#[derive(Default)]
pub struct SiteLoginsEditorState {
    pub pattern: String,
    pub protocol: String,
    pub username: String,
    pub password: String,
    pub domain: String,
}

impl SiteLoginsEditorState {
    pub fn show(&mut self, ui: &mut egui::Ui, lang: Language, draft: &mut AppSettings) {
        if self.protocol.is_empty() {
            self.protocol = "all".into();
        }
        let s = tr(lang);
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
        if ui.button(s.btn_add_rule).clicked()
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
            if let Some(existing) = draft.site_logins.iter_mut().find(|l| {
                l.pattern.eq_ignore_ascii_case(&pat)
                    && l.protocol.eq_ignore_ascii_case(&proto)
                    && l.username == user
            }) {
                existing.password = self.password.clone();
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
            self.pattern.clear();
            self.username.clear();
            self.password.clear();
            self.domain.clear();
        }

        ui.add_space(6.0);
        ui.separator();

        let mut remove_idx: Option<usize> = None;
        egui::ScrollArea::vertical()
            .id_salt("site_logins_scroll")
            .max_height(150.0)
            .show(ui, |ui| {
                egui::Grid::new("site_logins_table")
                    .striped(true)
                    .num_columns(5)
                    .spacing([10.0, 4.0])
                    .show(ui, |ui| {
                        for (idx, login) in draft.site_logins.iter().enumerate() {
                            ui.monospace(&login.pattern);
                            ui.label(login.protocol.to_ascii_uppercase());
                            ui.label(&login.username);
                            ui.label("••••••");
                            if ui.small_button(s.btn_remove_rule).clicked() {
                                remove_idx = Some(idx);
                            }
                            ui.end_row();
                        }
                    });
            });
        if let Some(idx) = remove_idx {
            draft.site_logins.remove(idx);
        }
    }
}
