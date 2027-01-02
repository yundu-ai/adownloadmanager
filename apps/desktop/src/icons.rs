//! Cached SVG vector icons parsed through Ironside's safe `VectorGraphic` subset.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use ironside_core::component::WidgetNode;
use ironside_core::semantic::VectorGraphicData;
use ironside_core::style::{Color, Style};
use ironside_engine::vector::svg_to_vector_graphic;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IconId {
    Sidebar,
    Plus,
    Film,
    Stack,
    Globe,
    Search,
    Close,
    Gauge,
    Sun,
    Moon,
    Monitor,
    Inbox,
    ArrowDown,
    Clock,
    CheckCircle,
    PauseCircle,
    Folder,
    QueueDownload,
    QueueSync,
    Play,
    Stop,
    Sliders,
    Calendar,
    Trash,
    Upload,
    User,
    Image,
    AlertTriangle,
}

fn svg_source(id: IconId) -> (&'static str, &'static str) {
    match id {
        IconId::Sidebar => (
            "sidebar",
            r#"<svg viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="16" rx="2" fill="none" stroke="currentColor" stroke-width="1.8"/><line x1="9" y1="4" x2="9" y2="20" stroke="currentColor" stroke-width="1.8"/></svg>"#,
        ),
        IconId::Plus => (
            "plus",
            r#"<svg viewBox="0 0 24 24"><line x1="12" y1="5" x2="12" y2="19" stroke="currentColor" stroke-width="2"/><line x1="5" y1="12" x2="19" y2="12" stroke="currentColor" stroke-width="2"/></svg>"#,
        ),
        IconId::Film => (
            "film",
            r#"<svg viewBox="0 0 24 24"><rect x="3" y="5" width="18" height="14" rx="2" fill="none" stroke="currentColor" stroke-width="1.8"/><polygon points="10,9 16,12 10,15" fill="currentColor"/></svg>"#,
        ),
        IconId::Stack => (
            "stack",
            r#"<svg viewBox="0 0 24 24"><polygon points="12,3 3,8 12,13 21,8" fill="none" stroke="currentColor" stroke-width="1.8"/><polyline points="3,13 12,18 21,13" fill="none" stroke="currentColor" stroke-width="1.8"/><polyline points="3,17 12,22 21,17" fill="none" stroke="currentColor" stroke-width="1.8"/></svg>"#,
        ),
        IconId::Globe => (
            "globe",
            r#"<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9" fill="none" stroke="currentColor" stroke-width="1.8"/><line x1="3" y1="12" x2="21" y2="12" stroke="currentColor" stroke-width="1.6"/><ellipse cx="12" cy="12" rx="4" ry="9" fill="none" stroke="currentColor" stroke-width="1.6"/></svg>"#,
        ),
        IconId::Search => (
            "search",
            r#"<svg viewBox="0 0 24 24"><circle cx="11" cy="11" r="7" fill="none" stroke="currentColor" stroke-width="1.8"/><line x1="16.5" y1="16.5" x2="21" y2="21" stroke="currentColor" stroke-width="1.8"/></svg>"#,
        ),
        IconId::Close => (
            "close",
            r#"<svg viewBox="0 0 24 24"><line x1="6" y1="6" x2="18" y2="18" stroke="currentColor" stroke-width="2"/><line x1="18" y1="6" x2="6" y2="18" stroke="currentColor" stroke-width="2"/></svg>"#,
        ),
        IconId::Gauge => (
            "gauge",
            r#"<svg viewBox="0 0 24 24"><circle cx="12" cy="14" r="7" fill="none" stroke="currentColor" stroke-width="1.8"/><line x1="12" y1="14" x2="16" y2="10" stroke="currentColor" stroke-width="1.8"/></svg>"#,
        ),
        IconId::Sun => (
            "sun",
            r#"<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="4" fill="none" stroke="currentColor" stroke-width="1.8"/><line x1="12" y1="2" x2="12" y2="5" stroke="currentColor" stroke-width="1.8"/><line x1="12" y1="19" x2="12" y2="22" stroke="currentColor" stroke-width="1.8"/><line x1="2" y1="12" x2="5" y2="12" stroke="currentColor" stroke-width="1.8"/><line x1="19" y1="12" x2="22" y2="12" stroke="currentColor" stroke-width="1.8"/></svg>"#,
        ),
        IconId::Moon => (
            "moon",
            r#"<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="8" fill="none" stroke="currentColor" stroke-width="1.8"/><circle cx="15" cy="9" r="4" fill="currentColor"/></svg>"#,
        ),
        IconId::Monitor => (
            "monitor",
            r#"<svg viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="12" rx="2" fill="none" stroke="currentColor" stroke-width="1.8"/><line x1="8" y1="20" x2="16" y2="20" stroke="currentColor" stroke-width="1.8"/><line x1="12" y1="16" x2="12" y2="20" stroke="currentColor" stroke-width="1.8"/></svg>"#,
        ),
        IconId::Inbox => (
            "inbox",
            r#"<svg viewBox="0 0 24 24"><rect x="3" y="5" width="18" height="14" rx="2" fill="none" stroke="currentColor" stroke-width="1.8"/><polyline points="3,13 9,13 11,16 13,16 15,13 21,13" fill="none" stroke="currentColor" stroke-width="1.8"/></svg>"#,
        ),
        IconId::ArrowDown => (
            "arrow-down",
            r#"<svg viewBox="0 0 24 24"><line x1="12" y1="4" x2="12" y2="16" stroke="currentColor" stroke-width="1.9"/><polyline points="7,11 12,16 17,11" fill="none" stroke="currentColor" stroke-width="1.9"/><line x1="5" y1="20" x2="19" y2="20" stroke="currentColor" stroke-width="1.9"/></svg>"#,
        ),
        IconId::Clock => (
            "clock",
            r#"<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9" fill="none" stroke="currentColor" stroke-width="1.8"/><polyline points="12,7 12,12 16,14" fill="none" stroke="currentColor" stroke-width="1.8"/></svg>"#,
        ),
        IconId::CheckCircle => (
            "check-circle",
            r#"<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9" fill="none" stroke="currentColor" stroke-width="1.8"/><polyline points="8,12 11,15 16,9" fill="none" stroke="currentColor" stroke-width="1.8"/></svg>"#,
        ),
        IconId::PauseCircle => (
            "pause-circle",
            r#"<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9" fill="none" stroke="currentColor" stroke-width="1.8"/><line x1="10" y1="9" x2="10" y2="15" stroke="currentColor" stroke-width="1.8"/><line x1="14" y1="9" x2="14" y2="15" stroke="currentColor" stroke-width="1.8"/></svg>"#,
        ),
        IconId::Folder => (
            "folder",
            r#"<svg viewBox="0 0 24 24"><polygon points="3,6 10,6 12,8 21,8 21,19 3,19" fill="none" stroke="currentColor" stroke-width="1.8"/></svg>"#,
        ),
        IconId::QueueDownload => (
            "queue-download",
            r#"<svg viewBox="0 0 24 24"><line x1="4" y1="6" x2="14" y2="6" stroke="currentColor" stroke-width="1.8"/><line x1="4" y1="11" x2="12" y2="11" stroke="currentColor" stroke-width="1.8"/><line x1="4" y1="16" x2="10" y2="16" stroke="currentColor" stroke-width="1.8"/><line x1="17" y1="9" x2="17" y2="18" stroke="currentColor" stroke-width="1.8"/><polyline points="14,15 17,18 20,15" fill="none" stroke="currentColor" stroke-width="1.8"/></svg>"#,
        ),
        IconId::QueueSync => (
            "queue-sync",
            r#"<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="8" fill="none" stroke="currentColor" stroke-width="1.8"/><polyline points="12,8 12,12 15,12" fill="none" stroke="currentColor" stroke-width="1.8"/></svg>"#,
        ),
        IconId::Play => (
            "play",
            r#"<svg viewBox="0 0 24 24"><polygon points="7,5 19,12 7,19" fill="currentColor"/></svg>"#,
        ),
        IconId::Stop => (
            "stop",
            r#"<svg viewBox="0 0 24 24"><rect x="6" y="6" width="12" height="12" rx="2" fill="currentColor"/></svg>"#,
        ),
        IconId::Sliders => (
            "sliders",
            r#"<svg viewBox="0 0 24 24"><line x1="4" y1="7" x2="20" y2="7" stroke="currentColor" stroke-width="1.8"/><line x1="4" y1="17" x2="20" y2="17" stroke="currentColor" stroke-width="1.8"/><circle cx="9" cy="7" r="2.5" fill="currentColor"/><circle cx="15" cy="17" r="2.5" fill="currentColor"/></svg>"#,
        ),
        IconId::Calendar => (
            "calendar",
            r#"<svg viewBox="0 0 24 24"><rect x="3" y="5" width="18" height="16" rx="2" fill="none" stroke="currentColor" stroke-width="1.8"/><line x1="3" y1="10" x2="21" y2="10" stroke="currentColor" stroke-width="1.8"/><line x1="8" y1="3" x2="8" y2="7" stroke="currentColor" stroke-width="1.8"/><line x1="16" y1="3" x2="16" y2="7" stroke="currentColor" stroke-width="1.8"/></svg>"#,
        ),
        IconId::Trash => (
            "trash",
            r#"<svg viewBox="0 0 24 24"><line x1="4" y1="6" x2="20" y2="6" stroke="currentColor" stroke-width="1.8"/><rect x="6" y="6" width="12" height="14" rx="1" fill="none" stroke="currentColor" stroke-width="1.8"/></svg>"#,
        ),
        IconId::Upload => (
            "upload",
            r#"<svg viewBox="0 0 24 24"><line x1="12" y1="16" x2="12" y2="4" stroke="currentColor" stroke-width="1.8"/><polyline points="7,9 12,4 17,9" fill="none" stroke="currentColor" stroke-width="1.8"/><line x1="5" y1="20" x2="19" y2="20" stroke="currentColor" stroke-width="1.8"/></svg>"#,
        ),
        IconId::User => (
            "user",
            r#"<svg viewBox="0 0 24 24"><circle cx="12" cy="8" r="4" fill="none" stroke="currentColor" stroke-width="1.8"/><rect x="5" y="14" width="14" height="7" rx="3" fill="none" stroke="currentColor" stroke-width="1.8"/></svg>"#,
        ),
        IconId::Image => (
            "image",
            r#"<svg viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="16" rx="2" fill="none" stroke="currentColor" stroke-width="1.8"/><circle cx="8.5" cy="9.5" r="1.5" fill="currentColor"/><polyline points="4,17 10,12 14,15 17,13 20,17" fill="none" stroke="currentColor" stroke-width="1.8"/></svg>"#,
        ),
        IconId::AlertTriangle => (
            "alert-triangle",
            r#"<svg viewBox="0 0 24 24"><polygon points="12,3 22,20 2,20" fill="none" stroke="currentColor" stroke-width="1.8"/><line x1="12" y1="9" x2="12" y2="14" stroke="currentColor" stroke-width="1.8"/><circle cx="12" cy="17" r="1" fill="currentColor"/></svg>"#,
        ),
    }
}

fn cache() -> &'static Mutex<HashMap<IconId, Arc<VectorGraphicData>>> {
    static CACHE: OnceLock<Mutex<HashMap<IconId, Arc<VectorGraphicData>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn vector_icon(id: IconId) -> Arc<VectorGraphicData> {
    if let Ok(guard) = cache().lock()
        && let Some(existing) = guard.get(&id)
    {
        return Arc::clone(existing);
    }
    let (title, raw) = svg_source(id);
    let parsed = svg_to_vector_graphic(raw)
        .map(|ok| ok.graphic)
        .unwrap_or_else(|_| VectorGraphicData {
            title: title.to_string(),
            description: None,
            view_box: [0.0, 0.0, 24.0, 24.0],
            primitives: Vec::new(),
        });
    let arc = Arc::new(parsed);
    if let Ok(mut guard) = cache().lock() {
        guard.insert(id, Arc::clone(&arc));
    }
    arc
}

/// Renders an SVG icon node tinted with `color` via `currentColor`.
pub fn icon_node(id: IconId, size: f32, color: Color) -> WidgetNode {
    WidgetNode::vector_graphic(vector_icon(id)).with_style(Style {
        width: Some(size),
        height: Some(size),
        color: Some(color),
        ..Style::empty()
    })
}
