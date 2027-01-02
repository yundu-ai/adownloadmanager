//! `winit` input, cursor, theme, and file-drop helpers for the local Ironside desktop host.

use std::path::PathBuf;

use ironside::DesktopSession;
use ironside_core::geometry::Point;
use ironside_core::style::CursorShape;
use ironside_engine::runtime::{
    DropPayload, DroppedFile, Event, ExternalDropEvent, ExternalDropKind, Key, Modifiers,
};
use ironside_platform::{WindowConfig, decode_uri_list, map_winit_modifiers};
use ironside_widget::SystemColorScheme;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, KeyEvent, Modifiers as WinitModifiers};
use winit::keyboard::{Key as WinitKey, NamedKey};
use winit::window::{CursorIcon, Theme, Window, WindowAttributes, WindowLevel};

pub(super) fn sanitize_scale(scale: f32) -> f32 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

pub(super) fn map_winit_theme(theme: Theme) -> SystemColorScheme {
    match theme {
        Theme::Light => SystemColorScheme::Light,
        Theme::Dark => SystemColorScheme::Dark,
    }
}

pub(super) fn map_modifiers(mods: WinitModifiers) -> Modifiers {
    let mapped = map_winit_modifiers(mods.state());
    Modifiers {
        shift: mapped.shift,
        ctrl: mapped.ctrl,
        alt: mapped.alt,
        meta: mapped.meta,
    }
}

pub(super) fn map_cursor_icon(shape: CursorShape) -> CursorIcon {
    match shape {
        CursorShape::Default => CursorIcon::Default,
        CursorShape::Pointer => CursorIcon::Pointer,
        CursorShape::Text => CursorIcon::Text,
        CursorShape::ColResize => CursorIcon::ColResize,
        CursorShape::RowResize => CursorIcon::RowResize,
        CursorShape::NotAllowed => CursorIcon::NotAllowed,
        CursorShape::Grab => CursorIcon::Grab,
        CursorShape::Grabbing => CursorIcon::Grabbing,
    }
}

pub(super) fn map_winit_key_event(event: &KeyEvent) -> Option<Key> {
    if event.state != ElementState::Pressed {
        return None;
    }
    match &event.logical_key {
        WinitKey::Named(NamedKey::Enter) => Some(Key::Enter),
        WinitKey::Named(NamedKey::Escape) => Some(Key::Escape),
        WinitKey::Named(NamedKey::Backspace) => Some(Key::Backspace),
        WinitKey::Named(NamedKey::Delete) => Some(Key::Delete),
        WinitKey::Named(NamedKey::Home) => Some(Key::Home),
        WinitKey::Named(NamedKey::End) => Some(Key::End),
        WinitKey::Named(NamedKey::PageUp) => Some(Key::PageUp),
        WinitKey::Named(NamedKey::PageDown) => Some(Key::PageDown),
        WinitKey::Named(NamedKey::Insert) => Some(Key::Insert),
        WinitKey::Named(NamedKey::Space) => Some(Key::Space),
        WinitKey::Named(NamedKey::Tab) => Some(Key::Tab),
        WinitKey::Named(NamedKey::ArrowUp) => Some(Key::ArrowUp),
        WinitKey::Named(NamedKey::ArrowDown) => Some(Key::ArrowDown),
        WinitKey::Named(NamedKey::ArrowLeft) => Some(Key::ArrowLeft),
        WinitKey::Named(NamedKey::ArrowRight) => Some(Key::ArrowRight),
        WinitKey::Named(NamedKey::F1) => Some(Key::F(1)),
        WinitKey::Named(NamedKey::F2) => Some(Key::F(2)),
        WinitKey::Named(NamedKey::F3) => Some(Key::F(3)),
        WinitKey::Named(NamedKey::F4) => Some(Key::F(4)),
        WinitKey::Named(NamedKey::F5) => Some(Key::F(5)),
        WinitKey::Named(NamedKey::F6) => Some(Key::F(6)),
        WinitKey::Named(NamedKey::F7) => Some(Key::F(7)),
        WinitKey::Named(NamedKey::F8) => Some(Key::F(8)),
        WinitKey::Named(NamedKey::F9) => Some(Key::F(9)),
        WinitKey::Named(NamedKey::F10) => Some(Key::F(10)),
        WinitKey::Named(NamedKey::F11) => Some(Key::F(11)),
        WinitKey::Named(NamedKey::F12) => Some(Key::F(12)),
        WinitKey::Character(text) => {
            let s = text.as_str();
            if s.is_empty() || s.chars().all(char::is_control) {
                None
            } else {
                Some(Key::Character(s.to_string()))
            }
        }
        _ => None,
    }
}

pub(super) fn build_window_attributes(config: &WindowConfig) -> WindowAttributes {
    let mut attrs = Window::default_attributes()
        .with_title(config.title.clone())
        .with_inner_size(LogicalSize::new(
            f64::from(config.width),
            f64::from(config.height),
        ))
        .with_resizable(config.resizable)
        .with_decorations(config.decorations)
        .with_visible(false);

    if config.always_on_top {
        attrs = attrs.with_window_level(WindowLevel::AlwaysOnTop);
    }
    if config.min_width.is_some() || config.min_height.is_some() {
        attrs = attrs.with_min_inner_size(LogicalSize::new(
            f64::from(config.min_width.unwrap_or(0)),
            f64::from(config.min_height.unwrap_or(0)),
        ));
    }
    attrs
}

pub(super) fn dispatch_file_drop(
    session: &mut DesktopSession,
    cursor_pos: (f64, f64),
    path: Option<PathBuf>,
    is_drop: bool,
    drop_handle: u64,
) -> bool {
    let scale = session.scale_factor();
    let logical = Point::new(
        (cursor_pos.0 as f32) / scale,
        (cursor_pos.1 as f32) / scale,
    );
    let target = session
        .runtime()
        .hit_test_with_overlays(session.layout(), logical)
        .or_else(|| session.runtime().widget_tree().map(|t| t.root().id()));
    let Some(widget_id) = target else {
        return false;
    };
    let kind = match path {
        Some(p) => {
            let payload = p
                .to_str()
                .and_then(|raw| decode_uri_list(raw, drop_handle))
                .unwrap_or_else(|| {
                    let name = p
                        .file_name()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    DropPayload::Files(vec![DroppedFile {
                        name,
                        path: Some(p),
                        size: None,
                        handle: drop_handle,
                    }])
                });
            let pos = (logical.x, logical.y);
            if is_drop {
                ExternalDropKind::Drop {
                    payload,
                    position: pos,
                }
            } else {
                ExternalDropKind::Hover {
                    payload,
                    position: pos,
                }
            }
        }
        None => ExternalDropKind::Cancel,
    };
    let _ = session
        .runtime_mut()
        .dispatch_event(Event::ExternalDrop(ExternalDropEvent { widget_id, kind }));
    session.flush()
}
