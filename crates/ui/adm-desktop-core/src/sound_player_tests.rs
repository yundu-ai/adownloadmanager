use super::sound_player::*;
use crate::state::ApplyOutcome;
use adm_ipc::{SoundEventConfig, SoundEventsSettings};
use std::path::PathBuf;

#[test]
fn resolves_builtin_presets_and_custom_audio_file_paths() {
    assert_eq!(
        resolve_sound_spec(SoundEventKind::TaskComplete, ""),
        ResolvedSound::Builtin {
            event: SoundEventKind::TaskComplete,
            preset: BuiltinSound::Default,
        }
    );
    assert_eq!(
        resolve_sound_spec(SoundEventKind::TaskComplete, "builtin:default"),
        ResolvedSound::Builtin {
            event: SoundEventKind::TaskComplete,
            preset: BuiltinSound::Default,
        }
    );
    assert_eq!(
        resolve_sound_spec(SoundEventKind::TaskFailed, "builtin:chime"),
        ResolvedSound::Builtin {
            event: SoundEventKind::TaskFailed,
            preset: BuiltinSound::Chime,
        }
    );
    assert_eq!(
        resolve_sound_spec(SoundEventKind::QueueComplete, "builtin:soft_ping"),
        ResolvedSound::Builtin {
            event: SoundEventKind::QueueComplete,
            preset: BuiltinSound::SoftPing,
        }
    );
    assert_eq!(
        resolve_sound_spec(SoundEventKind::TaskComplete, "/tmp/custom_done.wav"),
        ResolvedSound::CustomFile(PathBuf::from("/tmp/custom_done.wav"))
    );
}

#[test]
fn builds_cross_platform_playback_commands_for_macos_linux_and_windows() {
    let builtin_complete = resolve_sound_spec(SoundEventKind::TaskComplete, "");
    let mac = build_playback_candidates(&builtin_complete, "macos");
    assert_eq!(mac.len(), 1);
    assert_eq!(mac[0].0, "afplay");
    assert_eq!(mac[0].1, vec!["/System/Library/Sounds/Glass.aiff"]);

    let mac_failed =
        build_playback_candidates(&resolve_sound_spec(SoundEventKind::TaskFailed, ""), "macos");
    assert_eq!(mac_failed[0].1, vec!["/System/Library/Sounds/Basso.aiff"]);

    let linux = build_playback_candidates(&builtin_complete, "linux");
    assert_eq!(linux[0].0, "canberra-gtk-play");
    assert!(linux.iter().any(|(prog, _)| prog == "paplay"));
    assert!(linux.iter().any(|(prog, _)| prog == "aplay"));

    let custom_wav = resolve_sound_spec(SoundEventKind::QueueComplete, "C:\\Sounds\\it's_done.wav");
    let win = build_playback_candidates(&custom_wav, "windows");
    assert_eq!(win[0].0, "powershell");
    assert!(
        win[0]
            .1
            .iter()
            .any(|arg| arg.contains("Media.SoundPlayer") && arg.contains("it''s_done.wav"))
    );

    let custom_mp3 = resolve_sound_spec(SoundEventKind::QueueComplete, "/audio/finish.mp3");
    let mac_custom = build_playback_candidates(&custom_mp3, "macos");
    assert_eq!(
        mac_custom[0],
        ("afplay".into(), vec!["/audio/finish.mp3".into()])
    );
}

#[test]
fn collects_only_enabled_sound_triggers_and_skips_spawn_in_tests() {
    let settings = SoundEventsSettings {
        task_complete: SoundEventConfig {
            enabled: true,
            sound_path: "builtin:glass".into(),
        },
        task_failed: SoundEventConfig {
            enabled: false,
            sound_path: "/tmp/fail.wav".into(),
        },
        queue_complete: SoundEventConfig {
            enabled: true,
            sound_path: "/tmp/queue.wav".into(),
        },
    };
    let outcome = ApplyOutcome {
        completed_task_ids: vec!["t1".into()],
        failed_task_ids: vec!["t2".into()],
        completed_queue_ids: vec!["main".into()],
        ..Default::default()
    };

    let triggers = collect_outcome_sound_triggers(&settings, &outcome);
    assert_eq!(
        triggers,
        vec![
            (SoundEventKind::TaskComplete, "builtin:glass".into()),
            (SoundEventKind::QueueComplete, "/tmp/queue.wav".into()),
        ]
    );
    // Playback is intentionally a no-op during unit tests
    assert!(!play_sound_async(
        SoundEventKind::TaskComplete,
        "builtin:glass"
    ));
}
