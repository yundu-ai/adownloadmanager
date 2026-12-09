use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use thiserror::Error;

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
    RevealInFolder(PathBuf),
    Notify { title: String, body: String },
    SetAutostart { enabled: bool, executable: PathBuf },
    InstallNativeHost { browser: BrowserKind, manifest_path: PathBuf },
    UninstallNativeHost { browser: BrowserKind },
    Power(PowerAction),
}

pub trait OsPlatform: Send + Sync {
    fn open_file(&self, path: &Path) -> Result<(), PlatformError>;
    fn reveal_in_folder(&self, path: &Path) -> Result<(), PlatformError>;
    fn notify(&self, title: &str, body: &str) -> Result<(), PlatformError>;
    fn set_autostart(&self, enabled: bool, executable: &Path) -> Result<(), PlatformError>;
    fn install_native_host(
        &self,
        browser: BrowserKind,
        manifest_path: &Path,
    ) -> Result<(), PlatformError>;
    fn uninstall_native_host(&self, browser: BrowserKind) -> Result<(), PlatformError>;
    fn power_action(&self, action: PowerAction) -> Result<(), PlatformError>;
    fn detect_ffmpeg(&self, override_path: Option<&Path>) -> Option<FfmpegInfo>;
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

    fn notify(&self, title: &str, body: &str) -> Result<(), PlatformError> {
        #[cfg(target_os = "macos")]
        {
            let script = format!(
                "display notification \"{}\" with title \"{}\"",
                body.replace('"', "'"),
                title.replace('"', "'")
            );
            spawn_detached("osascript", &["-e", &script])
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            spawn_detached("notify-send", &[title, body])
        }
        #[cfg(target_os = "windows")]
        {
            let _ = (title, body);
            Ok(())
        }
    }

    fn set_autostart(&self, _enabled: bool, _executable: &Path) -> Result<(), PlatformError> {
        Err(PlatformError::Command(
            "autostart management is wired in ticket 11".into(),
        ))
    }

    fn install_native_host(
        &self,
        _browser: BrowserKind,
        _manifest_path: &Path,
    ) -> Result<(), PlatformError> {
        Err(PlatformError::Command(
            "native host installation is wired in ticket 11".into(),
        ))
    }

    fn uninstall_native_host(&self, _browser: BrowserKind) -> Result<(), PlatformError> {
        Err(PlatformError::Command(
            "native host uninstallation is wired in ticket 11".into(),
        ))
    }

    fn power_action(&self, action: PowerAction) -> Result<(), PlatformError> {
        match action {
            PowerAction::ExitApp => std::process::exit(0),
            PowerAction::Sleep => {
                #[cfg(target_os = "windows")]
                {
                    spawn_detached("rundll32.exe", &["powrprof.dll,SetSuspendState", "0,1,0"])
                }
                #[cfg(target_os = "macos")]
                {
                    spawn_detached("pmset", &["sleepnow"])
                }
                #[cfg(all(unix, not(target_os = "macos")))]
                {
                    spawn_detached("systemctl", &["suspend"])
                }
            }
            PowerAction::Shutdown => {
                #[cfg(target_os = "windows")]
                {
                    spawn_detached("shutdown", &["/s", "/t", "0"])
                }
                #[cfg(target_os = "macos")]
                {
                    spawn_detached("osascript", &["-e", "tell app \"System Events\" to shut down"])
                }
                #[cfg(all(unix, not(target_os = "macos")))]
                {
                    spawn_detached("systemctl", &["poweroff"])
                }
            }
        }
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
}

fn spawn_detached(program: &str, args: &[&str]) -> Result<(), PlatformError> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.spawn()?;
    Ok(())
}

/// In-memory fake implementation of `OsPlatform` for side-effect-free automated tests.
#[derive(Debug, Default)]
pub struct FakeOsPlatform {
    actions: Mutex<Vec<PlatformAction>>,
    ffmpeg: Mutex<Option<FfmpegInfo>>,
}

impl FakeOsPlatform {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn actions(&self) -> Vec<PlatformAction> {
        self.actions.lock().unwrap().clone()
    }

    pub fn set_ffmpeg(&self, info: Option<FfmpegInfo>) {
        *self.ffmpeg.lock().unwrap() = info;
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

    fn reveal_in_folder(&self, path: &Path) -> Result<(), PlatformError> {
        self.actions
            .lock()
            .unwrap()
            .push(PlatformAction::RevealInFolder(path.to_path_buf()));
        Ok(())
    }

    fn notify(&self, title: &str, body: &str) -> Result<(), PlatformError> {
        self.actions.lock().unwrap().push(PlatformAction::Notify {
            title: title.to_string(),
            body: body.to_string(),
        });
        Ok(())
    }

    fn set_autostart(&self, enabled: bool, executable: &Path) -> Result<(), PlatformError> {
        self.actions
            .lock()
            .unwrap()
            .push(PlatformAction::SetAutostart {
                enabled,
                executable: executable.to_path_buf(),
            });
        Ok(())
    }

    fn install_native_host(
        &self,
        browser: BrowserKind,
        manifest_path: &Path,
    ) -> Result<(), PlatformError> {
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
        self.actions
            .lock()
            .unwrap()
            .push(PlatformAction::UninstallNativeHost { browser });
        Ok(())
    }

    fn power_action(&self, action: PowerAction) -> Result<(), PlatformError> {
        self.actions
            .lock()
            .unwrap()
            .push(PlatformAction::Power(action));
        Ok(())
    }

    fn detect_ffmpeg(&self, _override_path: Option<&Path>) -> Option<FfmpegInfo> {
        self.ffmpeg.lock().unwrap().clone()
    }
}
