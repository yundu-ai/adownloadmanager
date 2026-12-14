use adm_ipc::MessageBody;
use dioxus::desktop::{
    Config, DesktopContext, LogicalSize, WeakDesktopContext, WindowBuilder, WindowCloseBehaviour,
};
use dioxus::prelude::*;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::app::IpcHandle;
use crate::i18n::{tr, Language};
use crate::prefs::save_prefs;
use crate::state::{ApplyOutcome, DesktopState};
use crate::window_ops::show_and_focus_window;
use crate::windows::complete::{CompleteWindow, CompleteWindowProps};
use crate::windows::drop_target::{DropTargetWindow, DropTargetWindowProps};
use crate::windows::offer::{OfferWindow, OfferWindowProps};
use crate::windows::progress::{format_progress_window_title, ProgressWindow, ProgressWindowProps};
use crate::windows::{WindowBridge, WindowHostCommand, WindowKey};

enum TrackedWindow {
    Opening,
    Open(WeakDesktopContext),
}

/// Deduplicated native OS multi-window orchestrator for Dioxus 0.7 Desktop.
/// Holds only `WeakDesktopContext` handles so child windows close and free cleanly.
#[derive(Clone, Default)]
pub struct WindowManager {
    inner: Rc<RefCell<ManagerInner>>,
}

impl PartialEq for WindowManager {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.inner, &other.inner)
    }
}

#[derive(Default)]
struct ManagerInner {
    windows: HashMap<WindowKey, TrackedWindow>,
    pending_close: HashSet<WindowKey>,
}

impl WindowManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_tracked(&self, key: &WindowKey) -> bool {
        let mut guard = self.inner.borrow_mut();
        match guard.windows.get(key) {
            Some(TrackedWindow::Opening) => true,
            Some(TrackedWindow::Open(weak)) => {
                if weak.upgrade().is_some() {
                    true
                } else {
                    guard.windows.remove(key);
                    false
                }
            }
            None => false,
        }
    }

    pub fn mark_closed(&self, key: &WindowKey) {
        let mut guard = self.inner.borrow_mut();
        guard.windows.remove(key);
        guard.pending_close.remove(key);
    }

    pub fn close(&self, key: &WindowKey) {
        let existing = {
            let mut guard = self.inner.borrow_mut();
            match guard.windows.remove(key) {
                Some(TrackedWindow::Opening) => {
                    guard.pending_close.insert(key.clone());
                    None
                }
                Some(TrackedWindow::Open(weak)) => {
                    guard.pending_close.remove(key);
                    weak.upgrade()
                }
                None => {
                    guard.pending_close.remove(key);
                    None
                }
            }
        };
        if let Some(win) = existing {
            win.close();
        }
    }

    pub fn close_all(&self) {
        let live: Vec<DesktopContext> = {
            let mut guard = self.inner.borrow_mut();
            let drained: Vec<(WindowKey, TrackedWindow)> = guard.windows.drain().collect();
            let mut open_wins = Vec::new();
            for (key, entry) in drained {
                match entry {
                    TrackedWindow::Opening => {
                        guard.pending_close.insert(key);
                    }
                    TrackedWindow::Open(weak) => {
                        if let Some(w) = weak.upgrade() {
                            open_wins.push(w);
                        }
                    }
                }
            }
            open_wins
        };
        for win in live {
            win.close();
        }
    }

    pub fn open_offer(&self, host: &DesktopContext, bridge: &WindowBridge, offer_id: String) {
        let key = WindowKey::Offer(offer_id.clone());
        let lang = bridge.snapshot().ui.language;
        let title = tr(lang).windows.offer_title.to_string();
        let bridge_c = bridge.clone();
        self.open_or_focus(
            host,
            key,
            move || {
                let dom = VirtualDom::new_with_props(
                    OfferWindow,
                    OfferWindowProps {
                        bridge: bridge_c,
                        offer_id,
                    },
                );
                let wb = WindowBuilder::new()
                    .with_title(title)
                    .with_inner_size(LogicalSize::new(540.0, 580.0))
                    .with_min_inner_size(LogicalSize::new(460.0, 440.0))
                    .with_always_on_top(true)
                    .with_resizable(true);
                (dom, child_config(wb))
            },
            false,
        );
    }

    pub fn open_drop_target(&self, host: &DesktopContext, bridge: &WindowBridge) {
        let key = WindowKey::DropTarget;
        let lang = bridge.snapshot().ui.language;
        let title = tr(lang).windows.drop_title.to_string();
        let bridge_c = bridge.clone();
        self.open_or_focus(
            host,
            key,
            move || {
                let dom = VirtualDom::new_with_props(
                    DropTargetWindow,
                    DropTargetWindowProps { bridge: bridge_c },
                );
                let wb = WindowBuilder::new()
                    .with_title(title)
                    .with_inner_size(LogicalSize::new(220.0, 156.0))
                    .with_min_inner_size(LogicalSize::new(220.0, 156.0))
                    .with_always_on_top(true)
                    .with_decorations(false)
                    .with_resizable(false);
                (dom, child_config(wb))
            },
            false,
        );
    }

    pub fn sync_drop_target(&self, host: &DesktopContext, bridge: &WindowBridge, enabled: bool) {
        if enabled {
            if !self.is_tracked(&WindowKey::DropTarget) {
                self.open_drop_target(host, bridge);
            }
        } else {
            self.close(&WindowKey::DropTarget);
        }
    }

    pub fn open_progress(
        &self,
        host: &DesktopContext,
        bridge: &WindowBridge,
        task_id: String,
        start_minimized: bool,
    ) {
        let key = WindowKey::Progress(task_id.clone());
        let snap = bridge.snapshot();
        let lang = snap.ui.language;
        let title = snap
            .tasks
            .get(&task_id)
            .map(|t| format_progress_window_title(t, lang))
            .unwrap_or_else(|| tr(lang).windows.progress_title.to_string());
        let bridge_c = bridge.clone();
        self.open_or_focus(
            host,
            key,
            move || {
                let dom = VirtualDom::new_with_props(
                    ProgressWindow,
                    ProgressWindowProps {
                        bridge: bridge_c,
                        task_id,
                    },
                );
                let wb = WindowBuilder::new()
                    .with_title(title)
                    .with_inner_size(LogicalSize::new(540.0, 460.0))
                    .with_min_inner_size(LogicalSize::new(440.0, 340.0))
                    .with_always_on_top(false)
                    .with_resizable(true);
                (dom, child_config(wb))
            },
            start_minimized,
        );
    }

    pub fn open_complete(&self, host: &DesktopContext, bridge: &WindowBridge, task_id: String) {
        let key = WindowKey::Complete(task_id.clone());
        let snap = bridge.snapshot();
        let lang: Language = snap.ui.language;
        let filename = snap
            .tasks
            .get(&task_id)
            .map(|t| t.filename.as_str())
            .unwrap_or("");
        let title = if filename.is_empty() {
            tr(lang).windows.complete_title.to_string()
        } else {
            format!("{} — {filename}", tr(lang).windows.complete_title)
        };
        let bridge_c = bridge.clone();
        self.open_or_focus(
            host,
            key,
            move || {
                let dom = VirtualDom::new_with_props(
                    CompleteWindow,
                    CompleteWindowProps {
                        bridge: bridge_c,
                        task_id,
                    },
                );
                let wb = WindowBuilder::new()
                    .with_title(title)
                    .with_inner_size(LogicalSize::new(470.0, 350.0))
                    .with_min_inner_size(LogicalSize::new(410.0, 300.0))
                    .with_always_on_top(false)
                    .with_resizable(true);
                (dom, child_config(wb))
            },
            false,
        );
    }

    fn open_or_focus(
        &self,
        host: &DesktopContext,
        key: WindowKey,
        build: impl FnOnce() -> (VirtualDom, Config),
        start_minimized: bool,
    ) {
        let existing_live = {
            let mut guard = self.inner.borrow_mut();
            guard.pending_close.remove(&key);
            match guard.windows.get(&key) {
                Some(TrackedWindow::Opening) => return,
                Some(TrackedWindow::Open(weak)) => {
                    if let Some(win) = weak.upgrade() {
                        Some(win)
                    } else {
                        guard.windows.remove(&key);
                        None
                    }
                }
                None => None,
            }
        };

        if let Some(win) = existing_live {
            if !start_minimized {
                show_and_focus_window(&win);
            }
            return;
        }

        self.inner
            .borrow_mut()
            .windows
            .insert(key.clone(), TrackedWindow::Opening);

        let (dom, cfg) = build();
        let pending = host.new_window(dom, cfg);
        let mgr = self.clone();
        spawn(async move {
            if let Ok(win) = pending.try_resolve().await {
                let should_close = {
                    let mut guard = mgr.inner.borrow_mut();
                    if guard.pending_close.remove(&key) {
                        guard.windows.remove(&key);
                        true
                    } else {
                        guard
                            .windows
                            .insert(key.clone(), TrackedWindow::Open(Rc::downgrade(&win)));
                        false
                    }
                };
                if should_close {
                    win.close();
                } else if start_minimized {
                    win.set_minimized(true);
                } else {
                    show_and_focus_window(&win);
                }
            } else {
                mgr.mark_closed(&key);
            }
        });
    }
}

fn child_config(window: WindowBuilder) -> Config {
    let mut cfg = Config::new()
        .with_window(window)
        .with_close_behaviour(WindowCloseBehaviour::WindowCloses)
        .with_exits_when_last_window_closes(false);
    if adm_platform::is_portable_mode() {
        cfg = cfg.with_data_directory(adm_platform::data_dir().join("webview"));
    }
    cfg
}

/// Apply reducer window lifecycle triggers (new/resolved offers, auto progress, auto complete).
pub fn apply_window_outcome(
    mgr: &WindowManager,
    host: &DesktopContext,
    bridge: &WindowBridge,
    state: &DesktopState,
    outcome: &ApplyOutcome,
) {
    for offer_id in &outcome.opened_offer_ids {
        mgr.open_offer(host, bridge, offer_id.clone());
    }
    for offer_id in &outcome.resolved_offer_ids {
        mgr.close(&WindowKey::Offer(offer_id.clone()));
    }
    if state.settings.auto_open_progress_window && !state.settings.silent_download_mode {
        let start_min = state.prefs.progress_start_minimized;
        for tid in &outcome.started_progress_task_ids {
            mgr.open_progress(host, bridge, tid.clone(), start_min);
        }
    }
    if state.prefs.show_complete_window && !state.settings.silent_download_mode {
        for tid in &outcome.completed_task_ids {
            mgr.open_complete(host, bridge, tid.clone());
        }
    }
}

/// Process host-bound commands emitted by independent child windows.
pub fn dispatch_host_command(
    cmd: WindowHostCommand,
    state: &mut Signal<DesktopState>,
    ipc: &IpcHandle,
    desktop: &DesktopContext,
    mgr: &WindowManager,
) {
    match cmd {
        WindowHostCommand::FocusMainWindow => {
            show_and_focus_window(desktop);
        }
        WindowHostCommand::HideDropTarget => {
            mgr.close(&WindowKey::DropTarget);
            let next_settings = {
                let mut st = state.write();
                st.settings.drop_target_enabled = false;
                st.settings.clone()
            };
            ipc.send(MessageBody::UpdateSettings {
                settings: next_settings,
            });
        }
        WindowHostCommand::ToggleSpeedLimiter => {
            let (enabled, limit_kbps) = {
                let mut st = state.write();
                st.settings.speed_limiter_enabled = !st.settings.speed_limiter_enabled;
                (
                    st.settings.speed_limiter_enabled,
                    st.settings.global_speed_limit_kbps,
                )
            };
            ipc.send(MessageBody::SetGlobalSpeedLimiter {
                enabled,
                limit_kbps,
            });
        }
        WindowHostCommand::SetProgressStartMinimized(enabled) => {
            let prefs = {
                let mut st = state.write();
                st.prefs.progress_start_minimized = enabled;
                st.prefs.clone()
            };
            save_prefs(&prefs);
        }
        WindowHostCommand::SelectTaskInMain(tid) => {
            state.write().select_single(&tid);
        }
        WindowHostCommand::DismissDuplicate(pending_id) => {
            state
                .write()
                .pending_duplicates
                .retain(|d| d.pending_id != pending_id);
        }
        WindowHostCommand::WindowClosed(key) => {
            mgr.mark_closed(&key);
        }
    }
}
