use adm_ipc::{AppSettings, SoundEventConfig};
use dioxus::prelude::*;

use crate::i18n::tr;
use crate::icons::{IconPlay, IconVolume};
use crate::sound_player::{play_sound_async, BuiltinSound, SoundEventKind};
use crate::state::DesktopState;
use crate::window_ops::pick_open_file;

#[component]
pub fn SoundsTab(
    state: Signal<DesktopState>,
    mut draft: Signal<AppSettings>,
) -> Element {
    let lang = state.read().ui.language;
    let t = tr(lang).settings;
    let events = draft.read().sound_events.clone();
    let mut last_preview = use_signal(|| Option::<&'static str>::None);

    let rows: [(SoundEventKind, &'static str, &'static str, &'static str, SoundEventConfig); 3] = [
        (
            SoundEventKind::TaskComplete,
            "task_complete",
            t.sound_task_complete,
            t.sound_task_complete_desc,
            events.task_complete,
        ),
        (
            SoundEventKind::TaskFailed,
            "task_failed",
            t.sound_task_failed,
            t.sound_task_failed_desc,
            events.task_failed,
        ),
        (
            SoundEventKind::QueueComplete,
            "queue_complete",
            t.sound_queue_complete,
            t.sound_queue_complete_desc,
            events.queue_complete,
        ),
    ];

    rsx! {
        div { class: "adm-settings-pane", "data-testid": "settings-tab-sounds",
            section { class: "adm-settings-card",
                div { class: "adm-settings-card-head",
                    div {
                        h3 { class: "adm-settings-card-title",
                            IconVolume { size: 15 }
                            span { "{t.sec_sounds}" }
                        }
                        p { class: "adm-settings-card-desc", "{t.sec_sounds_desc}" }
                    }
                }

                for (kind, slug, title, desc, cfg) in rows {
                    {
                        let builtin_opt = BuiltinSound::from_storage(&cfg.sound_path);
                        let is_custom = builtin_opt.is_none();
                        let select_val = match builtin_opt {
                            Some(b) => b.storage_value(),
                            None => "__custom__",
                        };
                        let preview_path = cfg.sound_path.clone();
                        rsx! {
                            div {
                                key: "sound-{slug}",
                                class: "adm-sound-card",
                                "data-testid": "sound-card-{slug}",
                                div { class: "adm-form-row-between",
                                    div {
                                        div { style: "font-size: 13px; font-weight: 600;", "{title}" }
                                        div { class: "adm-field-hint", "{desc}" }
                                    }
                                    label { class: "adm-check-label",
                                        input {
                                            r#type: "checkbox",
                                            "data-testid": "chk-sound-{slug}",
                                            checked: cfg.enabled,
                                            onchange: move |evt| {
                                                let enabled = evt.checked();
                                                let mut d = draft.write();
                                                sound_slot_mut(&mut d, kind).enabled = enabled;
                                            },
                                        }
                                        span { "{t.lbl_sound_enabled}" }
                                    }
                                }

                                div { class: "adm-input-row",
                                    select {
                                        class: "adm-select",
                                        style: "max-width: 240px;",
                                        "data-testid": "sel-sound-{slug}",
                                        value: "{select_val}",
                                        onchange: move |evt| {
                                            let v = evt.value();
                                            if v != "__custom__" {
                                                let mut d = draft.write();
                                                sound_slot_mut(&mut d, kind).sound_path = v;
                                            }
                                        },
                                        option { value: "", selected: select_val == "", "{t.sound_builtin_default}" }
                                        option { value: "builtin:chime", selected: select_val == "builtin:chime", "{t.sound_builtin_chime}" }
                                        option { value: "builtin:glass", selected: select_val == "builtin:glass", "{t.sound_builtin_glass}" }
                                        option { value: "builtin:soft_ping", selected: select_val == "builtin:soft_ping", "{t.sound_builtin_soft_ping}" }
                                        if is_custom {
                                            option { value: "__custom__", selected: true, "{t.sound_custom_file}" }
                                        }
                                    }

                                    button {
                                        class: "adm-btn adm-btn-subtle",
                                        "data-testid": "btn-pick-sound-{slug}",
                                        onclick: move |_| {
                                            if let Some(picked) = pick_open_file(
                                                title,
                                                "Audio",
                                                &["wav", "mp3", "aiff", "ogg"],
                                            ) {
                                                let mut d = draft.write();
                                                sound_slot_mut(&mut d, kind).sound_path =
                                                    picked.display().to_string();
                                            }
                                        },
                                        "{t.btn_choose_audio}"
                                    }

                                    button {
                                        class: "adm-btn adm-btn-primary",
                                        "data-testid": "btn-preview-sound-{slug}",
                                        onclick: move |_| {
                                            let _ = play_sound_async(kind, &preview_path);
                                            last_preview.set(Some(slug));
                                        },
                                        IconPlay { size: 12 }
                                        span { "{t.btn_preview_sound}" }
                                    }
                                }

                                if is_custom {
                                    div { class: "adm-input-row",
                                        input {
                                            class: "adm-input adm-input-sm num",
                                            r#type: "text",
                                            value: "{cfg.sound_path}",
                                            oninput: move |evt| {
                                                let mut d = draft.write();
                                                sound_slot_mut(&mut d, kind).sound_path = evt.value();
                                            },
                                        }
                                        button {
                                            class: "adm-btn adm-btn-subtle adm-btn-xs",
                                            onclick: move |_| {
                                                let mut d = draft.write();
                                                sound_slot_mut(&mut d, kind).sound_path.clear();
                                            },
                                            "{t.btn_clear}"
                                        }
                                    }
                                }

                                if *last_preview.read() == Some(slug) {
                                    span { class: "adm-field-hint", style: "color: var(--status-success);",
                                        "{t.sound_previewed}"
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn sound_slot_mut(settings: &mut AppSettings, kind: SoundEventKind) -> &mut SoundEventConfig {
    match kind {
        SoundEventKind::TaskComplete => &mut settings.sound_events.task_complete,
        SoundEventKind::TaskFailed => &mut settings.sound_events.task_failed,
        SoundEventKind::QueueComplete => &mut settings.sound_events.queue_complete,
    }
}
