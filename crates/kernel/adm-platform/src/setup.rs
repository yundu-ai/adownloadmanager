use std::path::{Path, PathBuf};

use crate::os::BrowserKind;

pub const NATIVE_HOST_NAME: &str = "com.adm.downloader";
pub const DEFAULT_FIREFOX_EXT_ID: &str = "adm@adownloadmanager.local";
pub const DEFAULT_CHROME_EXT_ID: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetOs {
    Windows,
    MacOs,
    Linux,
}

impl TargetOs {
    pub fn current() -> Self {
        #[cfg(target_os = "windows")]
        {
            Self::Windows
        }
        #[cfg(target_os = "macos")]
        {
            Self::MacOs
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            Self::Linux
        }
    }
}

pub fn all_browsers() -> [BrowserKind; 5] {
    [
        BrowserKind::Chrome,
        BrowserKind::Edge,
        BrowserKind::Brave,
        BrowserKind::Opera,
        BrowserKind::Firefox,
    ]
}

pub fn parse_browser_kind(name: &str) -> Option<BrowserKind> {
    match name.trim().to_ascii_lowercase().as_str() {
        "chrome" => Some(BrowserKind::Chrome),
        "edge" => Some(BrowserKind::Edge),
        "brave" => Some(BrowserKind::Brave),
        "opera" => Some(BrowserKind::Opera),
        "firefox" => Some(BrowserKind::Firefox),
        _ => None,
    }
}

pub fn browser_slug(browser: BrowserKind) -> &'static str {
    match browser {
        BrowserKind::Chrome => "chrome",
        BrowserKind::Edge => "edge",
        BrowserKind::Brave => "brave",
        BrowserKind::Opera => "opera",
        BrowserKind::Firefox => "firefox",
    }
}

/// Compute the Native Messaging Host manifest file path for any `(TargetOs, BrowserKind)`.
pub fn native_host_manifest_path(
    os: TargetOs,
    browser: BrowserKind,
    home: &Path,
    local_app_data: &Path,
) -> PathBuf {
    let filename = format!("{NATIVE_HOST_NAME}.json");
    match os {
        TargetOs::Windows => local_app_data
            .join("ADM")
            .join("native-messaging")
            .join(browser_slug(browser))
            .join(filename),
        TargetOs::MacOs => {
            let base = home.join("Library").join("Application Support");
            match browser {
                BrowserKind::Chrome => base
                    .join("Google")
                    .join("Chrome")
                    .join("NativeMessagingHosts")
                    .join(filename),
                BrowserKind::Edge => base
                    .join("Microsoft Edge")
                    .join("NativeMessagingHosts")
                    .join(filename),
                BrowserKind::Brave => base
                    .join("BraveSoftware")
                    .join("Brave-Browser")
                    .join("NativeMessagingHosts")
                    .join(filename),
                BrowserKind::Opera => base
                    .join("com.operasoftware.Opera")
                    .join("NativeMessagingHosts")
                    .join(filename),
                BrowserKind::Firefox => base
                    .join("Mozilla")
                    .join("NativeMessagingHosts")
                    .join(filename),
            }
        }
        TargetOs::Linux => match browser {
            BrowserKind::Chrome => home
                .join(".config")
                .join("google-chrome")
                .join("NativeMessagingHosts")
                .join(filename),
            BrowserKind::Edge => home
                .join(".config")
                .join("microsoft-edge")
                .join("NativeMessagingHosts")
                .join(filename),
            BrowserKind::Brave => home
                .join(".config")
                .join("BraveSoftware")
                .join("Brave-Browser")
                .join("NativeMessagingHosts")
                .join(filename),
            BrowserKind::Opera => home
                .join(".config")
                .join("opera")
                .join("NativeMessagingHosts")
                .join(filename),
            BrowserKind::Firefox => home
                .join(".mozilla")
                .join("native-messaging-hosts")
                .join(filename),
        },
    }
}

/// Windows HKCU registry key path for Native Messaging Host registration.
///
/// Note on Opera for Windows: Opera (Chromium-based) checks both its Opera Stable key
/// (`HKCU\Software\Opera Software\Opera Stable\NativeMessagingHosts\<name>`) and Chrome's
/// shared key (`HKCU\Software\Google\Chrome\NativeMessagingHosts\<name>`). Registering Opera
/// under its dedicated Opera Stable key keeps Opera install/uninstall isolated from Chrome.
pub fn windows_native_host_reg_key(browser: BrowserKind) -> String {
    match browser {
        BrowserKind::Chrome => {
            format!(r"HKCU\Software\Google\Chrome\NativeMessagingHosts\{NATIVE_HOST_NAME}")
        }
        BrowserKind::Edge => {
            format!(r"HKCU\Software\Microsoft\Edge\NativeMessagingHosts\{NATIVE_HOST_NAME}")
        }
        BrowserKind::Brave => {
            format!(r"HKCU\Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\{NATIVE_HOST_NAME}")
        }
        BrowserKind::Opera => {
            format!(r"HKCU\Software\Opera Software\Opera Stable\NativeMessagingHosts\{NATIVE_HOST_NAME}")
        }
        BrowserKind::Firefox => {
            format!(r"HKCU\Software\Mozilla\NativeMessagingHosts\{NATIVE_HOST_NAME}")
        }
    }
}

/// Build the Native Messaging Host manifest JSON matching Chromium (`allowed_origins`) or Firefox (`allowed_extensions`).
pub fn build_native_host_manifest_json(
    browser: BrowserKind,
    native_host_exe: &Path,
    chrome_ext_id: Option<&str>,
) -> String {
    let exe_str = native_host_exe.display().to_string();
    let val = match browser {
        BrowserKind::Firefox => serde_json::json!({
            "name": NATIVE_HOST_NAME,
            "description": "ADM Native Messaging Host",
            "path": exe_str,
            "type": "stdio",
            "allowed_extensions": [DEFAULT_FIREFOX_EXT_ID],
        }),
        BrowserKind::Chrome | BrowserKind::Edge | BrowserKind::Brave | BrowserKind::Opera => {
            let ext_id = chrome_ext_id
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(DEFAULT_CHROME_EXT_ID);
            let origin = if ext_id.starts_with("chrome-extension://") {
                if ext_id.ends_with('/') {
                    ext_id.to_string()
                } else {
                    format!("{ext_id}/")
                }
            } else {
                format!("chrome-extension://{ext_id}/")
            };
            serde_json::json!({
                "name": NATIVE_HOST_NAME,
                "description": "ADM Native Messaging Host",
                "path": exe_str,
                "type": "stdio",
                "allowed_origins": [origin],
            })
        }
    };
    serde_json::to_string_pretty(&val).unwrap_or_default()
}

/// Compute the autostart file path on macOS (LaunchAgent) and Linux (XDG `.desktop`).
pub fn autostart_file_path(os: TargetOs, home: &Path) -> Option<PathBuf> {
    match os {
        TargetOs::Windows => None, // Uses HKCU Run registry key
        TargetOs::MacOs => Some(
            home.join("Library")
                .join("LaunchAgents")
                .join("com.adm.daemon.plist"),
        ),
        TargetOs::Linux => Some(
            home.join(".config")
                .join("autostart")
                .join("adm-daemon.desktop"),
        ),
    }
}

/// Generate macOS LaunchAgent `.plist` content for starting `adm-daemon serve` at login.
pub fn build_macos_launch_agent_plist(executable: &Path) -> String {
    let exe = executable
        .display()
        .to_string()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>com.adm.daemon</string>
    <key>ProgramArguments</key>
    <array>
        <string>{exe}</string>
        <string>serve</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>KeepAlive</key>
    <false/>
</dict>
</plist>
"#
    )
}

/// Generate Linux XDG `.desktop` autostart entry for `adm-daemon serve`.
pub fn build_linux_autostart_desktop(executable: &Path) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=ADM Download Daemon\nComment=A Download Manager Background Daemon\nExec=\"{}\" serve\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
        executable.display()
    )
}

pub fn user_home_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(p) = std::env::var_os("USERPROFILE") {
            return PathBuf::from(p);
        }
    }
    if let Some(h) = std::env::var_os("HOME") {
        return PathBuf::from(h);
    }
    std::env::temp_dir()
}

pub fn user_local_app_data_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(p) = std::env::var_os("LOCALAPPDATA") {
            return PathBuf::from(p);
        }
    }
    crate::paths::data_dir()
}

pub fn current_native_host_manifest_path(browser: BrowserKind) -> PathBuf {
    native_host_manifest_path(
        TargetOs::current(),
        browser,
        &user_home_dir(),
        &user_local_app_data_dir(),
    )
}

/// Locate the sibling `adm-native-host` executable next to the current process, falling back to executable name.
pub fn resolve_native_host_executable() -> PathBuf {
    let bin = crate::paths::exe_name("adm-native-host");
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            return dir.join(&bin);
        }
    }
    PathBuf::from(bin)
}
