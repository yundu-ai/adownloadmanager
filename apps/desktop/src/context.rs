//! Shared UI context (`AppCtx`) and request-response IPC result slots passed across all
//! Ironside domain views, dialogs, and child windows.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use adm_desktop_core::i18n::{Language, Strings, tr};
use adm_desktop_core::prefs::save_prefs;
use adm_desktop_core::state::DesktopState;
use adm_desktop_core::window_types::{WindowHostCommand, WindowKey};
use adm_ipc::{MediaProbeResultDto, MessageBody, ZipEntryInfoDto};
use ironside_core::component::{Clipboard, ClipboardText};
use ironside_core::geometry::Size;
use ironside_core::scene::ImageId;
use ironside_reactivity::Signal;
use ironside_engine::bitmap::{BitmapTextureRegistry, decode_bitmap};

use crate::ipc::IpcHandle;
use crate::theme::apply_adm_theme;

/// Lifecycle state for remotely fetched bitmaps (e.g. Grabber thumbnails).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BitmapLoadState {
    Loading,
    Ready(ImageId),
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZipPreviewData {
    pub url: String,
    pub total_bytes: u64,
    pub entries: Vec<ZipEntryInfoDto>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportedTasksData {
    pub format: String,
    pub content: String,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxyRouteTestData {
    pub url: String,
    pub resolved_route: String,
    pub bypassed: bool,
    pub error: Option<String>,
}

/// Reactive slots capturing daemon request-response replies not stored directly on `DesktopState`.
#[derive(Clone)]
pub struct AsyncResults {
    pub media_probe: Signal<Option<MediaProbeResultDto>>,
    pub zip_preview: Signal<Option<ZipPreviewData>>,
    pub exported_tasks: Signal<Option<ExportedTasksData>>,
    pub proxy_route_test: Signal<Option<ProxyRouteTestData>>,
}

impl AsyncResults {
    pub fn new() -> Self {
        Self {
            media_probe: Signal::new(None),
            zip_preview: Signal::new(None),
            exported_tasks: Signal::new(None),
            proxy_route_test: Signal::new(None),
        }
    }
}

impl Default for AsyncResults {
    fn default() -> Self {
        Self::new()
    }
}

/// `arboard`-backed clipboard implementation for Ironside text inputs.
pub struct ArboardClipboard(Mutex<Option<arboard::Clipboard>>);

impl ArboardClipboard {
    pub fn new() -> Self {
        Self(Mutex::new(arboard::Clipboard::new().ok()))
    }

    pub fn text(&self) -> Option<String> {
        self.0
            .lock()
            .ok()
            .and_then(|mut g| g.as_mut().and_then(|cb| cb.get_text().ok()))
    }
}

impl Default for ArboardClipboard {
    fn default() -> Self {
        Self::new()
    }
}

impl Clipboard for ArboardClipboard {
    fn read_text(&self) -> ClipboardText {
        ClipboardText::Ready(self.text())
    }

    fn write_text(&self, text: &str) {
        if let Ok(mut g) = self.0.lock()
            && let Some(cb) = g.as_mut()
        {
            let _ = cb.set_text(text.to_string());
        }
    }
}

/// Null clipboard used in headless `UiTestHarness` tests.
pub struct NullClipboard;

impl Clipboard for NullClipboard {
    fn read_text(&self) -> ClipboardText {
        ClipboardText::Ready(None)
    }

    fn write_text(&self, _text: &str) {}
}

pub type PickFolderFn = Rc<dyn Fn(&str) -> Option<String>>;
pub type PickOpenFileFn = Rc<dyn Fn(&str, &str, &[&str]) -> Option<String>>;
pub type PickSaveFileFn = Rc<dyn Fn(&str, &str, &str, &[&str]) -> Option<String>>;

/// Host-bound side effects injected by `app.rs` (no-op stubs in headless tests).
pub struct HostActions {
    pub pick_folder: PickFolderFn,
    pub pick_open_file: PickOpenFileFn,
    pub pick_save_file: PickSaveFileFn,
    pub open_child_window: Rc<dyn Fn(WindowKey)>,
    pub close_child_window: Rc<dyn Fn(WindowKey)>,
    pub drag_child_window: Rc<dyn Fn(WindowKey)>,
    pub send_window_host_command: Rc<dyn Fn(WindowHostCommand)>,
    pub fetch_remote_bitmap: Rc<dyn Fn(String)>,
    pub check_for_updates: Rc<dyn Fn()>,
    pub quit_app: Rc<dyn Fn()>,
}

impl HostActions {
    pub fn noop() -> Self {
        Self {
            pick_folder: Rc::new(|_| None),
            pick_open_file: Rc::new(|_, _, _| None),
            pick_save_file: Rc::new(|_, _, _, _| None),
            open_child_window: Rc::new(|_| {}),
            close_child_window: Rc::new(|_| {}),
            drag_child_window: Rc::new(|_| {}),
            send_window_host_command: Rc::new(|_| {}),
            fetch_remote_bitmap: Rc::new(|_| {}),
            check_for_updates: Rc::new(|| {}),
            quit_app: Rc::new(|| {}),
        }
    }

    pub fn desktop(
        open_child_window: Rc<dyn Fn(WindowKey)>,
        close_child_window: Rc<dyn Fn(WindowKey)>,
        drag_child_window: Rc<dyn Fn(WindowKey)>,
        send_window_host_command: Rc<dyn Fn(WindowHostCommand)>,
        fetch_remote_bitmap: Rc<dyn Fn(String)>,
        check_for_updates: Rc<dyn Fn()>,
        quit_app: Rc<dyn Fn()>,
    ) -> Self {
        Self {
            pick_folder: Rc::new(|title| {
                rfd::FileDialog::new()
                    .set_title(title)
                    .pick_folder()
                    .map(|p| p.display().to_string())
            }),
            pick_open_file: Rc::new(|title, filter_name, exts| {
                let mut dlg = rfd::FileDialog::new().set_title(title);
                if !exts.is_empty() {
                    dlg = dlg.add_filter(filter_name, exts);
                }
                dlg.pick_file().map(|p| p.display().to_string())
            }),
            pick_save_file: Rc::new(|title, default_name, filter_name, exts| {
                let mut dlg = rfd::FileDialog::new()
                    .set_title(title)
                    .set_file_name(default_name);
                if !exts.is_empty() {
                    dlg = dlg.add_filter(filter_name, exts);
                }
                dlg.save_file().map(|p| p.display().to_string())
            }),
            open_child_window,
            close_child_window,
            drag_child_window,
            send_window_host_command,
            fetch_remote_bitmap,
            check_for_updates,
            quit_app,
        }
    }
}

/// Shared reactive context passed across the main shell, domain views, dialogs, and child windows.
#[derive(Clone)]
pub struct AppCtx {
    pub state: Signal<DesktopState>,
    pub ipc: IpcHandle,
    pub clipboard: Arc<dyn Clipboard>,
    pub bitmaps: BitmapTextureRegistry,
    pub bitmap_cache: Signal<HashMap<String, BitmapLoadState>>,
    local_bitmap_cache: Rc<RefCell<HashMap<String, Option<ImageId>>>>,
    remote_requested: Rc<RefCell<HashSet<String>>>,
    pub async_results: AsyncResults,
    pub viewport: Signal<Size<f32>>,
    pub host: Rc<HostActions>,
}

impl AppCtx {
    pub fn new(
        state: Signal<DesktopState>,
        ipc: IpcHandle,
        clipboard: Arc<dyn Clipboard>,
        bitmaps: BitmapTextureRegistry,
        viewport: Signal<Size<f32>>,
        host: Rc<HostActions>,
    ) -> Self {
        Self {
            state,
            ipc,
            clipboard,
            bitmaps,
            bitmap_cache: Signal::new(HashMap::new()),
            local_bitmap_cache: Rc::new(RefCell::new(HashMap::new())),
            remote_requested: Rc::new(RefCell::new(HashSet::new())),
            async_results: AsyncResults::new(),
            viewport,
            host,
        }
    }

    pub fn for_test(state: DesktopState, ipc: IpcHandle) -> Self {
        Self::new(
            Signal::new(state),
            ipc,
            Arc::new(NullClipboard),
            BitmapTextureRegistry::new(),
            Signal::new(Size::new(1240.0, 760.0)),
            Rc::new(HostActions::noop()),
        )
    }

    pub fn update_state<R>(&self, f: impl FnOnce(&mut DesktopState) -> R) -> R {
        let mut st = self.state.get();
        let out = f(&mut st);
        self.state.set(st);
        out
    }

    pub fn lang(&self) -> Language {
        self.state.get().ui.language
    }

    pub fn strings(&self) -> &'static Strings {
        tr(self.lang())
    }

    pub fn sync_theme_from_state(&self) {
        let st = self.state.get();
        apply_adm_theme(st.ui.theme, st.ui.preset, &st.ui.accent_color);
    }

    pub fn save_ui_prefs(&self) {
        let prefs = self.state.get().sync_prefs_from_ui();
        save_prefs(&prefs);
    }

    /// Captures daemon request-response replies into reactive `async_results` slots.
    pub fn apply_async_response(&self, msg: &MessageBody) {
        match msg {
            MessageBody::MediaProbeResult { result } => {
                self.async_results.media_probe.set(Some(result.clone()));
            }
            MessageBody::RemoteZipPreviewResult {
                url,
                total_bytes,
                entries,
            } => {
                self.async_results.zip_preview.set(Some(ZipPreviewData {
                    url: url.clone(),
                    total_bytes: *total_bytes,
                    entries: entries.clone(),
                }));
            }
            MessageBody::ExportedTasks {
                format,
                content,
                count,
            } => {
                self.async_results
                    .exported_tasks
                    .set(Some(ExportedTasksData {
                        format: format.clone(),
                        content: content.clone(),
                        count: *count,
                    }));
            }
            MessageBody::ProxyRouteTestResult {
                url,
                resolved_route,
                bypassed,
                error,
            } => {
                self.async_results
                    .proxy_route_test
                    .set(Some(ProxyRouteTestData {
                        url: url.clone(),
                        resolved_route: resolved_route.clone(),
                        bypassed: *bypassed,
                        error: error.clone(),
                    }));
            }
            _ => {}
        }
    }

    /// Decodes a local PNG/JPEG file into `self.bitmaps` using a non-reactive cache so calling
    /// during `build()` never mutates any `Signal`.
    pub fn ensure_local_bitmap(&self, path: &str) -> Option<ImageId> {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return None;
        }
        if let Some(&cached) = self.local_bitmap_cache.borrow().get(trimmed) {
            return cached;
        }
        let decoded = std::fs::read(trimmed)
            .ok()
            .and_then(|bytes| decode_bitmap(&bytes).ok())
            .map(|bmp| self.bitmaps.insert(bmp));
        self.local_bitmap_cache
            .borrow_mut()
            .insert(trimmed.to_string(), decoded);
        decoded
    }

    /// Reads current remote bitmap status and dispatches a one-shot background fetch if not yet
    /// requested (does not write to `bitmap_cache` during `build()`).
    pub fn request_remote_bitmap(&self, url: &str) -> BitmapLoadState {
        if let Some(&state) = self.bitmap_cache.get().get(url) {
            return state;
        }
        if self.remote_requested.borrow_mut().insert(url.to_string()) {
            (self.host.fetch_remote_bitmap)(url.to_string());
        }
        BitmapLoadState::Loading
    }

    /// Records the decoded result of a background remote bitmap fetch into `bitmaps` and wakes UI.
    pub fn finish_remote_bitmap(&self, url: String, bytes: Option<Vec<u8>>) {
        let state = bytes
            .and_then(|raw| decode_bitmap(&raw).ok())
            .map(|bmp| BitmapLoadState::Ready(self.bitmaps.insert(bmp)))
            .unwrap_or(BitmapLoadState::Failed);
        let mut next = self.bitmap_cache.get();
        next.insert(url, state);
        self.bitmap_cache.set(next);
    }
}
