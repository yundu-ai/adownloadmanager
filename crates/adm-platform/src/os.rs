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
    LaunchGui,
}

pub trait OsPlatform: Send + Sync {
    fn open_file(&self, path: &Path) -> Result<(), PlatformError>;
    fn reveal_in_folder(&self, path: &Path) -> Result<(), PlatformError>;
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
    fn install_native_host(
        &self,
        browser: BrowserKind,
        manifest_path: &Path,
    ) -> Result<(), PlatformError>;
    fn uninstall_native_host(&self, browser: BrowserKind) -> Result<(), PlatformError>;
    fn power_action(&self, action: PowerAction) -> Result<(), PlatformError>;
    fn detect_ffmpeg(&self, override_path: Option<&Path>) -> Option<FfmpegInfo>;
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
        #[cfg(target_os = "macos")]
        {
            let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
            let sound_clause = if sound { " sound name \"Glass\"" } else { "" };
            let script = format!(
                "display notification \"{}\" with title \"{}\"{}",
                esc(body),
                esc(title),
                sound_clause
            );
            let _ = target_path;
            spawn_detached("osascript", &["-e", &script])
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let _ = target_path;
            let res = spawn_detached("notify-send", &[title, body]);
            if sound {
                let _ = spawn_detached("canberra-gtk-play", &["-i", "complete"]);
            }
            res
        }
        #[cfg(target_os = "windows")]
        {
            let xml_esc = |s: &str| {
                s.replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;")
                    .replace('"', "&quot;")
                    .replace('\'', "&apos;")
            };
            let audio_xml = if sound {
                ""
            } else {
                "<audio silent=\"true\"/>"
            };
            let launch_attr = target_path
                .map(|p| {
                    let uri = format!("file:///{}", p.display().to_string().replace('\\', "/"));
                    format!(" activationType=\"protocol\" launch=\"{}\"", xml_esc(&uri))
                })
                .unwrap_or_default();
            let ps = format!(
                "[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null; \
                 $xml = New-Object Windows.Data.Xml.Dom.XmlDocument; \
                 $xml.LoadXml('<toast{launch_attr}><visual><binding template=\"ToastText02\"><text id=\"1\">{}</text><text id=\"2\">{}</text></binding></visual>{audio_xml}</toast>'); \
                 [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('ADM').Show([Windows.UI.Notifications.ToastNotification]::new($xml));",
                xml_esc(title),
                xml_esc(body),
            );
            spawn_detached(
                "powershell",
                &["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps],
            )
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

    fn power_action(&self, _action: PowerAction) -> Result<(), PlatformError> {
        Err(PlatformError::Command(
            "power actions are wired in ticket 17".into(),
        ))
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

    fn launch_gui(&self) -> Result<(), PlatformError> {
        let _ = crate::process::spawn_sibling_gui();
        Ok(())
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

    fn launch_gui(&self) -> Result<(), PlatformError> {
        self.actions.lock().unwrap().push(PlatformAction::LaunchGui);
        Ok(())
    }
}
