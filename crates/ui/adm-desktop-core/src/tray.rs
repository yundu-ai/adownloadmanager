use muda::{Menu, MenuId, MenuItem, PredefinedMenuItem};
use tracing::warn;
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::format::format_speed;
use crate::i18n::{Language, tr};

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
/// Events are dispatched through `muda::MenuEvent` / `tray_icon::TrayIconEvent` handlers.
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

        let speed_label = format!(
            "{}: {}",
            s.total_speed_prefix,
            format_speed(total_speed_bps)
        );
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

/// Decode the official ADM brand PNG and resize it to a tray/window icon.
pub fn brand_icon_rgba(size: u32) -> (Vec<u8>, u32, u32) {
    let decoded = image::load_from_memory(include_bytes!("../../../../packaging/icons/adm.png"))
        .expect("valid embedded ADM PNG icon")
        .to_rgba8();
    let resized = image::imageops::resize(
        &decoded,
        size,
        size,
        image::imageops::FilterType::Lanczos3,
    );
    (resized.into_raw(), size, size)
}

/// Tray icon uses the same brand artwork as the executable and shortcuts.
pub fn build_tray_rgba() -> (Vec<u8>, u32, u32) {
    brand_icon_rgba(32)
}

fn build_tray_icon() -> Option<Icon> {
    let (rgba, w, h) = build_tray_rgba();
    Icon::from_rgba(rgba, w, h).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_icon_uses_official_brand_artwork() {
        let (rgba, w, h) = build_tray_rgba();
        assert_eq!((w, h), (32, 32));
        assert_eq!(rgba.len(), 32 * 32 * 4);
        let pixels: Vec<&[u8]> = rgba.chunks_exact(4).collect();
        assert!(pixels.iter().any(|p| p[3] == 0), "rounded corners stay transparent");
        assert!(
            pixels.iter().any(|p| p[3] > 200 && p[0] > 180 && p[1] < 150 && p[2] < 120),
            "official orange brand diamond is present"
        );
    }
}
