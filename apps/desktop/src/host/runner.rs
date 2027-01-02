//! `winit::application::ApplicationHandler` runner driving multi-window events and redraws.

use std::time::Instant;

use ironside_core::component::Component;
use ironside_core::types::Error;
use ironside_engine::runtime::{
    ImeEventKind, Modifiers as KeyModifiers, PointerButton, PointerEventKind, PointerType,
    ScrollDelta,
};
use ironside_platform::{
    AccessKitAdapterEvent, WindowConfig, WindowController, map_winit_mouse_button,
};
use ironside_widget::set_system_color_scheme;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, Ime, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::window::WindowId;

use super::input::{
    dispatch_file_drop, map_cursor_icon, map_modifiers, map_winit_key_event, map_winit_theme,
};
use super::window_table::{HostWindow, WindowTable};
use super::{
    CloseAction, DesktopEventProxy, DesktopWakeEvent, HostExtensionHooks, MultiWindowContext,
};

pub(super) struct MultiWindowRunner<E: Send + 'static> {
    pub(super) primary_config: WindowConfig,
    pub(super) pending_root: Option<Box<dyn Component>>,
    pub(super) proxy: DesktopEventProxy<E>,
    pub(super) a11y_proxy: EventLoopProxy<DesktopWakeEvent<E>>,
    pub(super) hooks: HostExtensionHooks<E>,
    pub(super) table: WindowTable,
    pub(super) next_drop_handle: u64,
    pub(super) modifiers: KeyModifiers,
    pub(super) started_at: Instant,
    pub(super) startup_error: Option<Error>,
}

impl<E: Send + 'static> MultiWindowRunner<E> {
    fn sync_control_flow(&self, event_loop: &ActiveEventLoop) {
        if let Some(deadline) = self.table.earliest_deadline() {
            event_loop.set_control_flow(ControlFlow::WaitUntil(self.started_at + deadline));
        } else {
            event_loop.set_control_flow(ControlFlow::Wait);
        }
    }
}

impl<E: Send + 'static> ApplicationHandler<DesktopWakeEvent<E>> for MultiWindowRunner<E> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.table.primary_handle().is_some() {
            return;
        }
        let Some(root) = self.pending_root.take() else {
            return;
        };
        let handle = self.table.allocate_handle();
        let host_window = match HostWindow::create(
            event_loop,
            handle,
            true,
            &self.primary_config,
            root,
            self.hooks.bitmap_registry.clone(),
            &self.a11y_proxy,
        ) {
            Ok(w) => w,
            Err(err) => {
                self.startup_error = Some(err);
                event_loop.exit();
                return;
            }
        };
        if let Some(cb) = self.hooks.on_window_ready.as_mut() {
            cb(&host_window.controller, self.proxy.clone());
        }
        self.table.insert(host_window);
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: DesktopWakeEvent<E>) {
        match event {
            DesktopWakeEvent::Custom(custom) => {
                if let Some(cb) = self.hooks.on_multi_window_event.as_mut() {
                    let mut ctx = MultiWindowContext {
                        event_loop,
                        table: &mut self.table,
                        shared_bitmaps: self.hooks.bitmap_registry.as_ref(),
                        on_window_closed: self.hooks.on_window_closed.as_mut(),
                        a11y_proxy: &self.a11y_proxy,
                    };
                    cb(custom, &mut ctx);
                }
                self.table.flush_all();
            }
            DesktopWakeEvent::AccessKit(ak_event) => {
                let target_id = ak_event.window_id;
                if let Some(win) = self.table.get_mut(target_id) {
                    match win.a11y.handle_accesskit_event(ak_event) {
                        AccessKitAdapterEvent::Activated => {
                            let session = &mut win.session;
                            win.a11y.update_if_active(|| session.take_a11y_update(true));
                        }
                        AccessKitAdapterEvent::Deactivated => {
                            win.session.reset_a11y_baseline();
                        }
                        AccessKitAdapterEvent::Action(req) => {
                            if win.session.dispatch_accesskit_action(&req)
                                || win.session.needs_redraw()
                            {
                                win.window.request_redraw();
                            }
                            win.sync_ime();
                            win.sync_a11y();
                        }
                    }
                }
            }
        }
        self.sync_control_flow(event_loop);
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(win) = self.table.get_mut(window_id) else {
            return;
        };
        win.a11y.process_window_event(&win.window, &event);

        match event {
            WindowEvent::CloseRequested => {
                let handle = win.handle;
                let action = self
                    .hooks
                    .on_window_close_requested
                    .as_mut()
                    .map_or(CloseAction::Close, |cb| cb(handle, &win.controller));
                match action {
                    CloseAction::Hide => {
                        let _ = win.controller.hide();
                    }
                    CloseAction::Close => {
                        self.table.close_window(
                            event_loop,
                            handle,
                            self.hooks.on_window_closed.as_mut(),
                        );
                    }
                }
                return;
            }
            WindowEvent::ThemeChanged(theme) => {
                set_system_color_scheme(map_winit_theme(theme));
                self.table.flush_all();
            }
            WindowEvent::ModifiersChanged(mods) => {
                self.modifiers = map_modifiers(mods);
            }
            WindowEvent::CursorMoved { position, .. } => {
                win.cursor_pos = (position.x, position.y);
                let elapsed = self.started_at.elapsed();
                let time_dirty = win.session.advance_time(elapsed);
                if win.session.handle_physical_pointer(
                    PointerEventKind::Move,
                    position.x,
                    position.y,
                    PointerButton::Left,
                    PointerType::Mouse,
                    self.modifiers,
                ) || time_dirty
                {
                    win.window.request_redraw();
                    win.sync_a11y();
                }
                win.window
                    .set_cursor(map_cursor_icon(win.session.cursor_shape()));
            }
            WindowEvent::CursorLeft { .. } => {
                if win.session.handle_physical_pointer(
                    PointerEventKind::Leave,
                    win.cursor_pos.0,
                    win.cursor_pos.1,
                    PointerButton::Left,
                    PointerType::Mouse,
                    self.modifiers,
                ) {
                    win.window.request_redraw();
                    win.sync_a11y();
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if let Some(btn) = map_winit_mouse_button(button) {
                    let rt_btn = match btn {
                        ironside_platform::PointerButton::Left => PointerButton::Left,
                        ironside_platform::PointerButton::Middle => PointerButton::Middle,
                        ironside_platform::PointerButton::Right => PointerButton::Right,
                    };
                    let kind = match state {
                        ElementState::Pressed => PointerEventKind::Down,
                        ElementState::Released => PointerEventKind::Up,
                    };
                    let time_dirty = win.session.advance_time(self.started_at.elapsed());
                    if win.session.handle_physical_pointer(
                        kind,
                        win.cursor_pos.0,
                        win.cursor_pos.1,
                        rt_btn,
                        PointerType::Mouse,
                        self.modifiers,
                    ) || time_dirty
                    {
                        win.window.request_redraw();
                    }
                    win.sync_ime();
                    win.sync_a11y();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                // winit reports negative Y for scrolling down; Ironside adds delta to scroll_offset.
                let mapped = match delta {
                    MouseScrollDelta::LineDelta(x, y) => ScrollDelta::Lines(-x, -y),
                    MouseScrollDelta::PixelDelta(pos) => {
                        let scale = win.session.scale_factor();
                        ScrollDelta::Pixels(-(pos.x as f32) / scale, -(pos.y as f32) / scale)
                    }
                };
                if win.session.handle_wheel(
                    win.cursor_pos.0,
                    win.cursor_pos.1,
                    mapped,
                    self.modifiers,
                ) {
                    win.window.request_redraw();
                    win.sync_a11y();
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let Some(key) = map_winit_key_event(&event) {
                    if win.session.handle_keyboard(key, self.modifiers) {
                        win.window.request_redraw();
                    }
                    win.sync_ime();
                    win.sync_a11y();
                }
            }
            WindowEvent::Ime(ime) => {
                let kind = match ime {
                    Ime::Enabled => ImeEventKind::Enabled,
                    Ime::Preedit(text, cursor) => ImeEventKind::Preedit { text, cursor },
                    Ime::Commit(text) => ImeEventKind::Commit(text),
                    Ime::Disabled => ImeEventKind::Disabled,
                };
                if win.session.handle_ime(kind) {
                    win.window.request_redraw();
                }
                win.sync_ime();
                win.sync_a11y();
            }
            WindowEvent::HoveredFile(path) => {
                let drop_handle = self.next_drop_handle;
                self.next_drop_handle += 1;
                if dispatch_file_drop(
                    &mut win.session,
                    win.cursor_pos,
                    Some(path),
                    false,
                    drop_handle,
                ) {
                    win.window.request_redraw();
                }
            }
            WindowEvent::HoveredFileCancelled => {
                if dispatch_file_drop(&mut win.session, win.cursor_pos, None, false, 0) {
                    win.window.request_redraw();
                }
            }
            WindowEvent::DroppedFile(path) => {
                let drop_handle = self.next_drop_handle;
                self.next_drop_handle += 1;
                if dispatch_file_drop(
                    &mut win.session,
                    win.cursor_pos,
                    Some(path),
                    true,
                    drop_handle,
                ) {
                    win.window.request_redraw();
                }
            }
            WindowEvent::Resized(new_size) => {
                let handle = win.handle;
                let scale = win.window.scale_factor() as f32;
                let (logical, eff_scale) =
                    win.handle_resize(new_size.width, new_size.height, scale);
                if let Some(cb) = self.hooks.on_window_resized.as_mut() {
                    cb(handle, logical, eff_scale);
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                let handle = win.handle;
                let phys = win.window.inner_size();
                let (logical, eff_scale) =
                    win.handle_resize(phys.width, phys.height, scale_factor as f32);
                if let Some(cb) = self.hooks.on_window_resized.as_mut() {
                    cb(handle, logical, eff_scale);
                }
            }
            WindowEvent::RedrawRequested => {
                win.sync_window_theme();
                win.sync_bitmaps();
                if let Some(scene) = win.session.take_scene_if_needed() {
                    let _ = win.renderer.render_to_surface(&scene);
                }
                win.sync_a11y();
            }
            _ => {}
        }
        self.sync_control_flow(event_loop);
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let elapsed = self.started_at.elapsed();
        for win in self.table.values_mut() {
            if win.session.advance_time(elapsed) || win.has_pending_bitmap_sync() {
                win.window.request_redraw();
                win.sync_a11y();
            }
        }
        self.sync_control_flow(event_loop);
    }
}
