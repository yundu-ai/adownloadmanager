use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;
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
            // Prefer `terminal-notifier` when available so clicking the notification opens the file/folder.
            if let Some(target) = target_path {
                let uri = path_to_file_uri(target);
                let mut args = vec!["-title", title, "-message", body, "-open", &uri];
                if sound {
                    args.extend(["-sound", "Glass"]);
                }
                if spawn_detached("terminal-notifier", &args).is_ok() {
                    return Ok(());
                }
            }
            let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
            let sound_clause = if sound { " sound name \"Glass\"" } else { "" };
            let script = format!(
                "display notification \"{}\" with title \"{}\"{}",
                esc(body),
                esc(title),
                sound_clause
            );
            spawn_detached("osascript", &["-e", &script])
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            if sound {
                let _ = spawn_detached("canberra-gtk-play", &["-i", "complete"]);
            }
            if let Some(target) = target_path.map(Path::to_path_buf) {
                let title_owned = title.to_string();
                let body_owned = body.to_string();
                std::thread::spawn(move || {
                    let out = Command::new("notify-send")
                        .args([
                            "--action=open=Open File",
                            "--action=folder=Open Folder",
                            "--wait",
                            &title_owned,
                            &body_owned,
                        ])
                        .output();
                    match out {
                        Ok(o) if o.status.success() => {
                            let choice = String::from_utf8_lossy(&o.stdout);
                            match choice.trim() {
                                "open" => {
                                    let _ = RealOsPlatform.open_file(&target);
                                }
                                "folder" => {
                                    let _ = RealOsPlatform.reveal_in_folder(&target);
                                }
                                _ => {}
                            }
                        }
                        _ => {
                            let _ = spawn_detached("notify-send", &[&title_owned, &body_owned]);
                        }
                    }
                });
                Ok(())
            } else {
                spawn_detached("notify-send", &[title, body])
            }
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
            let (launch_attr, actions_xml) = match target_path {
                Some(p) => {
                    let file_uri = xml_esc(&path_to_file_uri(p));
                    let dir_uri = xml_esc(&path_to_file_uri(p.parent().unwrap_or(p)));
                    (
                        format!(" activationType=\"protocol\" launch=\"{file_uri}\""),
                        format!(
                            "<actions><action content=\"Open File\" activationType=\"protocol\" arguments=\"{file_uri}\"/><action content=\"Open Folder\" activationType=\"protocol\" arguments=\"{dir_uri}\"/></actions>"
                        ),
                    )
                }
                None => (String::new(), String::new()),
            };
            // Use the registered Windows PowerShell AppUserModelID so Win10/11 always delivers the toast.
            const PS_AUMID: &str =
                r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe";
            let ps = format!(
                "[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null; \
                 $xml = New-Object Windows.Data.Xml.Dom.XmlDocument; \
                 $xml.LoadXml('<toast{launch_attr}><visual><binding template=\"ToastText02\"><text id=\"1\">{}</text><text id=\"2\">{}</text></binding></visual>{actions_xml}{audio_xml}</toast>'); \
                 [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('{PS_AUMID}').Show([Windows.UI.Notifications.ToastNotification]::new($xml));",
                xml_esc(title),
                xml_esc(body),
            );
            spawn_detached(
                "powershell",
                &["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps],
            )
        }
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
        match action {
            PowerAction::ExitApp => Ok(()),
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
                    spawn_detached(
                        "osascript",
                        &["-e", "tell application \"System Events\" to shut down"],
                    )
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

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn path_to_file_uri(path: &Path) -> String {
    let raw = path.display().to_string().replace('\\', "/");
    let mut encoded = String::with_capacity(raw.len() + 12);
    encoded.push_str("file://");
    if !raw.starts_with('/') {
        encoded.push('/');
    }
    for b in raw.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' | b':' => {
                encoded.push(b as char);
            }
            other => encoded.push_str(&format!("%{other:02X}")),
        }
    }
    encoded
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
