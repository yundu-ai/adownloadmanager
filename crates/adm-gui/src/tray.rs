use tracing::warn;
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::i18n::{tr, Language};
use crate::widgets::format_bytes;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    ToggleMainWindow,
    NewTask,
    ToggleSpeedLimiter,
    ToggleClipboardMonitor,
    ToggleDropTarget,
    PauseAll,
    ExitApp,
}

pub struct TrayHandle {
    tray: TrayIcon,
    speed_item: MenuItem,
    limiter_item: MenuItem,
    id_toggle_window: MenuId,
    id_new_task: MenuId,
    id_toggle_limiter: MenuId,
    id_toggle_clipboard: MenuId,
    id_toggle_drop_target: MenuId,
    id_pause_all: MenuId,
    id_exit: MenuId,
    last_speed_label: String,
    last_limiter_enabled: bool,
}

impl TrayHandle {
    pub fn try_create(lang: Language) -> Option<Self> {
        let s = tr(lang);
        let menu = Menu::new();
        let speed_item = MenuItem::new(format!("{}: 0 B/s", s.total_speed), false, None);
        let toggle_window = MenuItem::new(s.tray_toggle_window, true, None);
        let new_task = MenuItem::new(s.btn_new_task, true, None);
        let limiter_item = MenuItem::new(s.tray_toggle_limiter, true, None);
        let clipboard_item = MenuItem::new(s.tray_toggle_clipboard, true, None);
        let drop_target_item = MenuItem::new(s.tray_toggle_drop_target, true, None);
        let pause_all = MenuItem::new(s.btn_stop_all, true, None);
        let exit_item = MenuItem::new(s.tray_exit, true, None);

        let id_toggle_window = toggle_window.id().clone();
        let id_new_task = new_task.id().clone();
        let id_toggle_limiter = limiter_item.id().clone();
        let id_toggle_clipboard = clipboard_item.id().clone();
        let id_toggle_drop_target = drop_target_item.id().clone();
        let id_pause_all = pause_all.id().clone();
        let id_exit = exit_item.id().clone();

        let _ = menu.append(&speed_item);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&toggle_window);
        let _ = menu.append(&new_task);
        let _ = menu.append(&limiter_item);
        let _ = menu.append(&clipboard_item);
        let _ = menu.append(&drop_target_item);
        let _ = menu.append(&pause_all);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&exit_item);

        let icon = build_tray_icon()?;
        let tray = match TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("ADM")
            .with_icon(icon)
            .build()
        {
            Ok(t) => t,
            Err(e) => {
                warn!(error = %e, "system tray icon unavailable in current desktop session");
                return None;
            }
        };

        Some(Self {
            tray,
            speed_item,
            limiter_item,
            id_toggle_window,
            id_new_task,
            id_toggle_limiter,
            id_toggle_clipboard,
            id_toggle_drop_target,
            id_pause_all,
            id_exit,
            last_speed_label: String::new(),
            last_limiter_enabled: false,
        })
    }

    pub fn update_status(&mut self, lang: Language, total_speed_bps: u64, limiter_enabled: bool) {
        let s = tr(lang);
        let speed_label = format!("{}: {}/s", s.total_speed, format_bytes(total_speed_bps));
        if speed_label != self.last_speed_label {
            self.speed_item.set_text(&speed_label);
            let _ = self.tray.set_tooltip(Some(format!("ADM — {speed_label}")));
            self.last_speed_label = speed_label;
        }
        if limiter_enabled != self.last_limiter_enabled {
            let label = if limiter_enabled {
                s.btn_limiter_on
            } else {
                s.btn_limiter_off
            };
            self.limiter_item.set_text(label);
            self.last_limiter_enabled = limiter_enabled;
        }
    }

    pub fn poll_actions(&self) -> Vec<TrayAction> {
        let mut out = Vec::new();
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            if ev.id == self.id_toggle_window {
                out.push(TrayAction::ToggleMainWindow);
            } else if ev.id == self.id_new_task {
                out.push(TrayAction::NewTask);
            } else if ev.id == self.id_toggle_limiter {
                out.push(TrayAction::ToggleSpeedLimiter);
            } else if ev.id == self.id_toggle_clipboard {
                out.push(TrayAction::ToggleClipboardMonitor);
            } else if ev.id == self.id_toggle_drop_target {
                out.push(TrayAction::ToggleDropTarget);
            } else if ev.id == self.id_pause_all {
                out.push(TrayAction::PauseAll);
            } else if ev.id == self.id_exit {
                out.push(TrayAction::ExitApp);
            }
        }
        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = ev
            {
                out.push(TrayAction::ToggleMainWindow);
            }
        }
        out
    }
}

/// Generate a crisp 16x16 RGBA download-arrow icon programmatically so all 3 OSes work without external assets.
fn build_tray_icon() -> Option<Icon> {
    const W: usize = 16;
    const H: usize = 16;
    let mut rgba = vec![0u8; W * H * 4];
    for y in 0..H {
        for x in 0..W {
            let idx = (y * W + x) * 4;
            let in_bg = x >= 1 && x <= 14 && y >= 1 && y <= 14;
            let in_shaft = (x == 7 || x == 8) && (3..=9).contains(&y);
            let in_head = (y == 8 && (5..=10).contains(&x))
                || (y == 9 && (6..=9).contains(&x))
                || (y == 10 && (7..=8).contains(&x));
            let in_bar = y == 12 && (4..=11).contains(&x);

            if in_shaft || in_head || in_bar {
                rgba[idx..idx + 4].copy_from_slice(&[255, 255, 255, 255]);
            } else if in_bg {
                rgba[idx..idx + 4].copy_from_slice(&[37, 99, 235, 255]);
            }
        }
    }
    Icon::from_rgba(rgba, W as u32, H as u32).ok()
}
