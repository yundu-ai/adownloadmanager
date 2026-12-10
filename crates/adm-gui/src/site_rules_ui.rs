use adm_ipc::{MessageBody, SiteRule};
use eframe::egui;

use crate::i18n::tr;
use crate::ipc_client::DaemonClient;

#[derive(Default)]
pub struct SiteRulesEditorState {
    pub json_buf: String,
    pub synced_version: u64,
}

impl SiteRulesEditorState {
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        lang: &str,
        version: u64,
        rules: &[SiteRule],
        client: &DaemonClient,
    ) {
        if version != self.synced_version || (self.json_buf.is_empty() && !rules.is_empty()) {
            self.synced_version = version;
            self.json_buf = serde_json::to_string_pretty(rules).unwrap_or_default();
        }
        let s = tr(lang);
        let opt = &s.options;
        ui.add_space(6.0);
        ui.separator();
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.strong(format!("{} (v{version})", opt.site_rules_title));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button(opt.btn_import_site_rules.as_str()).clicked() {
                    client.send(MessageBody::ImportSiteRulesJson {
                        json: self.json_buf.clone(),
                    });
                }
            });
        });
        egui::ScrollArea::vertical()
            .id_salt("site_rules_json_scroll")
            .max_height(110.0)
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut self.json_buf)
                        .code_editor()
                        .desired_width(500.0)
                        .desired_rows(5),
                );
            });
    }
}
