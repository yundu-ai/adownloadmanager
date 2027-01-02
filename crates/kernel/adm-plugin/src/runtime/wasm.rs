use serde_json::Value;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use wasmtime::component::{Component, Linker};
use wasmtime::{Config, Engine, Store, StoreLimits, StoreLimitsBuilder};
use wasmtime_wasi::{ResourceTable, WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};

use crate::host::{PluginHostBridge, PluginHttpRequest};
use crate::runtime::HookKind;
use crate::{PluginError, Result};

const EPOCH_TICK_MS: u64 = 50;
const MAX_CACHED_COMPONENTS: usize = 64;
/// Maximum linear memory a single Wasm Component store may grow to (32 MiB).
pub const MAX_WASM_MEMORY_BYTES: usize = 32 * 1024 * 1024;
const MAX_WASM_TABLES: usize = 16;
const MAX_WASM_INSTANCES: usize = 16;

/// Compute the Wasmtime epoch deadline tick count for a given wall-clock timeout.
pub fn wasm_deadline_ticks(timeout_ms: u64) -> u64 {
    timeout_ms.div_ceil(EPOCH_TICK_MS).max(2)
}

wasmtime::component::bindgen!({
    path: "../../../wit/adm-plugin/world.wit",
    world: "plugin",
});

struct WasmPluginState {
    bridge: PluginHostBridge,
    wasi: WasiCtx,
    table: ResourceTable,
    limits: StoreLimits,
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
        let engine = Engine::new(&config).map_err(|e| e.to_string())?;
        // Single monotonic background ticker advances epoch every EPOCH_TICK_MS so each Store's
        // independent deadline cannot prematurely interrupt concurrent healthy Wasm invocations.
        let ticker_engine = engine.clone();
        let _ = std::thread::Builder::new()
            .name("adm-wasm-epoch-ticker".to_string())
            .spawn(move || loop {
                std::thread::sleep(Duration::from_millis(EPOCH_TICK_MS));
                ticker_engine.increment_epoch();
            });
        Ok(engine)
    });
    res.as_ref()
        .map_err(|e| PluginError::Runtime(format!("wasmtime engine init failed: {e}")))
}

fn shared_wasm_linker(engine: &Engine) -> Result<&'static Linker<WasmPluginState>> {
    static LINKER: OnceLock<std::result::Result<Linker<WasmPluginState>, String>> = OnceLock::new();
    let res = LINKER.get_or_init(|| {
        let mut linker: Linker<WasmPluginState> = Linker::new(engine);
        wasmtime_wasi::p2::add_to_linker_sync(&mut linker)
            .map_err(|e| format!("Wasm WASI linker setup failed: {e}"))?;
        Plugin::add_to_linker::<_, wasmtime::component::HasSelf<_>>(&mut linker, |state| state)
            .map_err(|e| format!("Wasm linker setup failed: {e}"))?;
        Ok(linker)
    });
    res.as_ref().map_err(|e| PluginError::Runtime(e.clone()))
}

struct CachedWasmPre {
    raw: Box<[u8]>,
    pre: Arc<PluginPre<WasmPluginState>>,
}

/// Fast O(1) fingerprint over length + head/mid/tail slices; collisions are resolved by exact byte comparison.
fn fast_wasm_fingerprint(bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    let len = bytes.len();
    len.hash(&mut hasher);
    if len <= 192 {
        bytes.hash(&mut hasher);
    } else {
        let mid = len / 2;
        bytes[..64].hash(&mut hasher);
        bytes[mid - 32..mid + 32].hash(&mut hasher);
        bytes[len - 64..].hash(&mut hasher);
    }
    hasher.finish()
}

fn compile_or_cached_plugin_pre(
    engine: &Engine,
    bytes: &[u8],
) -> Result<Arc<PluginPre<WasmPluginState>>> {
    static CACHE: OnceLock<Mutex<(usize, HashMap<u64, Vec<CachedWasmPre>>)>> = OnceLock::new();
    let fp = fast_wasm_fingerprint(bytes);
    let cache = CACHE.get_or_init(|| Mutex::new((0, HashMap::new())));

    if let Ok(guard) = cache.lock() {
        if let Some(bucket) = guard.1.get(&fp) {
            if let Some(hit) = bucket.iter().find(|entry| entry.raw.as_ref() == bytes) {
                return Ok(Arc::clone(&hit.pre));
            }
        }
    }

    let component = Component::new(engine, bytes)
        .map_err(|e| PluginError::InvalidPackage(format!("Invalid Wasm Component: {e}")))?;
    let linker = shared_wasm_linker(engine)?;
    let instance_pre = linker
        .instantiate_pre(&component)
        .map_err(|e| PluginError::InvalidPackage(format!("Invalid Wasm Component: {e}")))?;
    let plugin_pre = PluginPre::new(instance_pre)
        .map_err(|e| PluginError::InvalidPackage(format!("Invalid Wasm Component: {e}")))?;
    let pre = Arc::new(plugin_pre);

    if let Ok(mut guard) = cache.lock() {
        if guard.0 >= MAX_CACHED_COMPONENTS {
            guard.0 = 0;
            guard.1.clear();
        }
        guard.0 += 1;
        guard.1.entry(fp).or_default().push(CachedWasmPre {
            raw: bytes.into(),
            pre: Arc::clone(&pre),
        });
    }
    Ok(pre)
}

/// Validate and warm-cache raw bytes as a valid WebAssembly Component implementing `adm:plugin@0.1.0/plugin`.
pub fn validate_wasm_component(bytes: &[u8]) -> Result<()> {
    let engine = shared_wasm_engine()?;
    let _ = compile_or_cached_plugin_pre(engine, bytes)?;
    Ok(())
}

/// Execute a WebAssembly Component Model (WIT) plugin hook with strict `fuel` budget
/// and independent per-store epoch deadline timeout.
pub fn invoke_wasm_hook(
    bytes: &[u8],
    hook: HookKind,
    request: &Value,
    bridge: PluginHostBridge,
    timeout_ms: u64,
) -> Result<Option<Value>> {
    let engine = shared_wasm_engine()?;
    let plugin_pre = compile_or_cached_plugin_pre(engine, bytes)
        .map_err(|e| PluginError::Runtime(format!("Wasm Component compile failed: {e}")))?;

    // Strictly empty WASI context: zero host env, zero preopened dirs, zero network, zero stdio inheritance.
    let wasi = WasiCtxBuilder::new().build();
    let limits = StoreLimitsBuilder::new()
        .memory_size(MAX_WASM_MEMORY_BYTES)
        .tables(MAX_WASM_TABLES)
        .instances(MAX_WASM_INSTANCES)
        .build();
    let mut store = Store::new(
        engine,
        WasmPluginState {
            bridge,
            wasi,
            table: ResourceTable::new(),
            limits,
        },
    );
    store.limiter(|state| &mut state.limits);
    store
        .set_fuel(hook.wasm_fuel_limit())
        .map_err(|e| PluginError::Runtime(format!("Wasm fuel config failed: {e}")))?;
    let ticks = wasm_deadline_ticks(timeout_ms);
    store.set_epoch_deadline(ticks);

    let bindings = plugin_pre
        .instantiate(&mut store)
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
    let parsed: Value = serde_json::from_str(&json_str)
        .map_err(|e| PluginError::Runtime(format!("Wasm hook returned invalid JSON: {e}")))?;
    if parsed.is_null() {
        return Ok(None);
    }
    Ok(Some(parsed))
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
