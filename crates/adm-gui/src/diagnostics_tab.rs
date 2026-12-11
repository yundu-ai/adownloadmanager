use adm_ipc::{AppSettings, HealthDiagnosticsDto, MessageBody};
use eframe::egui;

use crate::i18n::tr;
use crate::ipc_client::DaemonClient;

pub fn show_diagnostics_tab(
    ui: &mut egui::Ui,
    lang: &str,
    draft: &mut AppSettings,
    connected: bool,
    report: Option<&HealthDiagnosticsDto>,
    client: &DaemonClient,
) {
    let s = tr(lang);
    let opt = &s.options;

    ui.horizontal(|ui| {
        ui.strong(opt.diag_health_heading.as_str());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !connected && ui.small_button(opt.diag_btn_start_daemon.as_str()).clicked() {
                let _ = adm_platform::spawn_sibling_daemon(Some(adm_ipc::DEFAULT_WS_PORT));
            }
            if ui.small_button(opt.diag_btn_refresh.as_str()).clicked() {
                client.send(MessageBody::GetDiagnostics);
            }
            if ui.small_button(opt.diag_btn_install_all.as_str()).clicked() {
                let ext = {
                    let t = draft.chrome_extension_id.trim();
                    (!t.is_empty()).then(|| t.to_string())
                };
                client.send(MessageBody::InstallNativeHost {
                    browser: "all".into(),
                    extension_id: ext,
                });
            }
        });
    });
    ui.add_space(4.0);

    let daemon_ok = connected && report.is_some_and(|r| r.daemon_ok);
    let ws_ok = connected && report.is_some_and(|r| r.ws_ok);
    let hosts_installed = report
        .map(|r| r.native_hosts.iter().filter(|h| h.installed).count())
        .unwrap_or(0);
    let hosts_total = report.map(|r| r.native_hosts.len()).unwrap_or(5);
    let ffmpeg_ok = report.is_some_and(|r| r.ffmpeg_available);

    egui::Grid::new("diag_lights_grid")
        .num_columns(3)
        .spacing([10.0, 4.0])
        .show(ui, |ui| {
            status_dot(ui, daemon_ok, false);
            ui.strong(opt.diag_daemon_label.as_str());
            ui.label(
                report
                    .map(|r| format!("v{}", r.daemon_version))
                    .unwrap_or_else(|| opt.diag_disconnected.clone()),
            );
            ui.end_row();

            status_dot(ui, ws_ok, false);
            ui.strong(opt.diag_ws_label.as_str());
            ui.monospace(
                report
                    .map(|r| r.ws_url.as_str())
                    .unwrap_or("ws://127.0.0.1:17890"),
            );
            ui.end_row();

            status_dot(ui, hosts_installed > 0, hosts_installed == 0);
            ui.strong(opt.diag_native_host_label.as_str());
            ui.label(format!("{hosts_installed} / {hosts_total}"));
            ui.end_row();

            status_dot(ui, ffmpeg_ok, !ffmpeg_ok);
            ui.strong("FFmpeg");
            ui.label(
                report
                    .and_then(|r| r.ffmpeg_version.as_deref())
                    .unwrap_or(opt.diag_ffmpeg_missing_short.as_str()),
            );
            ui.end_row();
        });

    if let Some(r) = report {
        ui.add_space(4.0);
        ui.small(&r.ffmpeg_capability_note);
    }

    ui.add_space(8.0);
    ui.separator();
    ui.add_space(6.0);

    ui.horizontal(|ui| {
        let mut autostart = report
            .map(|r| r.autostart_enabled)
            .unwrap_or(draft.autostart_enabled);
        if ui
            .checkbox(&mut autostart, opt.diag_autostart_label.as_str())
            .changed()
        {
            draft.autostart_enabled = autostart;
            client.send(MessageBody::SetAutostart { enabled: autostart });
        }
    });

    ui.add_space(6.0);
    ui.label(opt.diag_ffmpeg_path_label.as_str());
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut draft.ffmpeg_path)
                .hint_text("ffmpeg")
                .desired_width(380.0),
        );
        if ui.small_button(opt.diag_btn_redetect.as_str()).clicked() {
            client.send(MessageBody::UpdateSettings {
                settings: draft.clone(),
            });
            client.send(MessageBody::GetDiagnostics);
        }
    });

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(opt.diag_chrome_ext_id.as_str());
        ui.add(
            egui::TextEdit::singleline(&mut draft.chrome_extension_id)
                .hint_text("optional unpacked extension ID")
                .desired_width(290.0),
        );
    });
    ui.add_space(4.0);

    if let Some(r) = report {
        egui::Grid::new("diag_browsers_grid")
            .striped(true)
            .num_columns(4)
            .spacing([10.0, 4.0])
            .show(ui, |ui| {
                for host in &r.native_hosts {
                    status_dot(ui, host.installed, !host.installed);
                    ui.strong(host.browser.to_ascii_uppercase());
                    if host.installed {
                        if ui.small_button(opt.diag_btn_uninstall.as_str()).clicked() {
                            client.send(MessageBody::UninstallNativeHost {
                                browser: host.browser.clone(),
                            });
                        }
                    } else if ui.small_button(opt.diag_btn_install.as_str()).clicked() {
                        let ext = {
                            let t = draft.chrome_extension_id.trim();
                            (!t.is_empty()).then(|| t.to_string())
                        };
                        client.send(MessageBody::InstallNativeHost {
                            browser: host.browser.clone(),
                            extension_id: ext,
                        });
                    }
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&host.manifest_path).small().monospace(),
                        )
                        .truncate(),
                    );
                    ui.end_row();
                }
            });
    }
}

fn status_dot(ui: &mut egui::Ui, ok: bool, warning: bool) {
    let color = if ok {
        egui::Color32::from_rgb(74, 222, 128)
    } else if warning {
        egui::Color32::from_rgb(250, 204, 21)
    } else {
        egui::Color32::from_rgb(248, 113, 113)
    };
    ui.colored_label(color, "●");
}
