pub mod complete;
pub mod drop_target;
pub mod manager;
pub mod offer;
pub mod progress;

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;

use dioxus::desktop::DesktopContext;
use dioxus::prelude::*;
use std::sync::Arc;
use tokio::sync::{mpsc, watch};

use crate::app::{IpcHandle, DIALOGS_CSS, INSPECTOR_CSS, LAYOUT_CSS, THEME_CSS};
use crate::prefs::ThemeMode;
use crate::state::DesktopState;

pub const WINDOWS_CSS: &str = include_str!("../../assets/windows.css");

/// Unique identity for each independent native OS window managed by `WindowManager`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum WindowKey {
    Offer(String),
    DropTarget,
    Progress(String),
    Complete(String),
}

/// Lightweight host commands sent from independent child windows back to the main window host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowHostCommand {
    FocusMainWindow,
    HideDropTarget,
    ToggleSpeedLimiter,
    SetProgressStartMinimized(bool),
    SelectTaskInMain(String),
    DismissDuplicate(String),
    WindowClosed(WindowKey),
}

/// Shared reactive bridge connecting all independent Dioxus native windows to the single
/// live `DesktopState` feed and shared `AdmWsClient` IPC dispatcher.
#[derive(Clone)]
pub struct WindowBridge {
    state_tx: Arc<watch::Sender<DesktopState>>,
    ipc: IpcHandle,
    host_tx: mpsc::UnboundedSender<WindowHostCommand>,
}

impl PartialEq for WindowBridge {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.state_tx, &other.state_tx) && self.ipc == other.ipc
    }
}

impl WindowBridge {
    pub fn new(
        initial_state: DesktopState,
        ipc: IpcHandle,
    ) -> (Self, mpsc::UnboundedReceiver<WindowHostCommand>) {
        let (state_tx, _) = watch::channel(initial_state);
        let (host_tx, host_rx) = mpsc::unbounded_channel();
        (
            Self {
                state_tx: Arc::new(state_tx),
                ipc,
                host_tx,
            },
            host_rx,
        )
    }

    /// Construct a deterministic standalone bridge for `dioxus_ssr::render_element` tests.
    pub fn for_test(initial_state: DesktopState) -> Self {
        let (bridge, _rx) = Self::new(initial_state, IpcHandle::noop());
        bridge
    }

    pub fn publish(&self, state: DesktopState) {
        let _ = self.state_tx.send(state);
    }

    pub fn snapshot(&self) -> DesktopState {
        self.state_tx.borrow().clone()
    }

    pub fn subscribe(&self) -> watch::Receiver<DesktopState> {
        self.state_tx.subscribe()
    }

    pub fn ipc(&self) -> IpcHandle {
        self.ipc.clone()
    }

    pub fn send_host(&self, cmd: WindowHostCommand) {
        let _ = self.host_tx.send(cmd);
    }
}

/// Subscribe a child window to live `DesktopState` updates from the main window bridge,
/// and notify the host when this window unmounts.
pub fn use_child_window_state(bridge: &WindowBridge, key: WindowKey) -> Signal<DesktopState> {
    let mut state = use_signal(|| bridge.snapshot());
    let is_desktop = use_hook(|| try_consume_context::<DesktopContext>().is_some());

    let bridge_sub = bridge.clone();
    use_hook(move || {
        if is_desktop {
            let mut rx = bridge_sub.subscribe();
            spawn(async move {
                while rx.changed().await.is_ok() {
                    let latest = rx.borrow_and_update().clone();
                    state.set(latest);
                }
            });
        }
    });

    let bridge_drop = bridge.clone();
    use_drop(move || {
        bridge_drop.send_host(WindowHostCommand::WindowClosed(key));
    });

    state
}

/// Shared themed WebView container embedding `b38CxuajQ` CSS tokens inside every child OS window.
#[component]
pub fn WindowShell(
    state: Signal<DesktopState>,
    testid: &'static str,
    #[props(default)] compact: bool,
    children: Element,
) -> Element {
    let snap = state.read();
    let theme = snap.ui.theme;
    let preset = snap.ui.preset;
    let density = snap.ui.density;
    let reduced_motion = snap.ui.reduced_motion;
    let lang = snap.ui.language;
    let accent = snap.ui.accent_color.trim().to_string();
    drop(snap);

    let base_cls = if compact {
        "adm-drop-shell"
    } else {
        "adm-win-shell"
    };
    let shell_class = if theme == ThemeMode::Dark {
        format!("{base_cls} dark")
    } else {
        base_cls.to_string()
    };
    let shell_style = if accent.is_empty() {
        String::new()
    } else {
        format!("--accent-brand: {accent};")
    };

    rsx! {
        style { dangerous_inner_html: "{THEME_CSS}" }
        style { dangerous_inner_html: "{LAYOUT_CSS}" }
        style { dangerous_inner_html: "{INSPECTOR_CSS}" }
        style { dangerous_inner_html: "{DIALOGS_CSS}" }
        style { dangerous_inner_html: "{WINDOWS_CSS}" }
        div {
            class: "{shell_class}",
            style: "{shell_style}",
            "data-testid": "{testid}",
            "data-theme": "{theme.as_str()}",
            "data-preset": "{preset.as_str()}",
            "data-density": "{density.as_str()}",
            "data-reduced-motion": if reduced_motion { "true" } else { "false" },
            "data-lang": "{lang.code()}",
            {children}
        }
    }
}
