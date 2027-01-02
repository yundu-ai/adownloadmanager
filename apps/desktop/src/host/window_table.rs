//! Per-window GPU surface, `DesktopSession`, bitmap texture sync, and multi-window lifecycle table.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Duration;

use ironside::DesktopSession;
use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Size;
use ironside_core::types::Error;
use ironside_engine::bitmap::{BitmapSyncState, BitmapTextureRegistry};
use ironside_platform::{
    WindowConfig, WindowController, WindowHandle, WinitAccessKitAdapter, WinitWindowController,
};
use ironside_render_gpu::GpuRenderer;
use ironside_widget::{ThemeMode, set_system_color_scheme, theme_signal};
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::window::{Theme, Window, WindowId};

use super::input::{build_window_attributes, map_winit_theme, sanitize_scale};
use super::{DesktopWakeEvent, WindowClosedHook};

pub(super) struct BoxedRoot(pub(super) Box<dyn Component>);

impl Component for BoxedRoot {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        self.0.build(ctx)
    }

    fn on_mount(&mut self) {
        self.0.on_mount();
    }

    fn on_unmount(&mut self) {
        self.0.on_unmount();
    }
}

pub(super) struct HostWindow {
    pub(super) handle: WindowHandle,
    pub(super) is_primary: bool,
    pub(super) window: Arc<Window>,
    pub(super) controller: WinitWindowController,
    pub(super) renderer: GpuRenderer,
    pub(super) session: DesktopSession,
    pub(super) a11y: WinitAccessKitAdapter,
    pub(super) cursor_pos: (f64, f64),
    pub(super) applied_theme: Option<Option<Theme>>,
    bitmap_registry: Option<BitmapTextureRegistry>,
    bitmap_sync: BitmapSyncState,
}

impl HostWindow {
    pub(super) fn create<E: Send + 'static>(
        event_loop: &ActiveEventLoop,
        handle: WindowHandle,
        is_primary: bool,
        config: &WindowConfig,
        root: Box<dyn Component>,
        shared_bitmaps: Option<BitmapTextureRegistry>,
        a11y_proxy: &EventLoopProxy<DesktopWakeEvent<E>>,
    ) -> Result<Self, Error> {
        let attrs = build_window_attributes(config);
        let window = Arc::new(
            event_loop
                .create_window(attrs)
                .map_err(|err| Error::PlatformError(format!("failed to create window: {err}")))?,
        );
        if is_primary && let Some(theme) = window.theme() {
            set_system_color_scheme(map_winit_theme(theme));
        }

        let scale = sanitize_scale(window.scale_factor() as f32);
        let phys = window.inner_size();
        let logical = Size::new(
            (phys.width as f32 / scale).max(1.0),
            (phys.height as f32 / scale).max(1.0),
        );

        let renderer = GpuRenderer::new_with_surface(Arc::clone(&window), logical, scale)?;
        let mut session = DesktopSession::with_scale(BoxedRoot(root), logical, scale);
        session.focus_next();

        let a11y = WinitAccessKitAdapter::new(event_loop, &window, a11y_proxy.clone());
        let controller = WinitWindowController::new(Arc::clone(&window));

        if !config.start_minimized {
            window.set_visible(true);
            window.request_redraw();
        } else {
            let _ = controller.set_minimized(true);
        }

        let mut host = Self {
            handle,
            is_primary,
            window,
            controller,
            renderer,
            session,
            a11y,
            cursor_pos: (0.0, 0.0),
            applied_theme: None,
            bitmap_registry: shared_bitmaps,
            bitmap_sync: BitmapSyncState::new(),
        };
        host.sync_window_theme();
        Ok(host)
    }

    pub(super) fn sync_window_theme(&mut self) {
        let desired = match theme_signal().get_untracked().mode {
            ThemeMode::Light => Some(Theme::Light),
            ThemeMode::Dark => Some(Theme::Dark),
            ThemeMode::System => None,
        };
        if self.applied_theme != Some(desired) {
            self.applied_theme = Some(desired);
            self.window.set_theme(desired);
        }
    }

    pub(super) fn sync_ime(&self) {
        if let Some(rect) = self.session.ime_cursor_area() {
            self.window.set_ime_allowed(true);
            self.window.set_ime_cursor_area(
                LogicalPosition::new(rect.x, rect.y),
                LogicalSize::new(rect.width.max(1.0), rect.height.max(1.0)),
            );
        } else {
            self.window.set_ime_allowed(false);
        }
    }

    pub(super) fn sync_a11y(&mut self) {
        let session = &mut self.session;
        self.a11y
            .update_if_active(|| session.take_a11y_update(false));
    }

    pub(super) fn has_pending_bitmap_sync(&self) -> bool {
        self.bitmap_registry
            .as_ref()
            .is_some_and(|reg| reg.has_pending_sync(&self.bitmap_sync))
    }

    pub(super) fn sync_bitmaps(&mut self) {
        let Some(reg) = self.bitmap_registry.as_ref() else {
            return;
        };
        let plan = reg.plan_sync(&self.bitmap_sync, false);
        for id in plan.removals {
            self.renderer.remove_rgba_texture(id);
            self.bitmap_sync.mark_removed(id);
        }
        for (id, rev, bitmap) in plan.uploads {
            if self
                .renderer
                .upload_rgba_texture(id, bitmap.width(), bitmap.height(), bitmap.rgba())
                .is_ok()
            {
                self.bitmap_sync.mark_uploaded(id, rev);
            }
        }
        self.bitmap_sync.mark_synced(plan.target_revision);
    }

    pub(super) fn flush_and_request_redraw(&mut self) -> bool {
        let changed = self.session.flush() || self.has_pending_bitmap_sync();
        if changed {
            self.window.request_redraw();
            self.sync_a11y();
        }
        changed
    }

    pub(super) fn handle_resize(&mut self, phys_w: u32, phys_h: u32, scale: f32) -> (Size<f32>, f32) {
        self.session.resize(phys_w, phys_h, scale);
        let logical = self.session.logical_size();
        let eff_scale = self.session.scale_factor();
        self.renderer.resize(logical, eff_scale);
        self.window.request_redraw();
        self.sync_a11y();
        (logical, eff_scale)
    }
}

pub(super) struct WindowTable {
    windows: HashMap<WindowId, HostWindow>,
    handle_to_id: BTreeMap<WindowHandle, WindowId>,
    primary_handle: Option<WindowHandle>,
    next_handle: u64,
}

impl WindowTable {
    pub(super) fn new() -> Self {
        Self {
            windows: HashMap::new(),
            handle_to_id: BTreeMap::new(),
            primary_handle: None,
            next_handle: 1,
        }
    }

    pub(super) fn allocate_handle(&mut self) -> WindowHandle {
        let handle = WindowHandle(self.next_handle);
        self.next_handle += 1;
        handle
    }

    pub(super) fn insert(&mut self, win: HostWindow) {
        let id = win.window.id();
        let handle = win.handle;
        if win.is_primary {
            self.primary_handle = Some(handle);
        }
        self.handle_to_id.insert(handle, id);
        self.windows.insert(id, win);
    }

    pub(super) fn primary_handle(&self) -> Option<WindowHandle> {
        self.primary_handle
    }

    pub(super) fn get_mut(&mut self, id: WindowId) -> Option<&mut HostWindow> {
        self.windows.get_mut(&id)
    }

    pub(super) fn get_by_handle(&self, handle: WindowHandle) -> Option<&HostWindow> {
        let id = self.handle_to_id.get(&handle)?;
        self.windows.get(id)
    }

    pub(super) fn values_mut(&mut self) -> impl Iterator<Item = &mut HostWindow> {
        self.windows.values_mut()
    }

    pub(super) fn earliest_deadline(&self) -> Option<Duration> {
        self.windows
            .values()
            .filter_map(|w| w.session.next_deadline())
            .min()
    }

    pub(super) fn flush_all(&mut self) {
        for win in self.windows.values_mut() {
            let _ = win.flush_and_request_redraw();
        }
    }

    pub(super) fn close_window(
        &mut self,
        event_loop: &ActiveEventLoop,
        handle: WindowHandle,
        on_closed: Option<&mut WindowClosedHook>,
    ) -> bool {
        let Some(id) = self.handle_to_id.remove(&handle) else {
            return false;
        };
        if let Some(mut win) = self.windows.remove(&id) {
            win.session.runtime_mut().unmount();
            let is_primary = win.is_primary;
            if let Some(cb) = on_closed {
                cb(handle);
            }
            if is_primary {
                self.close_all(event_loop);
            }
            return true;
        }
        false
    }

    pub(super) fn close_all(&mut self, event_loop: &ActiveEventLoop) {
        for (_, mut win) in self.windows.drain() {
            win.session.runtime_mut().unmount();
        }
        self.handle_to_id.clear();
        self.primary_handle = None;
        event_loop.exit();
    }
}
