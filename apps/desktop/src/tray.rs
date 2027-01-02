//! System tray bridge reusing `adm_desktop_core::tray::{DesktopTray, TrayAction}` with all 7
//! desktop actions wired into Ironside's `DesktopEventProxy`.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use adm_desktop_core::i18n::Language;
use adm_desktop_core::state::{ActiveDialog, ActiveView};
use adm_desktop_core::tray::{DesktopTray, TrayAction};
use adm_ipc::MessageBody;
use crate::host::{DesktopEventProxy, MultiWindowContext};
use muda::MenuEvent;
use tray_icon::TrayIconEvent;

use crate::app::AppEvent;
use crate::context::AppCtx;
use crate::windows::WindowManager;

pub struct IronsideTray {
    tray: DesktopTray,
}

impl IronsideTray {
    pub fn try_install(
        lang: Language,
        proxy: DesktopEventProxy<AppEvent>,
    ) -> Option<Rc<RefCell<Self>>> {
        let tray = DesktopTray::try_create(lang)?;
        let holder = Rc::new(RefCell::new(Self { tray }));

        // Capture action lookup via the `DesktopTray` menu IDs on a lightweight static map.
        let holder_menu = Rc::clone(&holder);
        let menu_proxy = proxy.clone();
        // `muda::MenuEvent` handlers run on a global callback; resolve menu IDs on the UI thread
        // by forwarding the raw `MenuId` string via `AppEvent::TrayMenuId`.
        drop(holder_menu);
        MenuEvent::set_event_handler(Some(Arc::new(move |ev: MenuEvent| {
            let _ = menu_proxy.send_custom(AppEvent::TrayMenuId(ev.id().0.clone()));
        })));
        TrayIconEvent::set_event_handler(Some(move |ev: TrayIconEvent| {
            if let Some(action) = DesktopTray::action_for_tray_event(&ev) {
                let _ = proxy.send_custom(AppEvent::Tray(action));
            }
        }));

        Some(holder)
    }

    pub fn action_for_id_str(&self, raw_id: &str) -> Option<TrayAction> {
        let menu_id = muda::MenuId::new(raw_id);
        self.tray.action_for_menu_id(&menu_id)
    }

    pub fn update_status(&mut self, lang: Language, total_speed_bps: u64, limiter_enabled: bool) {
        self.tray
            .update_status(lang, total_speed_bps, limiter_enabled);
    }
}

pub fn handle_tray_action(
    action: TrayAction,
    ctx: &AppCtx,
    host: &mut MultiWindowContext<'_, AppEvent>,
    mgr: &mut WindowManager,
) {
    match action {
        TrayAction::ToggleMainWindow => {
            if let Some(primary) = host.primary_handle() {
                let _ = host.show_window(primary);
                let _ = host.focus_window(primary);
            }
        }
        TrayAction::NewDownload => {
            if let Some(primary) = host.primary_handle() {
                let _ = host.show_window(primary);
                let _ = host.focus_window(primary);
            }
            ctx.update_state(|st| {
                st.ui.active_view = ActiveView::Tasks;
                st.open_dialog(ActiveDialog::AddDownload { initial_url: None });
            });
        }
        TrayAction::ToggleSpeedLimiter => {
            let (enabled, limit_kbps) = ctx.update_state(|st| {
                st.settings.speed_limiter_enabled = !st.settings.speed_limiter_enabled;
                (
                    st.settings.speed_limiter_enabled,
                    st.settings.global_speed_limit_kbps,
                )
            });
            ctx.ipc.send(MessageBody::SetGlobalSpeedLimiter {
                enabled,
                limit_kbps,
            });
        }
        TrayAction::ToggleClipboardMonitor => {
            let settings = ctx.update_state(|st| {
                st.settings.clipboard_monitor_enabled = !st.settings.clipboard_monitor_enabled;
                st.settings.clone()
            });
            ctx.ipc.send(MessageBody::UpdateSettings { settings });
        }
        TrayAction::ToggleDropTarget => {
            let (enabled, settings) = ctx.update_state(|st| {
                st.settings.drop_target_enabled = !st.settings.drop_target_enabled;
                (st.settings.drop_target_enabled, st.settings.clone())
            });
            mgr.sync_drop_target(ctx, host, enabled);
            ctx.ipc.send(MessageBody::UpdateSettings { settings });
        }
        TrayAction::StopAll => {
            ctx.ipc.send_and_refresh_tasks(MessageBody::PauseAllTasks);
        }
        TrayAction::Quit => {
            mgr.close_all(host);
            ctx.ipc.shutdown();
            host.exit();
        }
    }
}
