use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;
use thiserror::Error;

pub use crate::antivirus::AntivirusPreset;
use crate::antivirus::detect_antivirus_presets_real;
use crate::wake_timer::{
    cancel_wake_timer_real, platform_wake_timer_capability_note, schedule_wake_timer_real,
    WakeTimerStatus,
};

#[derive(Debug, Error)]
pub enum PlatformError {
    #[error("platform I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("platform operation failed: {0}")]
    Command(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrowserKind {
    Chrome,
    Edge,
    Brave,
    Opera,
    Firefox,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerAction {
    ExitApp,
    Sleep,
    Shutdown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FfmpegInfo {
    pub path: PathBuf,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlatformAction {
    OpenFile(PathBuf),
    OpenUrl(String),
    RevealInFolder(PathBuf),
    CopyClipboard(String),
    Notify {
        title: String,
        body: String,
    },
    NotifyCompletion {
        title: String,
        body: String,
        sound: bool,
        target_path: Option<PathBuf>,
    },
    SetAutostart { enabled: bool, executable: PathBuf },
    InstallNativeHost { browser: BrowserKind, manifest_path: PathBuf },
    UninstallNativeHost { browser: BrowserKind },
    Power(PowerAction),
    ScheduleWakeTimer { wake_at_unix_secs: i64 },
    CancelWakeTimer,
    LaunchGui,
}

pub trait OsPlatform: Send + Sync {
    fn open_file(&self, path: &Path) -> Result<(), PlatformError>;
    fn open_url(&self, url: &str) -> Result<(), PlatformError> {
        self.open_file(Path::new(url))
    }
    fn reveal_in_folder(&self, path: &Path) -> Result<(), PlatformError>;
    fn copy_to_clipboard(&self, text: &str) -> Result<(), PlatformError> {
        let _ = text;
        Ok(())
    }
    fn notify(&self, title: &str, body: &str) -> Result<(), PlatformError>;
    fn notify_completion(
        &self,
        title: &str,
        body: &str,
        sound: bool,
        target_path: Option<&Path>,
    ) -> Result<(), PlatformError> {
        let _ = (sound, target_path);
        self.notify(title, body)
    }
    fn set_autostart(&self, enabled: bool, executable: &Path) -> Result<(), PlatformError>;
    fn is_autostart_enabled(&self) -> bool {
        false
    }
    fn install_native_host(
        &self,
        browser: BrowserKind,
        manifest_path: &Path,
    ) -> Result<(), PlatformError>;
    fn install_native_host_for_extension(
        &self,
        browser: BrowserKind,
        manifest_path: &Path,
        _chrome_ext_id: Option<&str>,
    ) -> Result<(), PlatformError> {
        self.install_native_host(browser, manifest_path)
    }
    fn uninstall_native_host(&self, browser: BrowserKind) -> Result<(), PlatformError>;
    fn is_native_host_installed(&self, browser: BrowserKind) -> bool {
        let _ = browser;
        false
    }
    fn power_action(&self, action: PowerAction) -> Result<(), PlatformError>;
    fn power_action_with_options(
        &self,
        action: PowerAction,
        force: bool,
    ) -> Result<(), PlatformError> {
        let _ = force;
        self.power_action(action)
    }
    fn schedule_wake_timer(&self, wake_at_unix_secs: i64) -> Result<WakeTimerStatus, String> {
        let _ = wake_at_unix_secs;
        Ok(WakeTimerStatus::RequiresPrivilege {
            note: self.wake_timer_capability_note(),
        })
    }
    fn cancel_wake_timer(&self) -> Result<(), String> {
        Ok(())
    }
    fn wake_timer_capability_note(&self) -> String {
        platform_wake_timer_capability_note()
    }
    fn detect_ffmpeg(&self, override_path: Option<&Path>) -> Option<FfmpegInfo>;
    fn detect_antivirus_presets(&self) -> Vec<AntivirusPreset> {
        Vec::new()
    }
    fn launch_gui(&self) -> Result<(), PlatformError> {
        Ok(())
    }
}

#[derive(Debug, Default, Clone)]
pub struct RealOsPlatform;

impl OsPlatform for RealOsPlatform {
    fn open_file(&self, path: &Path) -> Result<(), PlatformError> {
        #[cfg(target_os = "windows")]
        {
            spawn_detached("cmd", &["/C", "start", "", &path.display().to_string()])
        }
        #[cfg(target_os = "macos")]
        {
            spawn_detached("open", &[&path.display().to_string()])
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            spawn_detached("xdg-open", &[&path.display().to_string()])
        }
    }

    fn reveal_in_folder(&self, path: &Path) -> Result<(), PlatformError> {
        #[cfg(target_os = "windows")]
        {
            let arg = format!("/select,{}", path.display());
            spawn_detached("explorer", &[&arg])
        }
        #[cfg(target_os = "macos")]
        {
            spawn_detached("open", &["-R", &path.display().to_string()])
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let dir = path.parent().unwrap_or(path);
            spawn_detached("xdg-open", &[&dir.display().to_string()])
        }
    }

    fn open_url(&self, url: &str) -> Result<(), PlatformError> {
        #[cfg(target_os = "windows")]
        {
            spawn_detached("rundll32", &["url.dll,FileProtocolHandler", url])
        }
        #[cfg(target_os = "macos")]
        {
            spawn_detached("open", &[url])
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            spawn_detached("xdg-open", &[url])
        }
    }

    fn copy_to_clipboard(&self, text: &str) -> Result<(), PlatformError> {
        use std::io::Write;
        use std::process::Stdio;
        #[cfg(target_os = "macos")]
        let (prog, args): (&str, &[&str]) = ("pbcopy", &[]);
        #[cfg(target_os = "windows")]
        let (prog, args): (&str, &[&str]) = ("clip", &[]);
        #[cfg(all(unix, not(target_os = "macos")))]
        let (prog, args): (&str, &[&str]) = ("xclip", &["-selection", "clipboard"]);

        let mut child = Command::new(prog)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        let _ = child.wait();
        Ok(())
    }

    fn notify(&self, title: &str, body: &str) -> Result<(), PlatformError> {
        self.notify_completion(title, body, true, None)
    }

    fn notify_completion(
        &self,
        title: &str,
        body: &str,
        sound: bool,
        target_path: Option<&Path>,
    ) -> Result<(), PlatformError> {
        crate::notify::send_completion_notification(title, body, sound, target_path)
    }

    fn set_autostart(&self, enabled: bool, executable: &Path) -> Result<(), PlatformError> {
        #[cfg(target_os = "windows")]
        {
            let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
            if enabled {
                let val = format!("\"{}\" serve", executable.display());
                run_checked("reg", &["add", key, "/v", "ADM", "/t", "REG_SZ", "/d", &val, "/f"])
            } else {
                let _ = run_checked("reg", &["delete", key, "/v", "ADM", "/f"]);
                Ok(())
            }
        }
        #[cfg(target_os = "macos")]
        {
            let path = crate::setup::autostart_file_path(
                crate::setup::TargetOs::MacOs,
                &crate::setup::user_home_dir(),
            )
            .unwrap();
            if enabled {
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(&path, crate::setup::build_macos_launch_agent_plist(executable))?;
            } else if path.exists() {
                std::fs::remove_file(&path)?;
            }
            Ok(())
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let path = crate::setup::autostart_file_path(
                crate::setup::TargetOs::Linux,
                &crate::setup::user_home_dir(),
            )
            .unwrap();
            if enabled {
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(&path, crate::setup::build_linux_autostart_desktop(executable))?;
            } else if path.exists() {
                std::fs::remove_file(&path)?;
            }
            Ok(())
        }
    }

    fn is_autostart_enabled(&self) -> bool {
        #[cfg(target_os = "windows")]
        {
            let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
            run_checked("reg", &["query", key, "/v", "ADM"]).is_ok()
        }
        #[cfg(not(target_os = "windows"))]
        {
            crate::setup::autostart_file_path(
                crate::setup::TargetOs::current(),
                &crate::setup::user_home_dir(),
            )
            .is_some_and(|p| p.exists())
        }
    }

    fn install_native_host(
        &self,
        browser: BrowserKind,
        manifest_path: &Path,
    ) -> Result<(), PlatformError> {
        self.install_native_host_for_extension(browser, manifest_path, None)
    }

    fn install_native_host_for_extension(
        &self,
        browser: BrowserKind,
        manifest_path: &Path,
        chrome_ext_id: Option<&str>,
    ) -> Result<(), PlatformError> {
        let host_exe = crate::setup::resolve_native_host_executable();
        let json = crate::setup::build_native_host_manifest_json(browser, &host_exe, chrome_ext_id);
        if let Some(parent) = manifest_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(manifest_path, json)?;
        #[cfg(target_os = "windows")]
        {
            let key = crate::setup::windows_native_host_reg_key(browser);
            let path_str = manifest_path.display().to_string();
            run_checked("reg", &["add", &key, "/ve", "/t", "REG_SZ", "/d", &path_str, "/f"])?;
        }
        Ok(())
    }

    fn uninstall_native_host(&self, browser: BrowserKind) -> Result<(), PlatformError> {
        let manifest_path = crate::setup::current_native_host_manifest_path(browser);
        if manifest_path.exists() {
            let _ = std::fs::remove_file(&manifest_path);
        }
        #[cfg(target_os = "windows")]
        {
            let key = crate::setup::windows_native_host_reg_key(browser);
            let _ = run_checked("reg", &["delete", &key, "/f"]);
        }
        Ok(())
    }

    fn is_native_host_installed(&self, browser: BrowserKind) -> bool {
        let manifest_path = crate::setup::current_native_host_manifest_path(browser);
        if !manifest_path.exists() {
            return false;
        }
        #[cfg(target_os = "windows")]
        {
            let key = crate::setup::windows_native_host_reg_key(browser);
            run_checked("reg", &["query", &key]).is_ok()
        }
        #[cfg(not(target_os = "windows"))]
        {
            true
        }
    }

    fn power_action(&self, action: PowerAction) -> Result<(), PlatformError> {
        self.power_action_with_options(action, false)
    }

    fn power_action_with_options(
        &self,
        action: PowerAction,
        force: bool,
    ) -> Result<(), PlatformError> {
        match action {
            PowerAction::ExitApp => Ok(()),
            PowerAction::Sleep => {
                #[cfg(target_os = "windows")]
                {
                    let _ = force;
                    spawn_detached("rundll32.exe", &["powrprof.dll,SetSuspendState", "0,1,0"])
                }
                #[cfg(target_os = "macos")]
                {
                    let _ = force;
                    spawn_detached("pmset", &["sleepnow"])
                }
                #[cfg(all(unix, not(target_os = "macos")))]
                {
                    let _ = force;
                    spawn_detached("systemctl", &["suspend"])
                }
            }
            PowerAction::Shutdown => {
                #[cfg(target_os = "windows")]
                {
                    spawn_detached("shutdown", crate::wake_timer::windows_shutdown_args(force))
                }
                #[cfg(target_os = "macos")]
                {
                    let _ = force;
                    spawn_detached(
                        "osascript",
                        &["-e", "tell application \"System Events\" to shut down"],
                    )
                }
                #[cfg(all(unix, not(target_os = "macos")))]
                {
                    let args: &[&str] = if force {
                        &["poweroff", "-i"]
                    } else {
                        &["poweroff"]
                    };
                    spawn_detached("systemctl", args)
                }
            }
        }
    }

    fn schedule_wake_timer(&self, wake_at_unix_secs: i64) -> Result<WakeTimerStatus, String> {
        schedule_wake_timer_real(wake_at_unix_secs)
    }

    fn cancel_wake_timer(&self) -> Result<(), String> {
        cancel_wake_timer_real()
    }

    fn detect_ffmpeg(&self, override_path: Option<&Path>) -> Option<FfmpegInfo> {
        let bin = override_path
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("ffmpeg"));
        let mut cmd = Command::new(&bin);
        cmd.arg("-version");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let out = cmd.output().ok()?;
        if !out.status.success() {
            return None;
        }
        let first_line = String::from_utf8_lossy(&out.stdout)
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        Some(FfmpegInfo {
            path: bin,
            version: first_line,
        })
    }

    fn detect_antivirus_presets(&self) -> Vec<AntivirusPreset> {
        detect_antivirus_presets_real()
    }

    fn launch_gui(&self) -> Result<(), PlatformError> {
        let _ = crate::process::spawn_sibling_gui();
        Ok(())
    }
}

pub(crate) fn spawn_detached(program: &str, args: &[&str]) -> Result<(), PlatformError> {
    use std::process::Stdio;
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.spawn()?;
    Ok(())
}

#[cfg(target_os = "windows")]
fn run_checked(program: &str, args: &[&str]) -> Result<(), PlatformError> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x0800_0000);
    let out = cmd.output()?;
    if out.status.success() {
        Ok(())
    } else {
        Err(PlatformError::Command(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ))
    }
}
