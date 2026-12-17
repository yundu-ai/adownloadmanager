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
        div { class: "max-w-[820px] flex flex-col gap-3.5", "data-testid": "settings-tab-sounds",
            section { class: "px-4 py-3.5 rounded-lg border border-border bg-card text-card-foreground flex flex-col gap-[11px]",
                div { class: "flex items-start justify-between gap-2.5 flex-wrap",
                    div {
                        h3 { class: "m-0 text-[13.5px] font-semibold inline-flex items-center gap-[7px]",
                            IconVolume { size: 15 }
                            span { "{t.sec_sounds}" }
                        }
                        p { class: "mt-0.5 mb-0 text-xs text-muted-foreground", "{t.sec_sounds_desc}" }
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
                                class: "px-3.5 py-3 rounded-(--radius) border border-border bg-sidebar flex flex-col gap-[9px]",
                                "data-testid": "sound-card-{slug}",
                                div { class: "flex items-center justify-between gap-2.5 flex-wrap",
                                    div {
                                        div { class: "text-[13px] font-semibold", "{title}" }
                                        div { class: "text-[11px] text-muted-foreground", "{desc}" }
                                    }
                                    label { class: "inline-flex items-center gap-[7px] text-[12.5px] cursor-pointer",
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

                                div { class: "flex items-center gap-1.5 w-full",
                                    select {
                                        class: "flex-1 min-w-0 max-w-[240px] h-8 px-[9px] rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-accent-soft disabled:opacity-50 disabled:cursor-not-allowed",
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
                                        class: "inline-flex items-center justify-center gap-1.5 h-8 px-2.5 rounded-(--radius) border border-border bg-card text-foreground text-[12.5px] font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-50 disabled:cursor-not-allowed",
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
                                        class: "inline-flex items-center justify-center gap-1.5 h-8 px-3 rounded-(--radius) border border-primary/80 bg-primary text-primary-foreground text-[12.5px] font-semibold whitespace-nowrap transition-colors hover:bg-primary/90 disabled:opacity-50 disabled:cursor-not-allowed",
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
                                    div { class: "flex items-center gap-1.5 w-full",
                                        input {
                                            class: "flex-1 min-w-0 h-7 px-[7px] rounded-(--radius) border border-input bg-background text-foreground text-xs transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-accent-soft disabled:opacity-50 disabled:cursor-not-allowed num",
                                            r#type: "text",
                                            value: "{cfg.sound_path}",
                                            oninput: move |evt| {
                                                let mut d = draft.write();
                                                sound_slot_mut(&mut d, kind).sound_path = evt.value();
                                            },
                                        }
                                        button {
                                            class: "inline-flex items-center justify-center gap-1 h-6 px-[7px] rounded-(--radius) border border-border bg-card text-foreground text-[11.5px] font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-50 disabled:cursor-not-allowed",
                                            onclick: move |_| {
                                                let mut d = draft.write();
                                                sound_slot_mut(&mut d, kind).sound_path.clear();
                                            },
                                            "{t.btn_clear}"
                                        }
                                    }
                                }

                                if *last_preview.read() == Some(slug) {
                                    span { class: "text-[11px] text-status-ok",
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
