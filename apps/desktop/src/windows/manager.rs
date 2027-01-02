//! Deduplicated multi-window orchestrator mapping `WindowKey` <-> Ironside `WindowHandle` and
//! coordinating `ApplyOutcome` triggers and `WindowHostCommand` callbacks with `MultiWindowContext`.

use std::collections::HashMap;

use adm_desktop_core::i18n::{Language, tr};
use adm_desktop_core::prefs::save_prefs;
use adm_desktop_core::state::{ApplyOutcome, DesktopState};
use adm_desktop_core::window_types::{WindowHostCommand, WindowKey};
use adm_ipc::MessageBody;
use ironside_platform::{WindowConfig, WindowController, WindowHandle};
use crate::host::MultiWindowContext;

use crate::app::AppEvent;
use crate::context::AppCtx;
use crate::windows::complete::CompleteWindow;
use crate::windows::drop_target::DropTargetWindow;
use crate::windows::offer::OfferWindow;
use crate::windows::progress::{ProgressWindow, format_progress_window_title};

/// Pure `WindowConfig` builder for each child window kind (unit-testable without a display server).
pub fn build_child_window_config(
    key: &WindowKey,
    state: &DesktopState,
    start_minimized: bool,
) -> WindowConfig {
    let lang = state.ui.language;
    let w = tr(lang).windows;
    match key {
        WindowKey::Offer(_) => WindowConfig::new(w.offer_title, 520, 460)
            .with_min_size(460, 400)
            .with_always_on_top(true),
        WindowKey::DropTarget => WindowConfig::new(w.drop_title, 240, 176)
            .with_min_size(220, 156)
            .with_resizable(false)
            .with_decorations(false)
            .with_always_on_top(true),
        WindowKey::Progress(tid) => {
            let title = format_progress_window_title(state.tasks.get(tid), lang);
            WindowConfig::new(title, 480, 320)
                .with_min_size(420, 260)
                .with_start_minimized(start_minimized)
        }
        WindowKey::Complete(_) => {
            WindowConfig::new(w.complete_title, 460, 280).with_min_size(400, 240)
        }
    }
}

#[derive(Default)]
pub struct WindowManager {
    key_to_handle: HashMap<WindowKey, WindowHandle>,
    handle_to_key: HashMap<WindowHandle, WindowKey>,
}

impl WindowManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn open_count(&self) -> usize {
        self.key_to_handle.len()
    }

    pub fn is_open(&self, key: &WindowKey) -> bool {
        self.key_to_handle.contains_key(key)
    }

    /// Track a newly opened handle directly (used by unit tests and `open_or_focus`).
    pub fn track(&mut self, key: WindowKey, handle: WindowHandle) {
        self.key_to_handle.insert(key.clone(), handle);
        self.handle_to_key.insert(handle, key);
    }

    /// Opens a real OS child window via Ironside's `MultiWindowContext`, or focuses the existing
    /// instance if `key` is already open.
    pub fn open_or_focus(
        &mut self,
        ctx: &AppCtx,
        host: &mut MultiWindowContext<'_, AppEvent>,
        key: WindowKey,
        start_minimized: bool,
    ) {
        if let Some(&existing) = self.key_to_handle.get(&key) {
            let _ = host.show_window(existing);
            let _ = host.focus_window(existing);
            return;
        }
        let st = ctx.state.get();
        let cfg = build_child_window_config(&key, &st, start_minimized);
        let opened = match &key {
            WindowKey::Offer(offer_id) => {
                host.open_window(cfg, OfferWindow::new(ctx.clone(), offer_id.clone()))
            }
            WindowKey::DropTarget => host.open_window(cfg, DropTargetWindow::new(ctx.clone())),
            WindowKey::Progress(tid) => {
                host.open_window(cfg, ProgressWindow::new(ctx.clone(), tid.clone()))
            }
            WindowKey::Complete(tid) => {
                host.open_window(cfg, CompleteWindow::new(ctx.clone(), tid.clone()))
            }
        };
        if let Ok(handle) = opened {
            self.track(key, handle);
        }
    }

    pub fn close(&mut self, host: &mut MultiWindowContext<'_, AppEvent>, key: &WindowKey) {
        if let Some(handle) = self.key_to_handle.remove(key) {
            self.handle_to_key.remove(&handle);
            let _ = host.close_window(handle);
        }
    }

    pub fn drag(&self, host: &MultiWindowContext<'_, AppEvent>, key: &WindowKey) {
        if let Some(&handle) = self.key_to_handle.get(key)
            && let Some(ctrl) = host.controller(handle)
        {
            let _ = ctrl.drag_window();
        }
    }

    pub fn sync_drop_target(
        &mut self,
        ctx: &AppCtx,
        host: &mut MultiWindowContext<'_, AppEvent>,
        enabled: bool,
    ) {
        if enabled {
            if !self.is_open(&WindowKey::DropTarget) {
                self.open_or_focus(ctx, host, WindowKey::DropTarget, false);
            }
        } else if self.is_open(&WindowKey::DropTarget) {
            self.close(host, &WindowKey::DropTarget);
        }
    }

    /// Refreshes OS titles for all open independent Progress windows and processes lifecycle
    /// transitions emitted by the state reducer.
    pub fn apply_outcome(
        &mut self,
        ctx: &AppCtx,
        host: &mut MultiWindowContext<'_, AppEvent>,
        state: &DesktopState,
        outcome: &ApplyOutcome,
    ) {
        // Refresh titles of any open progress windows.
        let lang: Language = state.ui.language;
        for (key, &handle) in &self.key_to_handle {
            if let WindowKey::Progress(tid) = key {
                let title = format_progress_window_title(state.tasks.get(tid), lang);
                let _ = host.set_window_title(handle, &title);
            }
        }

        for offer_id in &outcome.opened_offer_ids {
            self.open_or_focus(ctx, host, WindowKey::Offer(offer_id.clone()), false);
        }
        for offer_id in &outcome.resolved_offer_ids {
            self.close(host, &WindowKey::Offer(offer_id.clone()));
        }
        if state.settings.auto_open_progress_window {
            let start_min = state.prefs.progress_start_minimized;
            for tid in &outcome.started_progress_task_ids {
                self.open_or_focus(ctx, host, WindowKey::Progress(tid.clone()), start_min);
            }
        }
        if state.prefs.show_complete_window && !state.settings.silent_download_mode {
            for tid in &outcome.completed_task_ids {
                self.close(host, &WindowKey::Progress(tid.clone()));
                self.open_or_focus(ctx, host, WindowKey::Complete(tid.clone()), false);
            }
        }
    }

    pub fn dispatch_host_command(
        &mut self,
        ctx: &AppCtx,
        host: &mut MultiWindowContext<'_, AppEvent>,
        cmd: WindowHostCommand,
    ) {
        match cmd {
            WindowHostCommand::FocusMainWindow => {
                if let Some(primary) = host.primary_handle() {
                    let _ = host.show_window(primary);
                    let _ = host.focus_window(primary);
                }
            }
            WindowHostCommand::HideDropTarget => {
                self.close(host, &WindowKey::DropTarget);
                let settings = ctx.update_state(|st| {
                    st.settings.drop_target_enabled = false;
                    st.settings.clone()
                });
                ctx.ipc.send(MessageBody::UpdateSettings { settings });
            }
            WindowHostCommand::ToggleSpeedLimiter => {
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
            WindowHostCommand::SetProgressStartMinimized(enabled) => {
                let prefs = ctx.update_state(|st| {
                    st.prefs.progress_start_minimized = enabled;
                    st.prefs.clone()
                });
                save_prefs(&prefs);
            }
            WindowHostCommand::SelectTaskInMain(tid) => {
                ctx.update_state(|st| st.select_single(&tid));
            }
            WindowHostCommand::DismissDuplicate(pending_id) => {
                ctx.update_state(|st| {
                    st.pending_duplicates.retain(|d| d.pending_id != pending_id);
                });
            }
            WindowHostCommand::WindowClosed(key) => {
                if let Some(handle) = self.key_to_handle.remove(&key) {
                    self.handle_to_key.remove(&handle);
                }
            }
        }
    }

    pub fn on_window_closed(&mut self, handle: WindowHandle) {
        if let Some(key) = self.handle_to_key.remove(&handle) {
            self.key_to_handle.remove(&key);
        }
    }

    pub fn take_all_handles(&mut self) -> Vec<WindowHandle> {
        let handles: Vec<WindowHandle> = self.handle_to_key.keys().copied().collect();
        self.key_to_handle.clear();
        self.handle_to_key.clear();
        handles
    }

    pub fn close_all(&mut self, host: &mut MultiWindowContext<'_, AppEvent>) {
        for handle in self.take_all_handles() {
            let _ = host.close_window(handle);
        }
    }
}
