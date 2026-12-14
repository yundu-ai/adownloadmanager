use std::path::Path;
use std::sync::Mutex;

use crate::antivirus::AntivirusPreset;
use crate::os::{BrowserKind, FfmpegInfo, OsPlatform, PlatformAction, PlatformError, PowerAction};
use crate::wake_timer::WakeTimerStatus;

/// In-memory fake implementation of `OsPlatform` for side-effect-free automated tests.
#[derive(Debug, Default)]
pub struct FakeOsPlatform {
    actions: Mutex<Vec<PlatformAction>>,
    power_actions: Mutex<Vec<(PowerAction, bool)>>,
    scheduled_wakes: Mutex<Vec<i64>>,
    wake_cancellations: Mutex<usize>,
    ffmpeg: Mutex<Option<FfmpegInfo>>,
    antivirus_presets: Mutex<Vec<AntivirusPreset>>,
    autostart: Mutex<bool>,
    installed_hosts: Mutex<Vec<BrowserKind>>,
}

impl FakeOsPlatform {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn actions(&self) -> Vec<PlatformAction> {
        self.actions.lock().unwrap().clone()
    }

    pub fn recorded_power_actions(&self) -> Vec<(PowerAction, bool)> {
        self.power_actions.lock().unwrap().clone()
    }

    pub fn scheduled_wake_timers(&self) -> Vec<i64> {
        self.scheduled_wakes.lock().unwrap().clone()
    }

    pub fn wake_timer_cancellations(&self) -> usize {
        *self.wake_cancellations.lock().unwrap()
    }

    pub fn set_ffmpeg(&self, info: Option<FfmpegInfo>) {
        *self.ffmpeg.lock().unwrap() = info;
    }

    pub fn set_antivirus_presets(&self, presets: Vec<AntivirusPreset>) {
        *self.antivirus_presets.lock().unwrap() = presets;
    }
}

impl OsPlatform for FakeOsPlatform {
    fn open_file(&self, path: &Path) -> Result<(), PlatformError> {
        self.actions
            .lock()
            .unwrap()
            .push(PlatformAction::OpenFile(path.to_path_buf()));
        Ok(())
    }

    fn open_url(&self, url: &str) -> Result<(), PlatformError> {
        self.actions
            .lock()
            .unwrap()
            .push(PlatformAction::OpenUrl(url.to_string()));
        Ok(())
    }

    fn reveal_in_folder(&self, path: &Path) -> Result<(), PlatformError> {
        self.actions
            .lock()
            .unwrap()
            .push(PlatformAction::RevealInFolder(path.to_path_buf()));
        Ok(())
    }

    fn copy_to_clipboard(&self, text: &str) -> Result<(), PlatformError> {
        self.actions
            .lock()
            .unwrap()
            .push(PlatformAction::CopyClipboard(text.to_string()));
        Ok(())
    }

    fn notify(&self, title: &str, body: &str) -> Result<(), PlatformError> {
        self.actions.lock().unwrap().push(PlatformAction::Notify {
            title: title.to_string(),
            body: body.to_string(),
        });
        Ok(())
    }

    fn notify_completion(
        &self,
        title: &str,
        body: &str,
        sound: bool,
        target_path: Option<&Path>,
    ) -> Result<(), PlatformError> {
        self.actions
            .lock()
            .unwrap()
            .push(PlatformAction::NotifyCompletion {
                title: title.to_string(),
                body: body.to_string(),
                sound,
                target_path: target_path.map(Path::to_path_buf),
            });
        Ok(())
    }

    fn set_autostart(&self, enabled: bool, executable: &Path) -> Result<(), PlatformError> {
        *self.autostart.lock().unwrap() = enabled;
        self.actions
            .lock()
            .unwrap()
            .push(PlatformAction::SetAutostart {
                enabled,
                executable: executable.to_path_buf(),
            });
        Ok(())
    }

    fn is_autostart_enabled(&self) -> bool {
        *self.autostart.lock().unwrap()
    }

    fn install_native_host(
        &self,
        browser: BrowserKind,
        manifest_path: &Path,
    ) -> Result<(), PlatformError> {
        {
            let mut hosts = self.installed_hosts.lock().unwrap();
            if !hosts.contains(&browser) {
                hosts.push(browser);
            }
        }
        self.actions
            .lock()
            .unwrap()
            .push(PlatformAction::InstallNativeHost {
                browser,
                manifest_path: manifest_path.to_path_buf(),
            });
        Ok(())
    }

    fn uninstall_native_host(&self, browser: BrowserKind) -> Result<(), PlatformError> {
        self.installed_hosts
            .lock()
            .unwrap()
            .retain(|b| *b != browser);
        self.actions
            .lock()
            .unwrap()
            .push(PlatformAction::UninstallNativeHost { browser });
        Ok(())
    }

    fn is_native_host_installed(&self, browser: BrowserKind) -> bool {
        self.installed_hosts.lock().unwrap().contains(&browser)
    }

    fn power_action(&self, action: PowerAction) -> Result<(), PlatformError> {
        self.power_action_with_options(action, false)
    }

    fn power_action_with_options(
        &self,
        action: PowerAction,
        force: bool,
    ) -> Result<(), PlatformError> {
        self.power_actions.lock().unwrap().push((action, force));
        self.actions
            .lock()
            .unwrap()
            .push(PlatformAction::Power(action));
        Ok(())
    }

    fn schedule_wake_timer(&self, wake_at_unix_secs: i64) -> Result<WakeTimerStatus, String> {
        self.scheduled_wakes.lock().unwrap().push(wake_at_unix_secs);
        self.actions
            .lock()
            .unwrap()
            .push(PlatformAction::ScheduleWakeTimer { wake_at_unix_secs });
        Ok(WakeTimerStatus::Scheduled { wake_at_unix_secs })
    }

    fn cancel_wake_timer(&self) -> Result<(), String> {
        *self.wake_cancellations.lock().unwrap() += 1;
        self.actions
            .lock()
            .unwrap()
            .push(PlatformAction::CancelWakeTimer);
        Ok(())
    }

    fn detect_ffmpeg(&self, _override_path: Option<&Path>) -> Option<FfmpegInfo> {
        self.ffmpeg.lock().unwrap().clone()
    }

    fn detect_antivirus_presets(&self) -> Vec<AntivirusPreset> {
        self.antivirus_presets.lock().unwrap().clone()
    }

    fn launch_gui(&self) -> Result<(), PlatformError> {
        self.actions.lock().unwrap().push(PlatformAction::LaunchGui);
        Ok(())
    }
}
