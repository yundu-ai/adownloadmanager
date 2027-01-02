use adm_ipc::{
    AntivirusPresetDto, Envelope, HealthDiagnosticsDto, MessageBody, NativeHostStatusDto,
};
use adm_platform::{
    all_browsers, browser_slug, current_native_host_manifest_path, parse_browser_kind, BrowserKind,
};
use std::path::PathBuf;
use tracing::warn;

use crate::manager::DownloadManager;

const FFMPEG_OK_NOTE: &str =
    "FFmpeg detected: full lossless remux enabled for HEVC/VP9/AV1/MKV/WebM/FLV/subtitles in addition to built-in pure-Rust H.264 TS/fMP4.";
const FFMPEG_MISSING_NOTE: &str =
    "FFmpeg not found: basic H.264 MPEG-TS & standard fMP4 streams still work via built-in pure-Rust remuxer; install FFmpeg (or set its path) for HEVC/VP9/AV1/MKV/WebM/FLV or subtitles.";

impl DownloadManager {
    pub async fn collect_diagnostics(&self) -> HealthDiagnosticsDto {
        let cfg = self.settings().await;
        let override_ffmpeg = {
            let trimmed = cfg.ffmpeg_path.trim();
            (!trimmed.is_empty()).then(|| PathBuf::from(trimmed))
        };
        let ffmpeg = self.platform.detect_ffmpeg(override_ffmpeg.as_deref());

        let native_hosts = all_browsers()
            .into_iter()
            .map(|b| NativeHostStatusDto {
                browser: browser_slug(b).to_string(),
                installed: self.platform.is_native_host_installed(b),
                manifest_path: current_native_host_manifest_path(b).display().to_string(),
            })
            .collect();

        let antivirus_presets = self
            .platform
            .detect_antivirus_presets()
            .into_iter()
            .map(|p| AntivirusPresetDto {
                id: p.id,
                name: p.name,
                executable_path: p.executable_path.display().to_string(),
                args_template: p.args_template,
            })
            .collect();

        HealthDiagnosticsDto {
            daemon_ok: true,
            daemon_version: env!("CARGO_PKG_VERSION").to_string(),
            ws_ok: self.is_ws_listening(),
            ws_url: format!("ws://127.0.0.1:{}", self.ws_port),
            autostart_enabled: self.platform.is_autostart_enabled(),
            native_hosts,
            ffmpeg_available: ffmpeg.is_some(),
            ffmpeg_path: ffmpeg.as_ref().map(|f| f.path.display().to_string()),
            ffmpeg_version: ffmpeg.as_ref().map(|f| f.version.clone()),
            ffmpeg_capability_note: if ffmpeg.is_some() {
                FFMPEG_OK_NOTE.to_string()
            } else {
                FFMPEG_MISSING_NOTE.to_string()
            },
            antivirus_presets,
            wake_timer_note: Some(self.platform.wake_timer_capability_note()),
        }
    }

    pub async fn install_native_hosts(
        &self,
        browser_arg: &str,
        extension_id: Option<String>,
    ) -> Result<HealthDiagnosticsDto, String> {
        let targets = resolve_browser_targets(browser_arg)?;
        let ext_id = {
            let mut cfg = self.settings.write().await;
            if let Some(id) = extension_id
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
            {
                cfg.chrome_extension_id = id.clone();
                let _ = self.store.save_settings(&cfg);
                Some(id)
            } else {
                let saved = cfg.chrome_extension_id.trim();
                (!saved.is_empty()).then(|| saved.to_string())
            }
        };
        if ext_id.is_none() && targets.iter().any(|b| *b != BrowserKind::Firefox) {
            return Err(
                "Chromium extension ID is required to install the native host for Chrome, Edge, Brave or Opera; open the browser's extensions page and enter ADM's 32-character extension ID".to_string(),
            );
        }

        for browser in targets {
            let manifest_path = current_native_host_manifest_path(browser);
            self.platform
                .install_native_host_for_extension(browser, &manifest_path, ext_id.as_deref())
                .map_err(|e| format!("failed to install {} native host: {e}", browser_slug(browser)))?;
        }
        let report = self.collect_diagnostics().await;
        self.broadcast_diagnostics(&report);
        Ok(report)
    }

    pub async fn uninstall_native_hosts(
        &self,
        browser_arg: &str,
    ) -> Result<HealthDiagnosticsDto, String> {
        let targets = resolve_browser_targets(browser_arg)?;
        for browser in targets {
            self.platform
                .uninstall_native_host(browser)
                .map_err(|e| format!("failed to uninstall {} native host: {e}", browser_slug(browser)))?;
        }
        let report = self.collect_diagnostics().await;
        self.broadcast_diagnostics(&report);
        Ok(report)
    }

    pub async fn set_autostart_enabled(&self, enabled: bool) -> Result<HealthDiagnosticsDto, String> {
        let daemon_exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("adm-daemon"));
        self.platform
            .set_autostart(enabled, &daemon_exe)
            .map_err(|e| e.to_string())?;
        {
            let mut cfg = self.settings.write().await;
            cfg.autostart_enabled = enabled;
            if let Err(e) = self.store.save_settings(&cfg) {
                warn!(error = %e, "failed to persist autostart_enabled setting");
            }
        }
        let report = self.collect_diagnostics().await;
        self.broadcast_diagnostics(&report);
        Ok(report)
    }

    fn broadcast_diagnostics(&self, report: &HealthDiagnosticsDto) {
        let _ = self.events_tx.send(Envelope::request(
            self.next_seq(),
            MessageBody::DiagnosticsReport {
                report: report.clone(),
            },
        ));
    }
}

fn resolve_browser_targets(browser_arg: &str) -> Result<Vec<BrowserKind>, String> {
    let trimmed = browser_arg.trim().to_ascii_lowercase();
    if trimmed.is_empty() || trimmed == "all" {
        return Ok(all_browsers().to_vec());
    }
    parse_browser_kind(&trimmed)
        .map(|b| vec![b])
        .ok_or_else(|| {
            format!(
                "unsupported browser '{browser_arg}' (expected chrome|edge|brave|opera|firefox|all)"
            )
        })
}
