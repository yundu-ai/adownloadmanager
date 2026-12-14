use muda::{Menu, MenuId, MenuItem, PredefinedMenuItem};
use tracing::warn;
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::format::format_speed;
use crate::i18n::{tr, Language};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    ToggleMainWindow,
    NewDownload,
    ToggleSpeedLimiter,
    ToggleClipboardMonitor,
    ToggleDropTarget,
    StopAll,
    Quit,
}

/// Native OS system tray with 7 interactive actions and live speed tooltip.
/// Events are dispatched through Dioxus Desktop's `use_tray_menu_event_handler`
/// and `use_tray_icon_event_handler` hooks.
pub struct DesktopTray {
    tray: TrayIcon,
    speed_item: MenuItem,
    toggle_window_item: MenuItem,
    new_download_item: MenuItem,
    limiter_item: MenuItem,
    clipboard_item: MenuItem,
    drop_target_item: MenuItem,
    stop_all_item: MenuItem,
    quit_item: MenuItem,
    id_toggle_window: MenuId,
    id_new_download: MenuId,
    id_toggle_limiter: MenuId,
    id_toggle_clipboard: MenuId,
    id_toggle_drop_target: MenuId,
    id_stop_all: MenuId,
    id_quit: MenuId,
    last_lang: Language,
    last_speed_label: String,
    last_limiter_enabled: bool,
}

impl DesktopTray {
    pub fn try_create(lang: Language) -> Option<Self> {
        let s = &tr(lang).tray;
        let menu = Menu::new();

        let initial_speed = format!("{}: 0 B/s", s.total_speed_prefix);
        let speed_item = MenuItem::new(&initial_speed, false, None);
        let toggle_window_item = MenuItem::new(s.toggle_window, true, None);
        let new_download_item = MenuItem::new(s.new_download, true, None);
        let limiter_item = MenuItem::new(s.toggle_limiter, true, None);
        let clipboard_item = MenuItem::new(s.toggle_clipboard, true, None);
        let drop_target_item = MenuItem::new(s.toggle_drop_target, true, None);
        let stop_all_item = MenuItem::new(s.stop_all, true, None);
        let quit_item = MenuItem::new(s.quit, true, None);

        let id_toggle_window = toggle_window_item.id().clone();
        let id_new_download = new_download_item.id().clone();
        let id_toggle_limiter = limiter_item.id().clone();
        let id_toggle_clipboard = clipboard_item.id().clone();
        let id_toggle_drop_target = drop_target_item.id().clone();
        let id_stop_all = stop_all_item.id().clone();
        let id_quit = quit_item.id().clone();

        let _ = menu.append(&speed_item);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&toggle_window_item);
        let _ = menu.append(&new_download_item);
        let _ = menu.append(&limiter_item);
        let _ = menu.append(&clipboard_item);
        let _ = menu.append(&drop_target_item);
        let _ = menu.append(&stop_all_item);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&quit_item);

        let icon = build_tray_icon()?;
        let tray = match TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_tooltip("ADM")
            .with_icon(icon)
            .build()
        {
            Ok(t) => t,
            Err(e) => {
                warn!(error = %e, "system tray icon unavailable in current session");
                return None;
            }
        };

        Some(Self {
            tray,
            speed_item,
            toggle_window_item,
            new_download_item,
            limiter_item,
            clipboard_item,
            drop_target_item,
            stop_all_item,
            quit_item,
            id_toggle_window,
            id_new_download,
            id_toggle_limiter,
            id_toggle_clipboard,
            id_toggle_drop_target,
            id_stop_all,
            id_quit,
            last_lang: lang,
            last_speed_label: initial_speed,
            last_limiter_enabled: false,
        })
    }

    pub fn update_status(&mut self, lang: Language, total_speed_bps: u64, limiter_enabled: bool) {
        let s = &tr(lang).tray;
        let lang_changed = self.last_lang != lang;
        if lang_changed {
            self.toggle_window_item.set_text(s.toggle_window);
            self.new_download_item.set_text(s.new_download);
            self.clipboard_item.set_text(s.toggle_clipboard);
            self.drop_target_item.set_text(s.toggle_drop_target);
            self.stop_all_item.set_text(s.stop_all);
            self.quit_item.set_text(s.quit);
            self.last_lang = lang;
        }

        let speed_label = format!("{}: {}", s.total_speed_prefix, format_speed(total_speed_bps));
        if speed_label != self.last_speed_label {
            self.speed_item.set_text(&speed_label);
            let _ = self.tray.set_tooltip(Some(format!("ADM — {speed_label}")));
            self.last_speed_label = speed_label;
        }

        if limiter_enabled != self.last_limiter_enabled || lang_changed {
            let text = if limiter_enabled {
                format!("{}{}", s.toggle_limiter, s.limiter_enabled_suffix)
            } else {
                s.toggle_limiter.to_string()
            };
            self.limiter_item.set_text(&text);
            self.last_limiter_enabled = limiter_enabled;
        }
    }

    pub fn action_for_menu_id(&self, id: &MenuId) -> Option<TrayAction> {
        if *id == self.id_toggle_window {
            Some(TrayAction::ToggleMainWindow)
        } else if *id == self.id_new_download {
            Some(TrayAction::NewDownload)
        } else if *id == self.id_toggle_limiter {
            Some(TrayAction::ToggleSpeedLimiter)
        } else if *id == self.id_toggle_clipboard {
            Some(TrayAction::ToggleClipboardMonitor)
        } else if *id == self.id_toggle_drop_target {
            Some(TrayAction::ToggleDropTarget)
        } else if *id == self.id_stop_all {
            Some(TrayAction::StopAll)
        } else if *id == self.id_quit {
            Some(TrayAction::Quit)
        } else {
            None
        }
    }

    pub fn action_for_tray_event(event: &TrayIconEvent) -> Option<TrayAction> {
        match event {
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } => Some(TrayAction::ToggleMainWindow),
            _ => None,
        }
    }
}

/// Generate a crisp 16x16 RGBA download-arrow icon in `b38CxuajQ` green so all 3 OSes work offline.
pub fn build_tray_rgba() -> (Vec<u8>, u32, u32) {
    const W: usize = 16;
    const H: usize = 16;
    let mut rgba = vec![0u8; W * H * 4];
    for y in 0..H {
        for x in 0..W {
            let idx = (y * W + x) * 4;
            let in_bg = (1..=14).contains(&x) && (1..=14).contains(&y);
            let corner = (x == 1 || x == 14) && (y == 1 || y == 14);
            let in_shaft = (x == 7 || x == 8) && (3..=9).contains(&y);
            let in_head = (y == 8 && (5..=10).contains(&x))
                || (y == 9 && (6..=9).contains(&x))
                || (y == 10 && (7..=8).contains(&x));
            let in_bar = y == 12 && (4..=11).contains(&x);

            if in_shaft || in_head || in_bar {
                rgba[idx..idx + 4].copy_from_slice(&[248, 253, 250, 255]);
            } else if in_bg && !corner {
                // b38CxuajQ primary green
                rgba[idx..idx + 4].copy_from_slice(&[22, 163, 74, 255]);
            }
        }
    }
    (rgba, W as u32, H as u32)
}

fn build_tray_icon() -> Option<Icon> {
    let (rgba, w, h) = build_tray_rgba();
    Icon::from_rgba(rgba, w, h).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_icon_rgba_has_expected_dimensions_and_pixels() {
        let (rgba, w, h) = build_tray_rgba();
        assert_eq!((w, h), (16, 16));
        assert_eq!(rgba.len(), 16 * 16 * 4);
        // Center shaft pixel should be white
        let shaft = (5 * 16 + 7) * 4;
        assert_eq!(&rgba[shaft..shaft + 4], &[248, 253, 250, 255]);
        // Outer corner transparent
        assert_eq!(rgba[3], 0);
    }
}
