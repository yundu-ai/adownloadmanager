//! Settings Center with all 12 navigation tabs, baseline/draft dirty state tracking, external
//! `SettingsSnapshot`/`SettingsUpdated` synchronization, and sticky Save/Reset bar.

pub mod categories_capture;
pub mod diagnostics_tab;
pub mod download_tab;
pub mod fields;
pub mod general_tab;
pub mod media_tools;
pub mod network_logins_diag;
pub mod plugins_tab;
pub mod sounds_tab;

#[cfg(test)]
mod tests;

use adm_desktop_core::i18n::Language;
use adm_desktop_core::prefs::{DensityMode, ThemeMode, VisualPreset, save_prefs};
use adm_desktop_core::state::{DesktopState, SettingsTab};
use adm_ipc::{AppSettings, MessageBody};
use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Insets;
use ironside_core::style::{
    Border, BorderStyle, FlexAlign, FlexDirection, FlexLayout, LayoutMode, Overflow, Style,
};
use ironside_reactivity::Signal;
use ironside_widget::current_theme_tokens;

use crate::context::AppCtx;
use crate::ui::kit::{
    body_text, hstack, muted_text, nav_item, primary_button, scroll_vstack, subtle_button,
    title_text, vstack,
};
use categories_capture::{CategoriesFormState, capture_tab_node, categories_tab_node};
use diagnostics_tab::diagnostics_tab_node;
use download_tab::download_tab_node;
use fields::SettingsTextFields;
use general_tab::{LocalWindowPrefs, general_tab_node};
use media_tools::{MediaToolsState, external_tools_tab_node, subtitles_tab_node};
use network_logins_diag::{
    NetworkTabsState, connection_tab_node, proxy_tab_node, site_logins_tab_node,
};
use plugins_tab::{PluginsTabState, plugins_tab_node};
use sounds_tab::sounds_tab_node;

fn synced_snapshot(st: &DesktopState) -> AppSettings {
    let mut s = st.settings.clone();
    s.language = st.ui.language.code().to_string();
    s.ui_preferences.theme = st.ui.theme.as_str().to_string();
    s.ui_preferences.preset = st.ui.preset.as_str().to_string();
    s.ui_preferences.density = st.ui.density.as_str().to_string();
    s.ui_preferences.accent_color = st.ui.accent_color.clone();
    s
}

fn tab_label(
    tab: SettingsTab,
    ss: &'static adm_desktop_core::i18n::SettingsStrings,
) -> &'static str {
    match tab {
        SettingsTab::General => ss.nav_general,
        SettingsTab::Categories => ss.nav_categories,
        SettingsTab::Capture => ss.nav_capture,
        SettingsTab::Plugins => ss.nav_plugins,
        SettingsTab::Subtitles => ss.nav_subtitles,
        SettingsTab::ExternalTools => ss.nav_external_tools,
        SettingsTab::Download => ss.nav_download,
        SettingsTab::Sounds => ss.nav_sounds,
        SettingsTab::Connection => ss.nav_connection,
        SettingsTab::Proxy => ss.nav_proxy,
        SettingsTab::SiteLogins => ss.nav_site_logins,
        SettingsTab::Diagnostics => ss.nav_diagnostics,
    }
}

#[derive(Clone)]
pub struct SettingsCenter {
    pub ctx: AppCtx,
    baseline: Signal<AppSettings>,
    draft: Signal<AppSettings>,
    win_baseline: Signal<LocalWindowPrefs>,
    win_draft: Signal<LocalWindowPrefs>,
    fields: SettingsTextFields,
    cat_form: CategoriesFormState,
    plugins_state: PluginsTabState,
    media_state: MediaToolsState,
    net_state: NetworkTabsState,
}

impl SettingsCenter {
    pub fn new(ctx: AppCtx) -> Self {
        let st = ctx.state.get();
        let snap = synced_snapshot(&st);
        let wp = LocalWindowPrefs {
            show_complete_window: st.prefs.show_complete_window,
            progress_start_minimized: st.prefs.progress_start_minimized,
        };
        let fields = SettingsTextFields::from_settings(&snap);
        Self {
            ctx,
            baseline: Signal::new(snap.clone()),
            draft: Signal::new(snap),
            win_baseline: Signal::new(wp.clone()),
            win_draft: Signal::new(wp),
            fields,
            cat_form: CategoriesFormState::new(),
            plugins_state: PluginsTabState::new(),
            media_state: MediaToolsState::new(),
            net_state: NetworkTabsState::new(),
        }
    }
}

impl Component for SettingsCenter {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let st = self.ctx.state.get();
        let live_snap = synced_snapshot(&st);
        let is_dirty_before = self.draft.get() != self.baseline.get()
            || self.win_draft.get() != self.win_baseline.get();
        if !is_dirty_before && live_snap != self.baseline.get() {
            self.baseline.set(live_snap.clone());
            self.draft.set(live_snap.clone());
            self.fields.sync_from(&live_snap);
        }

        let is_dirty = self.draft.get() != self.baseline.get()
            || self.win_draft.get() != self.win_baseline.get();
        let ss = self.ctx.strings().settings;
        let tokens = current_theme_tokens();
        let active_tab = st.ui.active_settings_tab;

        let nav_buttons: Vec<WidgetNode> = SettingsTab::ALL
            .iter()
            .map(|&tab| {
                let c = self.ctx.clone();
                nav_item(tab_label(tab, ss), active_tab == tab, move || {
                    c.update_state(|s| s.ui.active_settings_tab = tab);
                })
            })
            .collect();

        let left_nav = vstack(nav_buttons, 4.0).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 4.0,
            })),
            width: Some(196.0),
            overflow: Some(Overflow::Auto),
            ..Style::default()
        });

        let tab_body = match active_tab {
            SettingsTab::General => {
                general_tab_node(&self.ctx, &self.draft, &self.win_draft, &self.fields)
            }
            SettingsTab::Categories => categories_tab_node(&self.ctx, &self.draft, &self.cat_form),
            SettingsTab::Capture => {
                capture_tab_node(&self.ctx, &self.draft, &self.cat_form, &self.fields)
            }
            SettingsTab::Plugins => plugins_tab_node(&self.ctx, &self.plugins_state),
            SettingsTab::Subtitles => {
                subtitles_tab_node(&self.ctx, &self.draft, &self.media_state, &self.fields)
            }
            SettingsTab::ExternalTools => external_tools_tab_node(&self.ctx),
            SettingsTab::Download => download_tab_node(&self.ctx, &self.draft, &self.fields),
            SettingsTab::Sounds => sounds_tab_node(&self.ctx, &self.draft),
            SettingsTab::Connection => connection_tab_node(&self.ctx, &self.draft),
            SettingsTab::Proxy => {
                proxy_tab_node(&self.ctx, &self.draft, &self.net_state, &self.fields)
            }
            SettingsTab::SiteLogins => {
                site_logins_tab_node(&self.ctx, &self.draft, &self.net_state)
            }
            SettingsTab::Diagnostics => diagnostics_tab_node(&self.ctx, &self.draft),
        };

        let ctx_save = self.ctx.clone();
        let draft_s = self.draft.clone();
        let base_s = self.baseline.clone();
        let wp_s = self.win_draft.clone();
        let wbase_s = self.win_baseline.clone();
        let saved_toast = ss.saved_toast.to_string();

        let draft_r = self.draft.clone();
        let base_r = self.baseline.clone();
        let wp_r = self.win_draft.clone();
        let wbase_r = self.win_baseline.clone();
        let fields_r = self.fields.clone();

        let sticky_bar = hstack(
            vec![
                body_text(if is_dirty {
                    ss.unsaved_changes
                } else {
                    ss.all_saved
                }),
                hstack(
                    vec![
                        subtle_button(ss.btn_reset, move || {
                            let b = base_r.get();
                            draft_r.set(b.clone());
                            fields_r.sync_from(&b);
                            wp_r.set(wbase_r.get());
                        }),
                        primary_button(ss.btn_save, move || {
                            let next = draft_s.get();
                            let wp = wp_s.get();
                            ctx_save.ipc.send(MessageBody::UpdateSettings {
                                settings: next.clone(),
                            });
                            let prefs = ctx_save.update_state(|s| {
                                s.settings = next.clone();
                                s.ui.language = Language::from_code(&next.language);
                                s.ui.theme = ThemeMode::from_str_lossy(&next.ui_preferences.theme);
                                s.ui.preset =
                                    VisualPreset::from_str_lossy(&next.ui_preferences.preset);
                                s.ui.density =
                                    DensityMode::from_str_lossy(&next.ui_preferences.density);
                                s.ui.accent_color = next.ui_preferences.accent_color.clone();
                                s.prefs.show_complete_window = wp.show_complete_window;
                                s.prefs.progress_start_minimized = wp.progress_start_minimized;
                                s.ui.transient_notice = Some(saved_toast.clone());
                                s.sync_prefs_from_ui()
                            });
                            save_prefs(&prefs);
                            ctx_save.sync_theme_from_state();
                            base_s.set(next);
                            wbase_s.set(wp);
                        }),
                    ],
                    8.0,
                    FlexAlign::End,
                ),
            ],
            8.0,
            FlexAlign::SpaceBetween,
        )
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::SpaceBetween,
                cross_align: FlexAlign::Center,
                gap: 8.0,
            })),
            padding: Some(Insets::new(8.0, 12.0, 8.0, 12.0)),
            background_color: Some(tokens.surface_panel),
            border: Some(Border {
                width: 1.0,
                color: if is_dirty {
                    tokens.accent_primary
                } else {
                    tokens.border_normal
                },
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(8.0),
            ..Style::default()
        });

        let right_col = scroll_vstack(vec![tab_body], 10.0, None);

        vstack(
            vec![
                title_text(ss.title, 16.0),
                muted_text(ss.subtitle),
                hstack(vec![left_nav, right_col], 14.0, FlexAlign::Start).with_style(Style {
                    layout: Some(LayoutMode::Flex(FlexLayout {
                        direction: FlexDirection::Row,
                        main_align: FlexAlign::Start,
                        cross_align: FlexAlign::Stretch,
                        gap: 14.0,
                    })),
                    flex_grow: Some(1.0),
                    overflow: Some(Overflow::Clip),
                    ..Style::default()
                }),
                sticky_bar,
            ],
            8.0,
        )
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 8.0,
            })),
            flex_grow: Some(1.0),
            padding: Some(Insets::all(14.0)),
            overflow: Some(Overflow::Clip),
            ..Style::default()
        })
    }
}
