//! Settings Tab: Event Sound notifications with built-in preset selector and async preview.

use adm_desktop_core::sound_player::{SoundEventKind, play_sound_async};
use adm_ipc::{AppSettings, SoundEventConfig};
use ironside_core::component::WidgetNode;
use ironside_core::style::FlexAlign;
use ironside_reactivity::Signal;
use ironside_widget::{Select, SelectOption, Switch};

use crate::context::AppCtx;
use crate::ui::kit::{body_text, card, hstack, muted_text, subtle_button, title_text, vstack};

pub fn sounds_tab_node(ctx: &AppCtx, draft: &Signal<AppSettings>) -> WidgetNode {
    let ss = ctx.strings().settings;
    let d = draft.get();
    let mut rows = vec![
        title_text(ss.sec_sounds, 14.0),
        muted_text(ss.sec_sounds_desc),
    ];

    let events: [(&str, &str, SoundEventKind, SoundEventConfig); 3] = [
        (
            ss.sound_task_complete,
            ss.sound_task_complete_desc,
            SoundEventKind::TaskComplete,
            d.sound_events.task_complete.clone(),
        ),
        (
            ss.sound_task_failed,
            ss.sound_task_failed_desc,
            SoundEventKind::TaskFailed,
            d.sound_events.task_failed.clone(),
        ),
        (
            ss.sound_queue_complete,
            ss.sound_queue_complete_desc,
            SoundEventKind::QueueComplete,
            d.sound_events.queue_complete.clone(),
        ),
    ];

    for (title, desc, kind, cfg) in events {
        let en_sig = Signal::new(cfg.enabled);
        let d_en = draft.clone();
        let src_sig = Signal::new(cfg.sound_path.clone());
        let d_src = draft.clone();
        let opts = vec![
            SelectOption::new("", ss.sound_builtin_default),
            SelectOption::new("builtin:chime", ss.sound_builtin_chime),
            SelectOption::new("builtin:glass", ss.sound_builtin_glass),
            SelectOption::new("builtin:soft_ping", ss.sound_builtin_soft_ping),
        ];
        let preview_path = cfg.sound_path.clone();
        rows.push(card(
            vec![
                hstack(
                    vec![
                        body_text(title),
                        WidgetNode::component(Switch::new(ss.lbl_sound_enabled, en_sig).on_change(
                            move |v| {
                                let mut n = d_en.get();
                                match kind {
                                    SoundEventKind::TaskComplete => {
                                        n.sound_events.task_complete.enabled = v
                                    }
                                    SoundEventKind::TaskFailed => {
                                        n.sound_events.task_failed.enabled = v
                                    }
                                    SoundEventKind::QueueComplete => {
                                        n.sound_events.queue_complete.enabled = v
                                    }
                                }
                                d_en.set(n);
                            },
                        )),
                    ],
                    8.0,
                    FlexAlign::SpaceBetween,
                ),
                muted_text(desc),
                hstack(
                    vec![
                        WidgetNode::component(Select::new(opts, src_sig).width(170.0).on_change(
                            move |val| {
                                let mut n = d_src.get();
                                match kind {
                                    SoundEventKind::TaskComplete => {
                                        n.sound_events.task_complete.sound_path = val
                                    }
                                    SoundEventKind::TaskFailed => {
                                        n.sound_events.task_failed.sound_path = val
                                    }
                                    SoundEventKind::QueueComplete => {
                                        n.sound_events.queue_complete.sound_path = val
                                    }
                                }
                                d_src.set(n);
                            },
                        )),
                        subtle_button(ss.btn_preview_sound, move || {
                            let _ = play_sound_async(kind, &preview_path);
                        }),
                    ],
                    8.0,
                    FlexAlign::Start,
                ),
            ],
            6.0,
        ));
    }

    vstack(rows, 10.0)
}
