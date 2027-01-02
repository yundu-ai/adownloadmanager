//! Multi-window `winit` desktop GPU host built directly on crates.io Ironside `0.7.0` crates.

mod input;
mod runner;
mod window_table;

use std::time::Instant;

use ironside_core::component::Component;
use ironside_core::geometry::Size;
use ironside_core::types::Error;
use ironside_engine::bitmap::BitmapTextureRegistry;
use ironside_engine::runtime::Modifiers as KeyModifiers;
use ironside_platform::{
    WindowConfig, WindowControlError, WindowController, WindowHandle, WinitWindowController,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};

use runner::MultiWindowRunner;
use window_table::{HostWindow, WindowTable};

pub type WindowClosedHook = Box<dyn FnMut(WindowHandle)>;
pub(super) type WindowReadyHook<E> = Box<dyn FnMut(&WinitWindowController, DesktopEventProxy<E>)>;
pub(super) type MultiWindowEventHook<E> = Box<dyn FnMut(E, &mut MultiWindowContext<'_, E>)>;
pub(super) type CloseRequestedHook =
    Box<dyn FnMut(WindowHandle, &WinitWindowController) -> CloseAction>;
pub(super) type ResizedHook = Box<dyn FnMut(WindowHandle, Size<f32>, f32)>;

/// Action taken when the OS requests closing a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseAction {
    Close,
    Hide,
}

#[derive(Debug)]
pub(super) enum DesktopWakeEvent<E: Send + 'static> {
    Custom(E),
    AccessKit(ironside_platform::a11y::accesskit_winit::Event),
}

impl<E: Send + 'static> From<ironside_platform::a11y::accesskit_winit::Event>
    for DesktopWakeEvent<E>
{
    fn from(value: ironside_platform::a11y::accesskit_winit::Event) -> Self {
        Self::AccessKit(value)
    }
}

/// Thread-safe proxy used by background async tasks and tray callbacks to wake the UI thread.
pub struct DesktopEventProxy<E: Send + 'static = ()> {
    proxy: EventLoopProxy<DesktopWakeEvent<E>>,
}

impl<E: Send + 'static> Clone for DesktopEventProxy<E> {
    fn clone(&self) -> Self {
        Self {
            proxy: self.proxy.clone(),
        }
    }
}

impl<E: Send + 'static> DesktopEventProxy<E> {
    pub fn send_custom(&self, event: E) -> Result<(), String> {
        self.proxy
            .send_event(DesktopWakeEvent::Custom(event))
            .map_err(|_| "event loop closed".to_string())
    }
}

/// Lifecycle hooks registered with [`WinitHost::run_with_extensions`].
pub struct HostExtensionHooks<E: Send + 'static = ()> {
    pub on_window_ready: Option<WindowReadyHook<E>>,
    pub on_multi_window_event: Option<MultiWindowEventHook<E>>,
    pub on_window_close_requested: Option<CloseRequestedHook>,
    pub on_window_closed: Option<WindowClosedHook>,
    pub on_window_resized: Option<ResizedHook>,
    pub bitmap_registry: Option<BitmapTextureRegistry>,
}

impl<E: Send + 'static> Default for HostExtensionHooks<E> {
    fn default() -> Self {
        Self {
            on_window_ready: None,
            on_multi_window_event: None,
            on_window_close_requested: None,
            on_window_closed: None,
            on_window_resized: None,
            bitmap_registry: None,
        }
    }
}

/// UI-thread context for opening, controlling, and closing OS windows while sharing `!Send` signals.
pub struct MultiWindowContext<'a, E: Send + 'static> {
    pub(in crate::host) event_loop: &'a ActiveEventLoop,
    pub(in crate::host) table: &'a mut WindowTable,
    pub(in crate::host) shared_bitmaps: Option<&'a BitmapTextureRegistry>,
    pub(in crate::host) on_window_closed: Option<&'a mut WindowClosedHook>,
    pub(in crate::host) a11y_proxy: &'a EventLoopProxy<DesktopWakeEvent<E>>,
}

impl<'a, E: Send + 'static> MultiWindowContext<'a, E> {
    pub fn open_window<C: Component>(
        &mut self,
        config: WindowConfig,
        root: C,
    ) -> Result<WindowHandle, Error> {
        let handle = self.table.allocate_handle();
        let host_window = HostWindow::create(
            self.event_loop,
            handle,
            false,
            &config,
            Box::new(root),
            self.shared_bitmaps.cloned(),
            self.a11y_proxy,
        )?;
        self.table.insert(host_window);
        Ok(handle)
    }

    pub fn close_window(&mut self, handle: WindowHandle) -> bool {
        self.table.close_window(
            self.event_loop,
            handle,
            self.on_window_closed.as_deref_mut(),
        )
    }

    pub fn primary_handle(&self) -> Option<WindowHandle> {
        self.table.primary_handle()
    }

    pub fn controller(&self, handle: WindowHandle) -> Option<&WinitWindowController> {
        self.table.get_by_handle(handle).map(|w| &w.controller)
    }

    fn require_controller(
        &self,
        handle: WindowHandle,
    ) -> Result<&WinitWindowController, WindowControlError> {
        self.controller(handle).ok_or_else(|| {
            WindowControlError::Platform(format!("unknown window handle {}", handle.0))
        })
    }

    pub fn show_window(&self, handle: WindowHandle) -> Result<(), WindowControlError> {
        let ctrl = self.require_controller(handle)?;
        ctrl.show()?;
        ctrl.window().request_redraw();
        Ok(())
    }

    pub fn focus_window(&self, handle: WindowHandle) -> Result<(), WindowControlError> {
        self.require_controller(handle)?.focus()
    }

    pub fn set_window_title(
        &self,
        handle: WindowHandle,
        title: &str,
    ) -> Result<(), WindowControlError> {
        self.require_controller(handle)?.set_title(title)
    }

    pub fn exit(&mut self) {
        self.table.close_all(self.event_loop);
    }
}

pub struct WinitHost;

impl WinitHost {
    pub fn run_with_extensions<C: Component, E: Send + 'static>(
        config: WindowConfig,
        root: C,
        hooks: HostExtensionHooks<E>,
    ) -> Result<(), Error> {
        ironside_core::text::set_active_text_layout_engine(std::sync::Arc::new(
            ironside_render_gpu::CosmicTextLayoutEngine::new(),
        ));
        #[cfg(feature = "debug")]
        let _debug_guard = ironside_devtools::DebugModeGuard::from_env(&config.title);
        let event_loop = EventLoop::<DesktopWakeEvent<E>>::with_user_event()
            .build()
            .map_err(|err| Error::PlatformError(format!("failed to create event loop: {err}")))?;
        event_loop.set_control_flow(ControlFlow::Wait);

        let raw_proxy = event_loop.create_proxy();
        let proxy = DesktopEventProxy {
            proxy: raw_proxy.clone(),
        };

        let mut runner = MultiWindowRunner {
            primary_config: config,
            pending_root: Some(Box::new(root)),
            proxy,
            a11y_proxy: raw_proxy,
            hooks,
            table: WindowTable::new(),
            next_drop_handle: 1,
            modifiers: KeyModifiers::default(),
            started_at: Instant::now(),
            startup_error: None,
        };

        event_loop
            .run_app(&mut runner)
            .map_err(|err| Error::PlatformError(format!("event loop error: {err}")))?;

        if let Some(err) = runner.startup_error {
            return Err(err);
        }
        Ok(())
    }
}
