use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use wasmtime::component::{Component, Linker};
use wasmtime::{Config, Engine, Store};
use wasmtime_wasi::{ResourceTable, WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};

use crate::host::{PluginHostBridge, PluginHttpRequest};
use crate::runtime::HookKind;
use crate::{PluginError, Result};

wasmtime::component::bindgen!({
    path: "../../wit/adm-plugin/world.wit",
    world: "plugin",
});

struct WasmPluginState {
    bridge: PluginHostBridge,
    wasi: WasiCtx,
    table: ResourceTable,
}

impl WasiView for WasmPluginState {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi,
            table: &mut self.table,
        }
    }
}

impl adm::plugin::host::Host for WasmPluginState {
    fn get_settings_json(&mut self) -> String {
        self.bridge.settings_json()
    }

    fn log(&mut self, level: String, message: String) {
        self.bridge.log(&level, &message);
    }

    fn http_request_call(
        &mut self,
        req: adm::plugin::host::HttpRequest,
    ) -> std::result::Result<adm::plugin::host::HttpResponse, String> {
        let mut headers = HashMap::new();
        for h in req.headers {
            headers.insert(h.name, h.value);
        }
        let internal = PluginHttpRequest {
            method: req.method,
            url: req.url,
            headers,
            body: req.body,
            timeout_ms: req.timeout_ms.map(u64::from),
        };
        let resp = self
            .bridge
            .http_request(&internal)
            .map_err(|e| e.to_string())?;
        let resp_headers = resp
            .headers
            .into_iter()
            .map(|(name, value)| adm::plugin::host::HttpHeader { name, value })
            .collect();
        Ok(adm::plugin::host::HttpResponse {
            status: resp.status,
            final_url: resp.final_url,
            headers: resp_headers,
            body: resp.body,
        })
    }

    fn fs_read_text(&mut self, path: String) -> std::result::Result<String, String> {
        self.bridge.fs_read_text(&path).map_err(|e| e.to_string())
    }

    fn fs_write_text(&mut self, path: String, content: String) -> std::result::Result<(), String> {
        self.bridge
            .fs_write_text(&path, &content)
            .map_err(|e| e.to_string())
    }

    fn run_process(
        &mut self,
        program: String,
        args: Vec<String>,
    ) -> std::result::Result<adm::plugin::host::ProcessResult, String> {
        let out = self
            .bridge
            .run_process(&program, &args)
            .map_err(|e| e.to_string())?;
        Ok(adm::plugin::host::ProcessResult {
            exit_code: out.exit_code,
            stdout: out.stdout,
            stderr: out.stderr,
        })
    }
}

fn shared_wasm_engine() -> Result<&'static Engine> {
    static ENGINE: OnceLock<std::result::Result<Engine, String>> = OnceLock::new();
    let res = ENGINE.get_or_init(|| {
        let mut config = Config::new();
        config.wasm_component_model(true);
        config.consume_fuel(true);
        config.epoch_interruption(true);
        Engine::new(&config).map_err(|e| e.to_string())
    });
    res.as_ref()
        .map_err(|e| PluginError::Runtime(format!("wasmtime engine init failed: {e}")))
}

/// Validate that raw bytes compile as a valid WebAssembly Component implementing `adm:plugin@0.1.0/plugin`.
pub fn validate_wasm_component(bytes: &[u8]) -> Result<()> {
    let engine = shared_wasm_engine()?;
    let _component = Component::new(engine, bytes)
        .map_err(|e| PluginError::InvalidPackage(format!("Invalid Wasm Component: {e}")))?;
    Ok(())
}

/// Execute a WebAssembly Component Model (WIT) plugin hook with strict `fuel` budget
/// and wall-clock epoch interruption timeout.
pub fn invoke_wasm_hook(
    bytes: &[u8],
    hook: HookKind,
    request: &Value,
    bridge: PluginHostBridge,
) -> Result<Option<Value>> {
    let engine = shared_wasm_engine()?;
    let component = Component::new(engine, bytes)
        .map_err(|e| PluginError::Runtime(format!("Wasm Component compile failed: {e}")))?;

    let mut linker: Linker<WasmPluginState> = Linker::new(engine);
    wasmtime_wasi::p2::add_to_linker_sync(&mut linker)
        .map_err(|e| PluginError::Runtime(format!("Wasm WASI linker setup failed: {e}")))?;
    Plugin::add_to_linker::<_, wasmtime::component::HasSelf<_>>(&mut linker, |state| state)
        .map_err(|e| PluginError::Runtime(format!("Wasm linker setup failed: {e}")))?;

    // Strictly empty WASI context: zero host env, zero preopened dirs, zero network, zero stdio inheritance.
    let wasi = WasiCtxBuilder::new().build();
    let mut store = Store::new(
        engine,
        WasmPluginState {
            bridge,
            wasi,
            table: ResourceTable::new(),
        },
    );
    store
        .set_fuel(hook.wasm_fuel_limit())
        .map_err(|e| PluginError::Runtime(format!("Wasm fuel config failed: {e}")))?;
    store.set_epoch_deadline(1);

    let timeout_ms = hook.timeout_ms();
    let done = Arc::new(AtomicBool::new(false));
    let done_watchdog = Arc::clone(&done);
    let engine_watchdog = engine.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(timeout_ms));
        if !done_watchdog.load(Ordering::Relaxed) {
            engine_watchdog.increment_epoch();
        }
    });

    let call_result = (|| -> Result<Option<Value>> {
        let bindings = Plugin::instantiate(&mut store, &component, &linker)
            .map_err(|e| PluginError::Runtime(format!("Wasm Component instantiation failed: {e}")))?;
        let req_json = serde_json::to_string(request)?;
        let hooks = bindings.adm_plugin_hooks();
        let raw = match hook {
            HookKind::CaptureEnrich => hooks.call_on_capture_enrich(&mut store, &req_json),
            HookKind::ResolveUrl => hooks.call_on_resolve_url(&mut store, &req_json),
            HookKind::BeforeDownload => hooks.call_before_download(&mut store, &req_json),
            HookKind::AfterDownload => hooks.call_after_download(&mut store, &req_json),
        }
        .map_err(|e| classify_wasm_trap(e, timeout_ms))?;

        let opt_json = raw.map_err(|msg| {
            if msg.contains("Permission denied") || msg.contains("not permitted") {
                PluginError::PermissionDenied(msg)
            } else {
                PluginError::Runtime(format!("Wasm hook returned error: {msg}"))
            }
        })?;

        let Some(json_str) = opt_json else {
            return Ok(None);
        };
        let parsed: Value = serde_json::from_str(&json_str).map_err(|e| {
            PluginError::Runtime(format!("Wasm hook returned invalid JSON: {e}"))
        })?;
        if parsed.is_null() {
            return Ok(None);
        }
        Ok(Some(parsed))
    })();

    done.store(true, Ordering::Relaxed);
    call_result
}

fn classify_wasm_trap(err: wasmtime::Error, timeout_ms: u64) -> PluginError {
    if let Some(trap) = err.downcast_ref::<wasmtime::Trap>() {
        return match trap {
            wasmtime::Trap::OutOfFuel => {
                PluginError::Runtime("Wasm plugin exceeded fuel instruction budget".to_string())
            }
            wasmtime::Trap::Interrupt => PluginError::Timeout(timeout_ms),
            other => PluginError::Runtime(format!("Wasm trap: {other}")),
        };
    }
    let full = format!("{err:#}");
    let lower = full.to_ascii_lowercase();
    if lower.contains("epoch") || lower.contains("interrupt") {
        PluginError::Timeout(timeout_ms)
    } else if lower.contains("fuel") {
        PluginError::Runtime("Wasm plugin exceeded fuel instruction budget".to_string())
    } else {
        PluginError::Runtime(format!("Wasm trap: {full}"))
    }
}
