//! Settings Tabs: General & Appearance, Download Behavior, and Event Sounds.

use std::sync::Arc;

use adm_desktop_core::helpers::settings::{ACCENT_PRESETS, normalize_hex_accent};
use adm_desktop_core::i18n::Language;
use adm_desktop_core::prefs::{DensityMode, ThemeMode, VisualPreset};
use adm_ipc::AppSettings;
use ironside_core::component::WidgetNode;
use ironside_core::style::FlexAlign;
use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;
use ironside_widget::{Select, SelectOption, Switch, TextInput};

use crate::context::AppCtx;
use crate::ui::kit::{
    auto_grid, card, field_row, hstack, muted_text, subtle_button, title_text, vstack,
};
use crate::ui::settings::fields::SettingsTextFields;

#[derive(Clone)]
pub struct LocalWindowPrefs {
    pub show_complete_window: bool,
    pub progress_start_minimized: bool,
}

impl PartialEq for LocalWindowPrefs {
    fn eq(&self, other: &Self) -> bool {
        self.show_complete_window == other.show_complete_window
            && self.progress_start_minimized == other.progress_start_minimized
    }
}

pub fn general_tab_node(
    ctx: &AppCtx,
    draft: &Signal<AppSettings>,
    win_prefs: &Signal<LocalWindowPrefs>,
    fields: &SettingsTextFields,
) -> WidgetNode {
    let ss = ctx.strings().settings;
    let d = draft.get();
    let wp = win_prefs.get();

    let lang_sig = Signal::new(d.language.clone());
    let d_lang = draft.clone();
    let lang_opts = vec![
        SelectOption::new("zh-CN", "简体中文"),
        SelectOption::new("en", "English"),
    ];

    let theme_sig = Signal::new(d.ui_preferences.theme.clone());
    let d_theme = draft.clone();
    let theme_opts = vec![
        SelectOption::new("system", ss.theme_system),
        SelectOption::new("light", ss.theme_light),
        SelectOption::new("dark", ss.theme_dark),
    ];

    let preset_sig = Signal::new(d.ui_preferences.preset.clone());
    let d_preset = draft.clone();
    let preset_opts = vec![
        SelectOption::new("modern", "Modern"),
        SelectOption::new("classic", "Classic"),
        SelectOption::new("high_contrast", "High Contrast"),
    ];

    let density_sig = Signal::new(d.ui_preferences.density.clone());
    let d_density = draft.clone();
    let density_opts = vec![
        SelectOption::new("compact", "Compact"),
        SelectOption::new("comfortable", "Comfortable"),
        SelectOption::new("spacious", "Spacious"),
    ];

    let mut accent_btns = Vec::new();
    for &(name, hex) in ACCENT_PRESETS {
        let d_acc = draft.clone();
        let acc_ed_btn = fields.accent_color.clone();
        accent_btns.push(subtle_button(name, move || {
            let mut next = d_acc.get();
            next.ui_preferences.accent_color = hex.to_string();
            d_acc.set(next);
            acc_ed_btn.set(TextEditor::with_text(hex));
        }));
    }

    let accent_ed = fields.accent_color.clone();
    let d_acc_in = draft.clone();

    let dir_ed = fields.download_dir.clone();
    let d_dir = draft.clone();
    let d_dir_pick = draft.clone();
    let dir_ed_pick = fields.download_dir.clone();
    let host_pick = ctx.host.clone();
    let pick_title = ss.lbl_download_dir;

    let close_tray = Signal::new(d.close_to_tray);
    let d_ct = draft.clone();
    let clip_mon = Signal::new(d.clipboard_monitor_enabled);
    let d_cm = draft.clone();
    let drop_tgt = Signal::new(d.drop_target_enabled);
    let d_dt = draft.clone();
    let show_done = Signal::new(wp.show_complete_window);
    let wp_done = win_prefs.clone();
    let prog_min = Signal::new(wp.progress_start_minimized);
    let wp_min = win_prefs.clone();
    let qu_en = Signal::new(d.quick_update_enabled);
    let d_qu = draft.clone();
    let host_upd = ctx.host.clone();

    let _ = (
        Language::ZhCn,
        ThemeMode::Dark,
        VisualPreset::Modern,
        DensityMode::Compact,
    );

    vstack(
        vec![
            card(
                vec![
                    title_text(ss.sec_appearance, 13.5),
                    muted_text(ss.sec_appearance_desc),
                    auto_grid(
                        170.0,
                        vec![
                            field_row(
                                ss.lbl_language,
                                WidgetNode::component(
                                    Select::new(lang_opts, lang_sig).width(160.0).on_change(
                                        move |val| {
                                            let mut next = d_lang.get();
                                            next.language = val.to_string();
                                            d_lang.set(next);
                                        },
                                    ),
                                ),
                            ),
                            field_row(
                                ss.lbl_theme,
                                WidgetNode::component(
                                    Select::new(theme_opts, theme_sig).width(160.0).on_change(
                                        move |val| {
                                            let mut next = d_theme.get();
                                            next.ui_preferences.theme = val.to_string();
                                            d_theme.set(next);
                                        },
                                    ),
                                ),
                            ),
                            field_row(
                                ss.lbl_preset,
                                WidgetNode::component(
                                    Select::new(preset_opts, preset_sig).width(160.0).on_change(
                                        move |val| {
                                            let mut next = d_preset.get();
                                            next.ui_preferences.preset = val.to_string();
                                            d_preset.set(next);
                                        },
                                    ),
                                ),
                            ),
                            field_row(
                                ss.lbl_density,
                                WidgetNode::component(
                                    Select::new(density_opts, density_sig)
                                        .width(160.0)
                                        .on_change(move |val| {
                                            let mut next = d_density.get();
                                            next.ui_preferences.density = val.to_string();
                                            d_density.set(next);
                                        }),
                                ),
                            ),
                        ],
                        12.0,
                    ),
                    field_row(
                        ss.lbl_accent_color,
                        hstack(accent_btns, 6.0, FlexAlign::Start),
                    ),
                    WidgetNode::component(
                        TextInput::new(accent_ed)
                            .placeholder(ss.accent_custom_hint)
                            .clipboard(Arc::clone(&ctx.clipboard))
                            .width(220.0)
                            .on_change(move |raw| {
                                if let Some(norm) = normalize_hex_accent(raw) {
                                    let mut next = d_acc_in.get();
                                    next.ui_preferences.accent_color = norm;
                                    d_acc_in.set(next);
                                }
                            }),
                    ),
                ],
                8.0,
            ),
            card(
                vec![
                    title_text(ss.sec_workspace, 13.5),
                    field_row(
                        ss.lbl_download_dir,
                        hstack(
                            vec![
                                WidgetNode::component(
                                    TextInput::new(dir_ed)
                                        .clipboard(Arc::clone(&ctx.clipboard))
                                        .width(360.0)
                                        .on_change(move |v| {
                                            let mut next = d_dir.get();
                                            next.download_dir = v.to_string();
                                            d_dir.set(next);
                                        }),
                                ),
                                subtle_button(ss.btn_browse, move || {
                                    if let Some(dir) = (host_pick.pick_folder)(pick_title) {
                                        dir_ed_pick.set(TextEditor::with_text(dir.clone()));
                                        let mut next = d_dir_pick.get();
                                        next.download_dir = dir;
                                        d_dir_pick.set(next);
                                    }
                                }),
                            ],
                            6.0,
                            FlexAlign::Start,
                        ),
                    ),
                    auto_grid(
                        280.0,
                        vec![
                            WidgetNode::component(
                                Switch::new(ss.lbl_close_to_tray, close_tray).on_change(
                                    move |v| {
                                        let mut next = d_ct.get();
                                        next.close_to_tray = v;
                                        d_ct.set(next);
                                    },
                                ),
                            ),
                            WidgetNode::component(
                                Switch::new(ss.lbl_clipboard_monitor, clip_mon).on_change(
                                    move |v| {
                                        let mut next = d_cm.get();
                                        next.clipboard_monitor_enabled = v;
                                        d_cm.set(next);
                                    },
                                ),
                            ),
                            WidgetNode::component(
                                Switch::new(ss.lbl_drop_target, drop_tgt).on_change(move |v| {
                                    let mut next = d_dt.get();
                                    next.drop_target_enabled = v;
                                    d_dt.set(next);
                                }),
                            ),
                            WidgetNode::component(
                                Switch::new(ss.lbl_show_complete_win, show_done).on_change(
                                    move |v| {
                                        let mut next = wp_done.get();
                                        next.show_complete_window = v;
                                        wp_done.set(next);
                                    },
                                ),
                            ),
                            WidgetNode::component(
                                Switch::new(ss.lbl_progress_minimized, prog_min).on_change(
                                    move |v| {
                                        let mut next = wp_min.get();
                                        next.progress_start_minimized = v;
                                        wp_min.set(next);
                                    },
                                ),
                            ),
                        ],
                        10.0,
                    ),
                ],
                8.0,
            ),
            card(
                vec![
                    title_text(ss.sec_quick_update, 13.5),
                    hstack(
                        vec![
                            WidgetNode::component(
                                Switch::new(ss.lbl_quick_update_enabled, qu_en).on_change(
                                    move |v| {
                                        let mut next = d_qu.get();
                                        next.quick_update_enabled = v;
                                        d_qu.set(next);
                                    },
                                ),
                            ),
                            subtle_button(ss.btn_check_updates_now, move || {
                                (host_upd.check_for_updates)();
                            }),
                        ],
                        10.0,
                        FlexAlign::SpaceBetween,
                    ),
                ],
                6.0,
            ),
        ],
        10.0,
    )
}
