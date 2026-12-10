use adm_ipc::AppSettings;
use adm_platform::{OsPlatform, RealOsPlatform};
use eframe::egui;

use crate::i18n::{
    available_locales, display_name, external_locales_dir, reload as reload_locales, resolve_code,
    tr,
};
use crate::picker::pick_folder;

pub fn show_general_tab(
    ui: &mut egui::Ui,
    lang: &str,
    draft: &mut AppSettings,
    locale_reload_hint: &mut Option<String>,
) {
    let s = tr(lang);
    let opt = &s.options;
    let com = &s.common;

    ui.horizontal(|ui| {
        ui.label(opt.language.as_str());
        let mut draft_lang = resolve_code(&draft.language);
        let locales = available_locales();
        egui::ComboBox::from_id_salt("opt_lang_combo")
            .selected_text(display_name(&draft_lang))
            .show_ui(ui, |ui| {
                for loc in &locales {
                    let label = if loc.is_external {
                        format!("{} ({})", loc.display_name, loc.code)
                    } else {
                        loc.display_name.clone()
                    };
                    ui.selectable_value(&mut draft_lang, loc.code.clone(), label);
                }
            });
        draft.language = draft_lang;
    });

    ui.add_space(4.0);
    let loc_dir = external_locales_dir();
    ui.horizontal(|ui| {
        ui.small(opt.locales_dir_label.as_str());
        ui.add(
            egui::Label::new(
                egui::RichText::new(loc_dir.display().to_string())
                    .small()
                    .monospace(),
            )
            .truncate(),
        );
    });
    ui.horizontal(|ui| {
        if ui.small_button(opt.btn_open_locales_dir.as_str()).clicked() {
            let _ = std::fs::create_dir_all(&loc_dir);
            let _ = RealOsPlatform.open_file(&loc_dir);
        }
        if ui.small_button(opt.btn_reload_locales.as_str()).clicked() {
            reload_locales();
            *locale_reload_hint = Some(tr(&draft.language).options.locales_reloaded_msg.clone());
        }
        if let Some(hint) = locale_reload_hint.as_deref() {
            ui.colored_label(egui::Color32::from_rgb(74, 222, 128), hint);
        }
    });

    ui.add_space(8.0);
    ui.label(opt.save_dir.as_str());
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut draft.download_dir).desired_width(420.0));
        if ui.button(com.btn_browse.as_str()).clicked()
            && let Some(picked) = pick_folder(&draft.download_dir)
        {
            draft.download_dir = picked;
        }
    });

    ui.add_space(8.0);
    ui.checkbox(&mut draft.close_to_tray, opt.close_to_tray.as_str());
    ui.add_space(4.0);
    ui.checkbox(
        &mut draft.clipboard_monitor_enabled,
        opt.clipboard_monitor.as_str(),
    );
    ui.add_space(4.0);
    ui.checkbox(&mut draft.drop_target_enabled, opt.drop_target.as_str());
}
