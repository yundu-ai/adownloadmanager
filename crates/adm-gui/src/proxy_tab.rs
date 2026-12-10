use adm_ipc::AppSettings;
use eframe::egui;

use crate::i18n::tr;

pub fn show_proxy_tab(
    ui: &mut egui::Ui,
    lang: &str,
    draft: &mut AppSettings,
    bypass_text: &mut String,
) {
    let s = tr(lang);
    let opt = &s.options;
    ui.radio_value(
        &mut draft.proxy_mode,
        "direct".to_string(),
        opt.proxy_direct.as_str(),
    );
    ui.radio_value(
        &mut draft.proxy_mode,
        "system".to_string(),
        opt.proxy_system.as_str(),
    );
    ui.radio_value(
        &mut draft.proxy_mode,
        "pac".to_string(),
        opt.proxy_pac.as_str(),
    );
    ui.radio_value(
        &mut draft.proxy_mode,
        "manual".to_string(),
        opt.proxy_manual.as_str(),
    );

    ui.add_space(6.0);
    if draft.proxy_mode == "pac" {
        ui.horizontal(|ui| {
            ui.label(opt.proxy_pac_url.as_str());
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
            ui.label(opt.proxy_scheme.as_str());
            egui::ComboBox::from_id_salt("opt_proxy_scheme")
                .selected_text(&draft.proxy_scheme)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut draft.proxy_scheme, "http".into(), "http");
                    ui.selectable_value(&mut draft.proxy_scheme, "https".into(), "https");
                    ui.selectable_value(&mut draft.proxy_scheme, "socks5h".into(), "socks5h");
                });
            ui.label(opt.proxy_host.as_str());
            ui.add(egui::TextEdit::singleline(&mut draft.proxy_host).desired_width(150.0));
            ui.label(opt.proxy_port.as_str());
            ui.add(egui::TextEdit::singleline(&mut draft.proxy_port).desired_width(60.0));
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(opt.proxy_user.as_str());
            ui.add(egui::TextEdit::singleline(&mut draft.proxy_username).desired_width(140.0));
            ui.label(opt.proxy_pass.as_str());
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
    ui.label(opt.proxy_bypass.as_str());
    ui.add(
        egui::TextEdit::multiline(bypass_text)
            .desired_width(500.0)
            .desired_rows(2)
            .hint_text("*.internal.corp localhost 10.*"),
    );
}
