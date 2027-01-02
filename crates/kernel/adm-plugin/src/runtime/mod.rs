pub mod js;
#[cfg(test)]
mod js_tests;
pub mod sidecar;
pub mod ts;
#[cfg(feature = "wasm-runtime")]
pub mod wasm;
#[cfg(not(feature = "wasm-runtime"))]
pub mod wasm {
    use serde_json::Value;

    use crate::host::PluginHostBridge;
    use crate::runtime::HookKind;
    use crate::{PluginError, Result};

    /// Validate Wasm plugin payload when compiled without JIT Wasmtime (iOS / HarmonyOS NEXT).
    pub fn validate_wasm_component(_bytes: &[u8]) -> Result<()> {
        Err(PluginError::Runtime(
            "WebAssembly JIT runtime is disabled on this mobile target; JS/TS plugins (oxc + boa_engine) remain active".to_string(),
        ))
    }

    /// Reject Wasm hook execution cleanly when `wasm-runtime` feature is disabled.
    pub fn invoke_wasm_hook(
        _bytes: &[u8],
        _hook: HookKind,
        _request: &Value,
        _bridge: PluginHostBridge,
        _timeout_ms: u64,
    ) -> Result<Option<Value>> {
        Err(PluginError::Runtime(
            "WebAssembly JIT runtime is disabled on this mobile target; JS/TS plugins (oxc + boa_engine) remain active".to_string(),
        ))
    }
}

/// Returns true when WebAssembly Component Model (Wasmtime) runtime is enabled in this build.
pub const fn is_wasm_runtime_enabled() -> bool {
    cfg!(feature = "wasm-runtime")
}

use serde_json::Value;

use crate::discovery::EntryPayload;
use crate::host::PluginHostBridge;
use crate::schema::HookSchemaKind;
use crate::{PluginError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookKind {
    CaptureEnrich,
    ResolveUrl,
    BeforeDownload,
    AfterDownload,
}

impl HookKind {
    pub fn js_fn_name(self) -> &'static str {
        match self {
            Self::CaptureEnrich => "on_capture_enrich",
            Self::ResolveUrl => "on_resolve_url",
            Self::BeforeDownload => "before_download",
            Self::AfterDownload => "after_download",
        }
    }

    pub fn request_schema(self) -> HookSchemaKind {
        match self {
            Self::CaptureEnrich => HookSchemaKind::CaptureEnrichRequest,
            Self::ResolveUrl => HookSchemaKind::ResolveUrlRequest,
            Self::BeforeDownload => HookSchemaKind::BeforeDownloadRequest,
            Self::AfterDownload => HookSchemaKind::AfterDownloadRequest,
        }
    }

    pub fn response_schema(self) -> HookSchemaKind {
        match self {
            Self::CaptureEnrich => HookSchemaKind::CaptureEnrichResponse,
            Self::ResolveUrl => HookSchemaKind::ResolveUrlResponse,
            Self::BeforeDownload => HookSchemaKind::BeforeDownloadResponse,
            Self::AfterDownload => HookSchemaKind::AfterDownloadResponse,
        }
    }

    pub fn timeout_ms(self) -> u64 {
        match self {
            Self::CaptureEnrich => 500,
            Self::BeforeDownload => 1_500,
            Self::ResolveUrl => 10_000,
            Self::AfterDownload => 15_000,
        }
    }

    pub fn js_loop_limit(self) -> u64 {
        match self {
            Self::CaptureEnrich => 100_000,
            Self::BeforeDownload => 250_000,
            Self::ResolveUrl | Self::AfterDownload => 1_000_000,
        }
    }

    pub fn wasm_fuel_limit(self) -> u64 {
        match self {
            Self::CaptureEnrich => 10_000_000,
            Self::BeforeDownload => 25_000_000,
            Self::ResolveUrl | Self::AfterDownload => 100_000_000,
        }
    }
}

/// Dispatch a lifecycle hook against the plugin's runtime (`js` or `wasm`), returning `Ok(None)`
/// when the plugin does not implement that hook or intentionally abstains (`null` / `None`).
pub fn invoke_hook(
    payload: &EntryPayload,
    hook: HookKind,
    request: &Value,
    bridge: PluginHostBridge,
) -> Result<Option<Value>> {
    invoke_hook_with_timeout(payload, hook, request, bridge, hook.timeout_ms())
}

/// Dispatch a lifecycle hook with an explicit bounded timeout override (e.g. pipeline total budget).
pub fn invoke_hook_with_timeout(
    payload: &EntryPayload,
    hook: HookKind,
    request: &Value,
    bridge: PluginHostBridge,
    timeout_ms: u64,
) -> Result<Option<Value>> {
    let clamped = timeout_ms.clamp(25, hook.timeout_ms());
    match payload {
        EntryPayload::None => Ok(None),
        EntryPayload::JsSource(source) => js::invoke_js_hook(source, hook, request, bridge, clamped),
        EntryPayload::WasmBytes(bytes) => {
            wasm::invoke_wasm_hook(bytes, hook, request, bridge, clamped)
        }
        EntryPayload::Sidecar(spec) => sidecar::invoke_sidecar_hook(spec, hook, request, clamped),
    }
}

pub fn unsupported_capability_error(plugin_id: &str, capability: &str) -> PluginError {
    PluginError::Runtime(format!(
        "Capability '{capability}' declared by plugin '{plugin_id}' is reserved for a future milestone and is not yet open for runtime invocation"
    ))
}
