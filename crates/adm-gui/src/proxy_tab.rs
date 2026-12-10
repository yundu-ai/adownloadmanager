use adm_ipc::AppSettings;
use eframe::egui;

use crate::i18n::{tr, Language};

pub fn show_proxy_tab(
    ui: &mut egui::Ui,
    lang: Language,
    draft: &mut AppSettings,
    bypass_text: &mut String,
) {
    let s = tr(lang);
    ui.radio_value(&mut draft.proxy_mode, "direct".to_string(), s.opt_proxy_direct);
    ui.radio_value(&mut draft.proxy_mode, "system".to_string(), s.opt_proxy_system);
    ui.radio_value(&mut draft.proxy_mode, "pac".to_string(), s.opt_proxy_pac);
    ui.radio_value(&mut draft.proxy_mode, "manual".to_string(), s.opt_proxy_manual);

    ui.add_space(6.0);
    if draft.proxy_mode == "pac" {
        ui.horizontal(|ui| {
            ui.label(s.opt_proxy_pac_url);
            ui.add(
                egui::TextEdit::singleline(&mut draft.proxy_pac_url)
                    .hint_text("http://proxy.corp/proxy.pac or /path/to/proxy.pac")
                    .desired_width(360.0),
            );
        });
        ui.add_space(6.0);
    }

    ui.add_enabled_ui(draft.proxy_mode == "manual", |ui| {
        ui.horizontal(|ui| {
            ui.label(s.opt_proxy_scheme);
            egui::ComboBox::from_id_salt("opt_proxy_scheme")
                .selected_text(&draft.proxy_scheme)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut draft.proxy_scheme, "http".into(), "http");
                    ui.selectable_value(&mut draft.proxy_scheme, "https".into(), "https");
                    ui.selectable_value(&mut draft.proxy_scheme, "socks5h".into(), "socks5h");
                });
            ui.label(s.opt_proxy_host);
            ui.add(egui::TextEdit::singleline(&mut draft.proxy_host).desired_width(150.0));
            ui.label(s.opt_proxy_port);
            ui.add(egui::TextEdit::singleline(&mut draft.proxy_port).desired_width(60.0));
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(s.opt_proxy_user);
            ui.add(egui::TextEdit::singleline(&mut draft.proxy_username).desired_width(140.0));
            ui.label(s.opt_proxy_pass);
            ui.add(
                egui::TextEdit::singleline(&mut draft.proxy_password)
                    .password(true)
                    .desired_width(140.0),
            );
        });
    });

    ui.add_space(8.0);
    ui.separator();
    ui.add_space(4.0);
    ui.label(s.opt_proxy_bypass);
    ui.add(
        egui::TextEdit::multiline(bypass_text)
            .desired_width(500.0)
            .desired_rows(2)
            .hint_text("*.internal.corp localhost 10.*"),
    );
}
