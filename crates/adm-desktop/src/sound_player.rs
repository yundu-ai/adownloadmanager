#[cfg(test)]
#[path = "sound_player_tests.rs"]
mod tests;

use adm_ipc::SoundEventsSettings;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tracing::debug;

use crate::state::ApplyOutcome;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundEventKind {
    TaskComplete,
    TaskFailed,
    QueueComplete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltinSound {
    Default,
    Chime,
    Glass,
    SoftPing,
}

impl BuiltinSound {
    pub const ALL: &'static [Self] = &[Self::Default, Self::Chime, Self::Glass, Self::SoftPing];

    pub fn storage_value(self) -> &'static str {
        match self {
            Self::Default => "",
            Self::Chime => "builtin:chime",
            Self::Glass => "builtin:glass",
            Self::SoftPing => "builtin:soft_ping",
        }
    }

    pub fn from_storage(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("builtin:default") {
            return Some(Self::Default);
        }
        match trimmed.to_ascii_lowercase().as_str() {
            "builtin:chime" => Some(Self::Chime),
            "builtin:glass" => Some(Self::Glass),
            "builtin:soft_ping" => Some(Self::SoftPing),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedSound {
    Builtin {
        event: SoundEventKind,
        preset: BuiltinSound,
    },
    CustomFile(PathBuf),
}

/// Parse a persisted `sound_path` string into either a built-in sound preset or a custom file path.
pub fn resolve_sound_spec(event: SoundEventKind, raw_path: &str) -> ResolvedSound {
    if let Some(preset) = BuiltinSound::from_storage(raw_path) {
        ResolvedSound::Builtin { event, preset }
    } else {
        ResolvedSound::CustomFile(PathBuf::from(raw_path.trim()))
    }
}

fn macos_builtin_path(event: SoundEventKind, preset: BuiltinSound) -> &'static str {
    match preset {
        BuiltinSound::Default => match event {
            SoundEventKind::TaskComplete => "/System/Library/Sounds/Glass.aiff",
            SoundEventKind::TaskFailed => "/System/Library/Sounds/Basso.aiff",
            SoundEventKind::QueueComplete => "/System/Library/Sounds/Hero.aiff",
        },
        BuiltinSound::Chime => "/System/Library/Sounds/Hero.aiff",
        BuiltinSound::Glass => "/System/Library/Sounds/Glass.aiff",
        BuiltinSound::SoftPing => "/System/Library/Sounds/Ping.aiff",
    }
}

fn linux_builtin_ids(event: SoundEventKind, preset: BuiltinSound) -> (&'static str, &'static str) {
    match preset {
        BuiltinSound::Default => match event {
            SoundEventKind::TaskComplete => (
                "complete",
                "/usr/share/sounds/freedesktop/stereo/complete.oga",
            ),
            SoundEventKind::TaskFailed => (
                "dialog-error",
                "/usr/share/sounds/freedesktop/stereo/dialog-error.oga",
            ),
            SoundEventKind::QueueComplete => (
                "service-login",
                "/usr/share/sounds/freedesktop/stereo/message-new-instant.oga",
            ),
        },
        BuiltinSound::Chime => (
            "message-new-instant",
            "/usr/share/sounds/freedesktop/stereo/message-new-instant.oga",
        ),
        BuiltinSound::Glass => (
            "complete",
            "/usr/share/sounds/freedesktop/stereo/complete.oga",
        ),
        BuiltinSound::SoftPing => ("bell", "/usr/share/sounds/freedesktop/stereo/bell.oga"),
    }
}

fn windows_builtin_script(event: SoundEventKind, preset: BuiltinSound) -> String {
    match preset {
        BuiltinSound::Default => match event {
            SoundEventKind::TaskComplete => "[System.Media.SystemSounds]::Asterisk.Play()".into(),
            SoundEventKind::TaskFailed => "[System.Media.SystemSounds]::Hand.Play()".into(),
            SoundEventKind::QueueComplete => {
                "[System.Media.SystemSounds]::Exclamation.Play()".into()
            }
        },
        BuiltinSound::Chime => "[Console]::Beep(880,140); [Console]::Beep(1174,180)".into(),
        BuiltinSound::Glass => "[Console]::Beep(1046,160)".into(),
        BuiltinSound::SoftPing => "[Console]::Beep(660,120)".into(),
    }
}

fn escape_ps_single_quoted(raw: &str) -> String {
    raw.replace('\'', "''")
}

/// Build ordered platform playback command candidates `(program, args)` for non-blocking execution.
pub fn build_playback_candidates(
    spec: &ResolvedSound,
    target_os: &str,
) -> Vec<(String, Vec<String>)> {
    match target_os {
        "macos" => {
            let path = match spec {
                ResolvedSound::Builtin { event, preset } => {
                    macos_builtin_path(*event, *preset).to_string()
                }
                ResolvedSound::CustomFile(p) => p.display().to_string(),
            };
            vec![("afplay".to_string(), vec![path])]
        }
        "linux" => match spec {
            ResolvedSound::Builtin { event, preset } => {
                let (theme_id, oga_path) = linux_builtin_ids(*event, *preset);
                vec![
                    (
                        "canberra-gtk-play".to_string(),
                        vec!["-i".to_string(), theme_id.to_string()],
                    ),
                    ("paplay".to_string(), vec![oga_path.to_string()]),
                    ("aplay".to_string(), vec![oga_path.to_string()]),
                ]
            }
            ResolvedSound::CustomFile(p) => {
                let s = p.display().to_string();
                vec![
                    ("paplay".to_string(), vec![s.clone()]),
                    ("aplay".to_string(), vec![s.clone()]),
                    ("canberra-gtk-play".to_string(), vec!["-f".to_string(), s]),
                ]
            }
        },
        "windows" => {
            let script = match spec {
                ResolvedSound::Builtin { event, preset } => windows_builtin_script(*event, *preset),
                ResolvedSound::CustomFile(p) => {
                    let is_wav = p
                        .extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("wav"));
                    let escaped = escape_ps_single_quoted(&p.display().to_string());
                    if is_wav {
                        format!("(New-Object Media.SoundPlayer '{escaped}').PlaySync()")
                    } else {
                        "[System.Media.SystemSounds]::Asterisk.Play()".to_string()
                    }
                }
            };
            vec![(
                "powershell".to_string(),
                vec![
                    "-NoProfile".to_string(),
                    "-NonInteractive".to_string(),
                    "-WindowStyle".to_string(),
                    "Hidden".to_string(),
                    "-Command".to_string(),
                    script,
                ],
            )]
        }
        _ => Vec::new(),
    }
}

/// Pure event-to-sound planner consumed by both live app dispatch and unit tests.
pub fn collect_outcome_sound_triggers(
    settings: &SoundEventsSettings,
    outcome: &ApplyOutcome,
) -> Vec<(SoundEventKind, String)> {
    let mut triggers = Vec::new();
    if !outcome.completed_task_ids.is_empty() && settings.task_complete.enabled {
        triggers.push((
            SoundEventKind::TaskComplete,
            settings.task_complete.sound_path.clone(),
        ));
    }
    if !outcome.failed_task_ids.is_empty() && settings.task_failed.enabled {
        triggers.push((
            SoundEventKind::TaskFailed,
            settings.task_failed.sound_path.clone(),
        ));
    }
    if !outcome.completed_queue_ids.is_empty() && settings.queue_complete.enabled {
        triggers.push((
            SoundEventKind::QueueComplete,
            settings.queue_complete.sound_path.clone(),
        ));
    }
    triggers
}

/// Non-blocking fire-and-forget event sound playback (skipped under unit tests or `ADM_DISABLE_SOUND=1`).
pub fn play_sound_async(event: SoundEventKind, raw_path: &str) -> bool {
    if cfg!(test) || std::env::var("ADM_DISABLE_SOUND").is_ok_and(|v| v == "1") {
        return false;
    }
    let spec = resolve_sound_spec(event, raw_path);
    if let ResolvedSound::CustomFile(ref p) = spec {
        if !Path::new(p).exists() {
            debug!(path = %p.display(), "custom event sound file missing; falling back to built-in");
            let fallback = ResolvedSound::Builtin {
                event,
                preset: BuiltinSound::Default,
            };
            return spawn_candidates(build_playback_candidates(&fallback, std::env::consts::OS));
        }
    }
    let candidates = build_playback_candidates(&spec, std::env::consts::OS);
    spawn_candidates(candidates)
}

fn spawn_candidates(candidates: Vec<(String, Vec<String>)>) -> bool {
    if candidates.is_empty() {
        return false;
    }
    std::thread::spawn(move || {
        for (prog, args) in candidates {
            let mut cmd = Command::new(&prog);
            cmd.args(&args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
            if let Ok(status) = cmd.status() {
                if status.success() {
                    return;
                }
            }
        }
    });
    true
}

/// Dispatch all enabled sounds matching transitions recorded in `outcome`.
pub fn dispatch_outcome_sounds(settings: &SoundEventsSettings, outcome: &ApplyOutcome) {
    for (event, path) in collect_outcome_sound_triggers(settings, outcome) {
        let _ = play_sound_async(event, &path);
    }
}
