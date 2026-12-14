//! HarmonyOS NEXT (`aarch64-unknown-linux-ohos`) Zero-JIT Rust Engine Bridge (`libadm_ohos.so`).
//!
//! Exposes a stable, panic-safe C-ABI / JSON-RPC interface over `adm-ipc` `Envelope` messages so
//! ArkTS + ArkWeb shells share 100% of ADM's download engine, pure-Rust remuxer, SQLite WAL store,
//! and Forest & Pale-Lime Workbench stylesheets.

use std::collections::VecDeque;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use adm_daemon::{InProcessConfig, InProcessRuntime};
use adm_ipc::{Envelope, MessageBody};
use adm_platform::{MobileOsKind, MobilePlatform, RecordingMobileHostBridge};

const MAX_BUFFERED_EVENTS: usize = 256;

/// Opaque engine handle owned by the HarmonyOS NEXT ArkTS/NAPI host.
pub struct OhosEngineHandle {
    rt: tokio::runtime::Runtime,
    engine: InProcessRuntime,
    events: Arc<Mutex<VecDeque<Envelope>>>,
}

impl OhosEngineHandle {
    /// Boot the embedded `DownloadManager` inside the HarmonyOS sandbox without JIT.
    pub fn start(data_dir: PathBuf, download_dir: PathBuf) -> Result<Self, String> {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|e| format!("failed to build tokio runtime: {e}"))?;

        let platform = Arc::new(MobilePlatform::new(
            MobileOsKind::HarmonyOsNext,
            data_dir.clone(),
            download_dir.clone(),
            Arc::new(RecordingMobileHostBridge::new()),
        ));
        let cfg = InProcessConfig {
            data_dir,
            download_dir,
            client_label: "adm-ohos".to_string(),
        };
        let engine = rt
            .block_on(async { InProcessRuntime::start(cfg, platform) })
            .map_err(|e| format!("failed to start ADM OHOS engine: {e}"))?;

        let events = Arc::new(Mutex::new(VecDeque::with_capacity(64)));
        let events_bg = events.clone();
        let mut bcast_rx = engine.subscribe_events();
        rt.spawn(async move {
            loop {
                match bcast_rx.recv().await {
                    Ok(env) => {
                        if let Ok(mut q) = events_bg.lock() {
                            if q.len() >= MAX_BUFFERED_EVENTS {
                                q.pop_front();
                            }
                            q.push_back(env);
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        });

        Ok(Self { rt, engine, events })
    }

    /// Dispatch a JSON-serialized `adm_ipc::Envelope` (or bare `MessageBody`) and return JSON reply.
    pub fn dispatch_json(&self, req_json: &str) -> String {
        let env: Envelope = match serde_json::from_str::<Envelope>(req_json) {
            Ok(e) => e,
            Err(_) => match serde_json::from_str::<MessageBody>(req_json) {
                Ok(body) => Envelope::request(self.engine.next_seq(), body),
                Err(err) => {
                    let err_env = Envelope::request(
                        0,
                        MessageBody::Error {
                            code: "invalid_json".to_string(),
                            message: format!("invalid adm-ipc JSON payload: {err}"),
                        },
                    );
                    return serde_json::to_string(&err_env).unwrap_or_else(|_| "{}".to_string());
                }
            },
        };
        let reply = self.rt.block_on(self.engine.dispatch_envelope(env));
        serde_json::to_string(&reply).unwrap_or_else(|_| "{}".to_string())
    }

    /// Drain all queued real-time broadcast envelopes (progress, segment steals, trace logs) as a JSON array.
    pub fn poll_events_json(&self) -> String {
        let drained: Vec<Envelope> = match self.events.lock() {
            Ok(mut q) => q.drain(..).collect(),
            Err(_) => Vec::new(),
        };
        serde_json::to_string(&drained).unwrap_or_else(|_| "[]".to_string())
    }

    /// Return the combined official Forest & Pale-Lime OKLCH CSS bundle for ArkWeb injection.
    pub fn stylesheet_bundle() -> String {
        format!("{}\n{}", adm_ui::TOKENS_CSS, adm_ui::workbench_bundle_css())
    }

    pub fn shutdown(&self) {
        self.engine.request_shutdown();
    }
}

fn to_c_string(s: String) -> *mut c_char {
    let sanitized = s.replace('\0', "");
    CString::new(sanitized)
        .map(CString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

/// Initialize the HarmonyOS NEXT embedded engine. Caller must release via `adm_ohos_shutdown`.
///
/// # Safety
/// `data_dir` and `download_dir` must be valid null-terminated UTF-8 C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn adm_ohos_init(
    data_dir: *const c_char,
    download_dir: *const c_char,
) -> *mut OhosEngineHandle {
    if data_dir.is_null() || download_dir.is_null() {
        return std::ptr::null_mut();
    }
    let Ok(data) = unsafe { CStr::from_ptr(data_dir) }.to_str() else {
        return std::ptr::null_mut();
    };
    let Ok(downloads) = unsafe { CStr::from_ptr(download_dir) }.to_str() else {
        return std::ptr::null_mut();
    };
    match OhosEngineHandle::start(PathBuf::from(data), PathBuf::from(downloads)) {
        Ok(handle) => Box::into_raw(Box::new(handle)),
        Err(_) => std::ptr::null_mut(),
    }
}

/// Dispatch one `adm-ipc` JSON request and return a newly allocated UTF-8 JSON string.
/// Caller must free the returned pointer with `adm_ohos_free_string`.
///
/// # Safety
/// `handle` must come from `adm_ohos_init` and `req_json` must be a valid UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn adm_ohos_dispatch_json(
    handle: *mut OhosEngineHandle,
    req_json: *const c_char,
) -> *mut c_char {
    if handle.is_null() || req_json.is_null() {
        return std::ptr::null_mut();
    }
    let engine = unsafe { &*handle };
    let Ok(raw) = unsafe { CStr::from_ptr(req_json) }.to_str() else {
        return std::ptr::null_mut();
    };
    to_c_string(engine.dispatch_json(raw))
}

/// Drain pending real-time broadcast events (`TaskProgress`, `TaskTrace`, etc.) as a JSON array.
/// Caller must free the returned pointer with `adm_ohos_free_string`.
///
/// # Safety
/// `handle` must come from `adm_ohos_init`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn adm_ohos_poll_events_json(handle: *mut OhosEngineHandle) -> *mut c_char {
    if handle.is_null() {
        return std::ptr::null_mut();
    }
    let engine = unsafe { &*handle };
    to_c_string(engine.poll_events_json())
}

/// Return the official ADM Forest & Pale-Lime OKLCH CSS bundle for ArkWeb injection.
/// Caller must free the returned pointer with `adm_ohos_free_string`.
#[unsafe(no_mangle)]
pub extern "C" fn adm_ohos_stylesheet_bundle() -> *mut c_char {
    to_c_string(OhosEngineHandle::stylesheet_bundle())
}

/// Free any C string allocated by `adm_ohos_*`.
///
/// # Safety
/// `ptr` must be null or a pointer previously returned by this library.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn adm_ohos_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        let _ = unsafe { CString::from_raw(ptr) };
    }
}

/// Gracefully stop the embedded engine and free `OhosEngineHandle`.
///
/// # Safety
/// `handle` must come from `adm_ohos_init` and must not be used again after this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn adm_ohos_shutdown(handle: *mut OhosEngineHandle) {
    if !handle.is_null() {
        let boxed = unsafe { Box::from_raw(handle) };
        boxed.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c_abi_bridge_boots_dispatches_ipc_and_exports_workbench_css() {
        let tmp = std::env::temp_dir().join(format!("adm-ohos-test-{}", uuid::Uuid::new_v4()));
        let data = CString::new(tmp.join("data").to_string_lossy().as_ref()).unwrap();
        let dl = CString::new(tmp.join("downloads").to_string_lossy().as_ref()).unwrap();

        let handle = unsafe { adm_ohos_init(data.as_ptr(), dl.as_ptr()) };
        assert!(!handle.is_null(), "OHOS engine handle should initialize");

        let req = CString::new(r#"{"type":"list_tasks"}"#).unwrap();
        let resp_ptr = unsafe { adm_ohos_dispatch_json(handle, req.as_ptr()) };
        assert!(!resp_ptr.is_null());
        let resp_str = unsafe { CStr::from_ptr(resp_ptr) }
            .to_str()
            .unwrap()
            .to_string();
        unsafe { adm_ohos_free_string(resp_ptr) };
        assert!(resp_str.contains("task_list"));

        let events_ptr = unsafe { adm_ohos_poll_events_json(handle) };
        assert!(!events_ptr.is_null());
        let events_str = unsafe { CStr::from_ptr(events_ptr) }
            .to_str()
            .unwrap()
            .to_string();
        unsafe { adm_ohos_free_string(events_ptr) };
        assert!(events_str.starts_with('['));

        let css_ptr = adm_ohos_stylesheet_bundle();
        assert!(!css_ptr.is_null());
        let css_str = unsafe { CStr::from_ptr(css_ptr) }
            .to_str()
            .unwrap()
            .to_string();
        unsafe { adm_ohos_free_string(css_ptr) };
        assert!(css_str.contains("oklch(0.91 0.135 128)"));
        assert!(css_str.contains(".adm-wb-strip"));

        unsafe { adm_ohos_shutdown(handle) };
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
