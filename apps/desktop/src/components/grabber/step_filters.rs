use adm_ipc::{GrabberProjectConfigDto, QueueScheduleDto};
use dioxus::prelude::*;

use crate::components::grabber::helpers::{
    format_pattern_list, is_dedup_disabled, parse_pattern_list, parse_size_input_to_bytes,
    should_sync_pattern_buffer, size_bytes_to_input_and_unit,
};
use crate::components::scheduler::helpers::{is_weekday_enabled, toggle_weekday_bit};
use crate::i18n::tr;
use crate::icons::{IconAlertTriangle, IconCalendar, IconSliders};
use crate::state::DesktopState;

#[component]
pub fn StepFilters(
    state: Signal<DesktopState>,
    mut draft: Signal<GrabberProjectConfigDto>,
) -> Element {
    let initial = draft.peek().clone();
    let (init_min_val, init_min_unit) = size_bytes_to_input_and_unit(initial.min_size_bytes);
    let (init_max_val, init_max_unit) = size_bytes_to_input_and_unit(initial.max_size_bytes);

    let mut min_input = use_signal(move || init_min_val);
    let mut min_unit = use_signal(move || init_min_unit.to_string());
    let mut max_input = use_signal(move || init_max_val);
    let mut max_unit = use_signal(move || init_max_unit.to_string());
    let mut inc_ext_buf = use_signal(move || format_pattern_list(&initial.include_extensions));
    let mut exc_ext_buf = use_signal(move || format_pattern_list(&initial.exclude_extensions));
    let mut inc_mime_buf = use_signal(move || format_pattern_list(&initial.include_mime_prefixes));
    let mut fname_pats_buf = use_signal(move || format_pattern_list(&initial.filename_patterns));

    let lang = state.read().ui.language;
    let s = tr(lang);
    let g = s.grabber;
    let sc = s.scheduler;

    let cfg = draft.read().clone();
    if should_sync_pattern_buffer(&inc_ext_buf.peek(), &cfg.include_extensions) {
        inc_ext_buf.set(format_pattern_list(&cfg.include_extensions));
    }
    if should_sync_pattern_buffer(&exc_ext_buf.peek(), &cfg.exclude_extensions) {
        exc_ext_buf.set(format_pattern_list(&cfg.exclude_extensions));
    }
    if should_sync_pattern_buffer(&inc_mime_buf.peek(), &cfg.include_mime_prefixes) {
        inc_mime_buf.set(format_pattern_list(&cfg.include_mime_prefixes));
    }
    if should_sync_pattern_buffer(&fname_pats_buf.peek(), &cfg.filename_patterns) {
        fname_pats_buf.set(format_pattern_list(&cfg.filename_patterns));
    }
    let dedup_disabled = is_dedup_disabled(cfg.layout_mode);
    let sched_opt = cfg.schedule.clone();
    let sched_enabled = sched_opt.is_some();

    let card_cls = "px-3.5 py-[13px] rounded-(--radius) border border-border bg-sidebar flex flex-col gap-2.5";
    let input_num_cls = "w-full min-w-0 h-8 px-[9px] rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-accent-soft disabled:opacity-50 disabled:cursor-not-allowed num";
    let chip_active = "h-7 px-2.5 rounded-(--radius) border border-primary bg-accent-soft text-primary text-xs font-semibold transition-colors";
    let chip_idle = "h-7 px-2.5 rounded-(--radius) border border-border bg-background text-foreground text-xs transition-colors hover:bg-accent";
    let day_active = "min-w-[38px] h-[30px] px-[9px] rounded-(--radius) border border-primary bg-accent-soft text-primary text-xs font-semibold transition-colors";
    let day_idle = "min-w-[38px] h-[30px] px-[9px] rounded-(--radius) border border-border bg-background text-muted-foreground text-xs font-semibold transition-colors hover:bg-accent hover:text-foreground";

    rsx! {
        div { class: "flex flex-col gap-3", "data-testid": "grabber-step-4",
            // File Filters Card
            div { class: card_cls,
                div { class: "flex items-center justify-between gap-2",
                    span { class: "inline-flex items-center gap-[7px] text-[13px] font-semibold",
                        IconSliders { size: 15 }
                        span { "{g.filters_heading}" }
                    }
                }
                div { class: "grid grid-cols-2 gap-2.5",
                    div { class: "flex flex-col gap-[5px] min-w-0",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{g.include_ext_label}" }
                        input {
                            class: input_num_cls,
                            r#type: "text",
                            "data-testid": "input-include-ext",
                            placeholder: "jpg, png, pdf, mp4",
                            value: "{inc_ext_buf}",
                            oninput: move |evt| {
                                let raw = evt.value();
                                inc_ext_buf.set(raw.clone());
                                draft.write().include_extensions = parse_pattern_list(&raw);
                            },
                        }
                    }
                    div { class: "flex flex-col gap-[5px] min-w-0",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{g.exclude_ext_label}" }
                        input {
                            class: input_num_cls,
                            r#type: "text",
                            "data-testid": "input-exclude-ext",
                            placeholder: "tmp, bak, map",
                            value: "{exc_ext_buf}",
                            oninput: move |evt| {
                                let raw = evt.value();
                                exc_ext_buf.set(raw.clone());
                                draft.write().exclude_extensions = parse_pattern_list(&raw);
                            },
                        }
                    }
                    div { class: "flex flex-col gap-[5px] min-w-0",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{g.include_mime_label}" }
                        input {
                            class: input_num_cls,
                            r#type: "text",
                            "data-testid": "input-include-mime",
                            placeholder: "image/, application/pdf",
                            value: "{inc_mime_buf}",
                            oninput: move |evt| {
                                let raw = evt.value();
                                inc_mime_buf.set(raw.clone());
                                draft.write().include_mime_prefixes = parse_pattern_list(&raw);
                            },
                        }
                    }
                    div { class: "flex flex-col gap-[5px] min-w-0",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{g.filename_patterns_label}" }
                        input {
                            class: input_num_cls,
                            r#type: "text",
                            "data-testid": "input-filename-patterns",
                            placeholder: "{g.filename_patterns_placeholder}",
                            value: "{fname_pats_buf}",
                            oninput: move |evt| {
                                let raw = evt.value();
                                fname_pats_buf.set(raw.clone());
                                draft.write().filename_patterns = parse_pattern_list(&raw);
                            },
                        }
                    }
                }

                // Min & Max Size Bounds (KB / MB)
                div { class: "grid grid-cols-2 gap-2.5",
                    div { class: "flex flex-col gap-[5px] min-w-0",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{g.min_size_label}" }
                        div { class: "grid grid-cols-[minmax(0,1fr)_74px] gap-1.5",
                            input {
                                class: input_num_cls,
                                r#type: "number",
                                min: "0",
                                "data-testid": "input-min-size",
                                value: "{min_input}",
                                oninput: move |evt| {
                                    let val = evt.value();
                                    let unit = min_unit.read().clone();
                                    draft.write().min_size_bytes = parse_size_input_to_bytes(&val, &unit);
                                    min_input.set(val);
                                },
                            }
                            select {
                                class: input_num_cls,
                                "data-testid": "select-min-unit",
                                value: "{min_unit}",
                                onchange: move |evt| {
                                    let unit = evt.value();
                                    let val = min_input.read().clone();
                                    draft.write().min_size_bytes = parse_size_input_to_bytes(&val, &unit);
                                    min_unit.set(unit);
                                },
                                option { value: "KB", "KB" }
                                option { value: "MB", "MB" }
                            }
                        }
                    }
                    div { class: "flex flex-col gap-[5px] min-w-0",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{g.max_size_label}" }
                        div { class: "grid grid-cols-[minmax(0,1fr)_74px] gap-1.5",
                            input {
                                class: input_num_cls,
                                r#type: "number",
                                min: "0",
                                "data-testid": "input-max-size",
                                value: "{max_input}",
                                oninput: move |evt| {
                                    let val = evt.value();
                                    let unit = max_unit.read().clone();
                                    draft.write().max_size_bytes = parse_size_input_to_bytes(&val, &unit);
                                    max_input.set(val);
                                },
                            }
                            select {
                                class: input_num_cls,
                                "data-testid": "select-max-unit",
                                value: "{max_unit}",
                                onchange: move |evt| {
                                    let unit = evt.value();
                                    let val = max_input.read().clone();
                                    draft.write().max_size_bytes = parse_size_input_to_bytes(&val, &unit);
                                    max_unit.set(unit);
                                },
                                option { value: "KB", "KB" }
                                option { value: "MB", "MB" }
                            }
                        }
                    }
                }

                // Hide duplicate files (auto-disabled in MirrorDirectory with explicit notice)
                label { class: "inline-flex items-center gap-[7px] text-[12.5px] cursor-pointer",
                    input {
                        r#type: "checkbox",
                        disabled: dedup_disabled,
                        "data-testid": "chk-hide-duplicates",
                        checked: !dedup_disabled && cfg.hide_duplicate_files,
                        onchange: move |evt| {
                            if !dedup_disabled {
                                draft.write().hide_duplicate_files = evt.checked();
                            }
                        },
                    }
                    span { "{g.hide_duplicates_label}" }
                }
                if dedup_disabled {
                    div {
                        class: "flex items-start gap-2 px-2.5 py-2 rounded-sm text-[11.5px] leading-[1.45] border border-status-warn/45 bg-warning-soft text-foreground",
                        "data-testid": "grabber-dedup-disabled-notice",
                        IconAlertTriangle { size: 14 }
                        span { "{g.hide_duplicates_mirror_disabled}" }
                    }
                }
            }

            // Execution Mode Toggle
            div { class: card_cls,
                div { class: "flex items-center justify-between gap-2",
                    span { class: "inline-flex items-center gap-[7px] text-[13px] font-semibold", "{g.exec_mode_heading}" }
                }
                div { class: "flex flex-wrap gap-1.5",
                    button {
                        r#type: "button",
                        class: if !cfg.auto_download { chip_active } else { chip_idle },
                        "data-testid": "btn-exec-preview",
                        onclick: move |_| draft.write().auto_download = false,
                        "{g.exec_mode_preview}"
                    }
                    button {
                        r#type: "button",
                        class: if cfg.auto_download { chip_active } else { chip_idle },
                        "data-testid": "btn-exec-auto",
                        onclick: move |_| draft.write().auto_download = true,
                        "{g.exec_mode_auto}"
                    }
                }
            }

            // Independent Grabber Schedule Section
            div { class: card_cls, "data-testid": "grabber-schedule-section",
                div { class: "flex items-center justify-between gap-2",
                    span { class: "inline-flex items-center gap-[7px] text-[13px] font-semibold",
                        IconCalendar { size: 15 }
                        span { "{g.schedule_heading}" }
                    }
                }
                label { class: "inline-flex items-center gap-[7px] text-[12.5px] cursor-pointer",
                    input {
                        r#type: "checkbox",
                        "data-testid": "chk-grabber-schedule-enable",
                        checked: sched_enabled,
                        onchange: move |evt| {
                            if evt.checked() {
                                draft.write().schedule = Some(QueueScheduleDto {
                                    start_enabled: true,
                                    start_time: "03:00".into(),
                                    stop_enabled: false,
                                    stop_time: "06:00".into(),
                                    recurring: true,
                                    days_mask: 0x7F,
                                    start_on_startup: false,
                                    one_time_date: None,
                                    wake_from_sleep: false,
                                });
                            } else {
                                draft.write().schedule = None;
                            }
                        },
                    }
                    span { "{g.schedule_enable_label}" }
                }

                if let Some(sched) = sched_opt {
                    div { class: "grid grid-cols-2 gap-2.5",
                        div { class: "flex flex-col gap-1.5",
                            label { class: "inline-flex items-center gap-[7px] text-[12.5px] cursor-pointer",
                                input {
                                    r#type: "checkbox",
                                    "data-testid": "chk-grab-sched-start",
                                    checked: sched.start_enabled,
                                    onchange: move |evt| {
                                        if let Some(ref mut s) = draft.write().schedule {
                                            s.start_enabled = evt.checked();
                                        }
                                    },
                                }
                                span { "{sc.start_time_enable}" }
                            }
                            input {
                                class: input_num_cls,
                                r#type: "time",
                                disabled: !sched.start_enabled,
                                "data-testid": "input-grab-sched-start-time",
                                value: "{sched.start_time}",
                                oninput: move |evt| {
                                    if let Some(ref mut s) = draft.write().schedule {
                                        s.start_time = evt.value();
                                    }
                                },
                            }
                        }
                        div { class: "flex flex-col gap-1.5",
                            label { class: "inline-flex items-center gap-[7px] text-[12.5px] cursor-pointer",
                                input {
                                    r#type: "checkbox",
                                    "data-testid": "chk-grab-sched-stop",
                                    checked: sched.stop_enabled,
                                    onchange: move |evt| {
                                        if let Some(ref mut s) = draft.write().schedule {
                                            s.stop_enabled = evt.checked();
                                        }
                                    },
                                }
                                span { "{sc.stop_time_enable}" }
                            }
                            input {
                                class: input_num_cls,
                                r#type: "time",
                                disabled: !sched.stop_enabled,
                                "data-testid": "input-grab-sched-stop-time",
                                value: "{sched.stop_time}",
                                oninput: move |evt| {
                                    if let Some(ref mut s) = draft.write().schedule {
                                        s.stop_time = evt.value();
                                    }
                                },
                            }
                        }
                    }

                    div { class: "flex flex-wrap gap-1.5",
                        button {
                            r#type: "button",
                            class: if sched.recurring { chip_active } else { chip_idle },
                            "data-testid": "btn-grab-sched-weekly",
                            onclick: move |_| {
                                if let Some(ref mut s) = draft.write().schedule {
                                    s.recurring = true;
                                    s.one_time_date = None;
                                }
                            },
                            "{sc.recurrence_weekly}"
                        }
                        button {
                            r#type: "button",
                            class: if !sched.recurring { chip_active } else { chip_idle },
                            "data-testid": "btn-grab-sched-onetime",
                            onclick: move |_| {
                                if let Some(ref mut s) = draft.write().schedule {
                                    s.recurring = false;
                                }
                            },
                            "{sc.recurrence_one_time}"
                        }
                    }

                    if sched.recurring {
                        div { class: "flex flex-wrap gap-1.5", "data-testid": "grab-weekday-pills",
                            for (idx, day_label) in sc.weekday_short.iter().enumerate() {
                                {
                                    let active = is_weekday_enabled(sched.days_mask, idx);
                                    rsx! {
                                        button {
                                            key: "gwd-{idx}",
                                            r#type: "button",
                                            class: if active { day_active } else { day_idle },
                                            "data-testid": "grab-weekday-{idx}",
                                            onclick: move |_| {
                                                if let Some(ref mut s) = draft.write().schedule {
                                                    s.days_mask = toggle_weekday_bit(s.days_mask, idx);
                                                }
                                            },
                                            "{day_label}"
                                        }
                                    }
                                }
                            }
                        }
                    } else {
                        div { class: "flex flex-col gap-[5px] min-w-0",
                            label { class: "text-[11.5px] font-semibold text-muted-foreground", "{sc.one_time_date_label}" }
                            input {
                                class: input_num_cls,
                                r#type: "date",
                                "data-testid": "input-grab-onetime-date",
                                value: "{sched.one_time_date.clone().unwrap_or_default()}",
                                oninput: move |evt| {
                                    if let Some(ref mut s) = draft.write().schedule {
                                        let v = evt.value();
                                        s.one_time_date = (!v.trim().is_empty()).then_some(v);
                                    }
                                },
                            }
                        }
                    }

                    label { class: "inline-flex items-center gap-[7px] text-[12.5px] cursor-pointer",
                        input {
                            r#type: "checkbox",
                            "data-testid": "chk-grab-start-on-startup",
                            checked: sched.start_on_startup,
                            onchange: move |evt| {
                                if let Some(ref mut s) = draft.write().schedule {
                                    s.start_on_startup = evt.checked();
                                }
                            },
                        }
                        span { "{sc.start_on_startup_label}" }
                    }
                }
            }
        }
    }
}
