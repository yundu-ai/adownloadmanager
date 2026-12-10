//! Cross-platform OS completion notifications with clickable open/folder actions.

use std::path::Path;

use crate::os::{spawn_detached, PlatformError};

pub(crate) fn send_completion_notification(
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
        use crate::os::{OsPlatform, RealOsPlatform};
        use std::process::Command;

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
