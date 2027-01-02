use boa_engine::object::ObjectInitializer;
use boa_engine::property::{Attribute, PropertyKey};
use boa_engine::script::Script;
use boa_engine::{
    js_string, Context, JsArgs, JsError, JsNativeError, JsObject, JsResult, JsValue,
    NativeFunction, Source,
};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::Duration;

use crate::host::{PluginHostBridge, PluginHttpRequest};
use crate::runtime::HookKind;
use crate::{PluginError, Result};

const JS_RECURSION_LIMIT: usize = 128;
const MAX_IDLE_WORKERS: usize = 4;
const MAX_CACHED_FACTORIES: usize = 32;

const FREEZE_INTRINSICS_SCRIPT: &str = r#"
(function() {
  var targets = [
    Object.prototype,
    Array.prototype,
    String.prototype,
    Number.prototype,
    Boolean.prototype,
    Function.prototype,
    RegExp.prototype,
    Date.prototype,
    Map.prototype,
    Set.prototype,
    Error.prototype,
    JSON,
    Math
  ];
  for (var i = 0; i < targets.length; i++) {
    if (targets[i]) Object.freeze(targets[i]);
  }
})();
"#;

struct JsRequest {
    source: String,
    fn_name: String,
    loop_limit: u64,
    request: Value,
    bridge: PluginHostBridge,
    resp_tx: mpsc::SyncSender<Result<Option<Value>>>,
}

struct JsWorker {
    req_tx: mpsc::SyncSender<JsRequest>,
}

impl JsWorker {
    fn spawn() -> Result<Self> {
        let (req_tx, req_rx) = mpsc::sync_channel::<JsRequest>(1);
        std::thread::Builder::new()
            .name("adm-js-worker".to_string())
            .spawn(move || {
                let mut runtime = JsWorkerRuntime::new();
                while let Ok(req) = req_rx.recv() {
                    let res = runtime.execute(
                        &req.source,
                        &req.fn_name,
                        req.loop_limit,
                        &req.request,
                        req.bridge,
                    );
                    let _ = req.resp_tx.send(res);
                }
            })
            .map_err(|e| PluginError::Runtime(format!("failed to spawn JS sandbox worker: {e}")))?;
        Ok(Self { req_tx })
    }
}

fn worker_pool() -> &'static Mutex<Vec<JsWorker>> {
    static POOL: OnceLock<Mutex<Vec<JsWorker>>> = OnceLock::new();
    POOL.get_or_init(|| Mutex::new(Vec::with_capacity(MAX_IDLE_WORKERS)))
}

fn acquire_worker() -> Result<JsWorker> {
    if let Ok(mut guard) = worker_pool().lock() {
        if let Some(worker) = guard.pop() {
            return Ok(worker);
        }
    }
    JsWorker::spawn()
}

fn release_worker(worker: JsWorker) {
    if let Ok(mut guard) = worker_pool().lock() {
        if guard.len() < MAX_IDLE_WORKERS {
            guard.push(worker);
        }
    }
}

/// Execute a JS plugin hook inside an isolated `boa_engine` context with strict loop,
/// recursion, and wall-clock timeout limits.
pub fn invoke_js_hook(
    source: &str,
    hook: HookKind,
    request: &Value,
    bridge: PluginHostBridge,
    timeout_ms: u64,
) -> Result<Option<Value>> {
    invoke_js_named_fn(
        source,
        hook.js_fn_name(),
        hook.js_loop_limit(),
        request,
        bridge,
        timeout_ms,
    )
}

/// Execute an arbitrary exported extension-point function (e.g. `can_handle_transfer`, `on_subtitle_fetch`)
/// inside the isolated `boa_engine` sandbox.
pub fn invoke_js_named_fn(
    source: &str,
    fn_name: &str,
    loop_limit: u64,
    request: &Value,
    bridge: PluginHostBridge,
    timeout_ms: u64,
) -> Result<Option<Value>> {
    let worker = acquire_worker()?;
    let (resp_tx, resp_rx) = mpsc::sync_channel(1);
    let req = JsRequest {
        source: source.to_string(),
        fn_name: fn_name.to_string(),
        loop_limit,
        request: request.clone(),
        bridge,
        resp_tx,
    };

    let worker = match worker.req_tx.send(req) {
        Ok(()) => worker,
        Err(mpsc::SendError(req)) => {
            // Stale worker exited; retry once with a fresh worker.
            let fresh = JsWorker::spawn()?;
            fresh.req_tx.send(req).map_err(|_| {
                PluginError::Runtime("JS sandbox worker terminated unexpectedly".to_string())
            })?;
            fresh
        }
    };

    match resp_rx.recv_timeout(Duration::from_millis(timeout_ms)) {
        Ok(res) => {
            release_worker(worker);
            res
        }
        Err(mpsc::RecvTimeoutError::Timeout) => {
            // Do not return a timed-out worker to the pool; drop it so future calls get a clean worker.
            drop(worker);
            Err(PluginError::Timeout(timeout_ms))
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            drop(worker);
            Err(PluginError::Runtime(
                "JS sandbox worker terminated unexpectedly".to_string(),
            ))
        }
    }
}

struct JsWorkerRuntime {
    ctx: Context,
    initial_globals: HashSet<PropertyKey>,
    factory_cache: HashMap<String, JsObject>,
}

impl JsWorkerRuntime {
    fn new() -> Self {
        let mut ctx = Context::default();
        let _ = ctx.eval(Source::from_bytes(FREEZE_INTRINSICS_SCRIPT.as_bytes()));
        let initial_globals = ctx
            .global_object()
            .own_property_keys(&mut ctx)
            .unwrap_or_default()
            .into_iter()
            .collect();
        Self {
            ctx,
            initial_globals,
            factory_cache: HashMap::new(),
        }
    }

    fn execute(
        &mut self,
        source: &str,
        fn_name: &str,
        loop_limit: u64,
        request: &Value,
        bridge: PluginHostBridge,
    ) -> Result<Option<Value>> {
        self.ctx
            .runtime_limits_mut()
            .set_loop_iteration_limit(loop_limit);
        self.ctx
            .runtime_limits_mut()
            .set_recursion_limit(JS_RECURSION_LIMIT);

        let result = self.execute_inner(source, fn_name, request, bridge);

        // Always clean up globalThis after each invocation so plugins cannot leak state across calls.
        self.ctx
            .runtime_limits_mut()
            .set_loop_iteration_limit(u64::MAX);
        if self.cleanup_globals().is_err() {
            *self = Self::new();
        }
        result
    }

    fn execute_inner(
        &mut self,
        source: &str,
        fn_name: &str,
        request: &Value,
        bridge: PluginHostBridge,
    ) -> Result<Option<Value>> {
        install_adm_host_object(&mut self.ctx, bridge)?;

        let factory = self.get_or_compile_factory(source)?;
        let global_this = JsValue::from(self.ctx.global_object());
        let hooks_val = factory
            .call(&global_this, &[], &mut self.ctx)
            .map_err(|e| PluginError::Runtime(format!("JS evaluation error: {e}")))?;

        let Some(hooks_obj) = hooks_val.as_object() else {
            return Ok(None);
        };
        let hook_val = hooks_obj
            .get(js_string!(fn_name), &mut self.ctx)
            .map_err(|e| PluginError::Runtime(format!("JS lookup '{fn_name}' failed: {e}")))?;
        let Some(callable) = hook_val.as_callable() else {
            return Ok(None);
        };

        let req_js = json_value_to_js(request, &mut self.ctx)
            .map_err(|e| PluginError::Runtime(format!("JS request conversion failed: {e}")))?;
        let out = callable
            .call(&JsValue::undefined(), &[req_js], &mut self.ctx)
            .map_err(|e| {
                let msg = e.to_string();
                if msg.contains("Permission denied") || msg.contains("not permitted") {
                    PluginError::PermissionDenied(msg)
                } else {
                    PluginError::Runtime(format!("JS hook '{fn_name}' failed: {msg}"))
                }
            })?;

        if out.is_null() || out.is_undefined() {
            return Ok(None);
        }
        let parsed = out
            .to_json(&mut self.ctx)
            .map_err(|e| {
                PluginError::Runtime(format!("JS hook '{fn_name}' returned non-JSON value: {e}"))
            })?
            .unwrap_or(Value::Null);
        if parsed.is_null() {
            return Ok(None);
        }
        Ok(Some(parsed))
    }

    fn get_or_compile_factory(&mut self, source: &str) -> Result<JsObject> {
        if let Some(cached) = self.factory_cache.get(source) {
            return Ok(cached.clone());
        }

        // Validate standalone script syntax in an isolated context so top-level `let`/`const`
        // declarations never pollute the reusable worker's global lexical scope.
        let mut syntax_ctx = Context::default();
        Script::parse(Source::from_bytes(source.as_bytes()), None, &mut syntax_ctx)
            .map_err(|e| PluginError::Runtime(format!("JS evaluation error: {e}")))?;

        let wrapped = format!(
            "(function() {{\n{source}\n;return {{\n\
             on_capture_enrich: typeof on_capture_enrich === 'function' ? on_capture_enrich : globalThis.on_capture_enrich,\n\
             on_resolve_url: typeof on_resolve_url === 'function' ? on_resolve_url : globalThis.on_resolve_url,\n\
             before_download: typeof before_download === 'function' ? before_download : globalThis.before_download,\n\
             after_download: typeof after_download === 'function' ? after_download : globalThis.after_download,\n\
             can_handle_transfer: typeof can_handle_transfer === 'function' ? can_handle_transfer : globalThis.can_handle_transfer,\n\
             on_subtitle_fetch: typeof on_subtitle_fetch === 'function' ? on_subtitle_fetch : globalThis.on_subtitle_fetch\n\
             }};\n}})"
        );
        let val = self
            .ctx
            .eval(Source::from_bytes(wrapped.as_bytes()))
            .map_err(|e| PluginError::Runtime(format!("JS evaluation error: {e}")))?;
        let factory = val
            .as_object()
            .ok_or_else(|| PluginError::Runtime("JS factory compilation failed".to_string()))?
            .clone();

        if self.factory_cache.len() >= MAX_CACHED_FACTORIES {
            self.factory_cache.clear();
        }
        self.factory_cache
            .insert(source.to_string(), factory.clone());
        Ok(factory)
    }

    fn cleanup_globals(&mut self) -> JsResult<()> {
        let global = self.ctx.global_object();
        let keys = global.own_property_keys(&mut self.ctx)?;
        for key in keys {
            if !self.initial_globals.contains(&key) {
                global.delete_property_or_throw(key, &mut self.ctx)?;
            }
        }
        Ok(())
    }
}

fn json_value_to_js(value: &Value, ctx: &mut Context) -> JsResult<JsValue> {
    JsValue::from_json(value, ctx)
}

fn map_host_error(err: PluginError) -> JsError {
    JsError::from_native(JsNativeError::error().with_message(err.to_string()))
}

fn install_adm_host_object(ctx: &mut Context, bridge: PluginHostBridge) -> Result<()> {
    let settings_val = bridge.settings.clone();
    let log_bridge = bridge.clone();
    let http_bridge = bridge.clone();
    let read_bridge = bridge.clone();
    let write_bridge = bridge.clone();
    let proc_bridge = bridge;

    let get_settings_fn = unsafe {
        NativeFunction::from_closure(move |_this, _args, ctx| -> JsResult<JsValue> {
            json_value_to_js(&settings_val, ctx)
        })
    };

    let log_fn = unsafe {
        NativeFunction::from_closure(move |_this, args, ctx| -> JsResult<JsValue> {
            let level = args
                .get_or_undefined(0)
                .to_string(ctx)?
                .to_std_string_escaped();
            let message = args
                .get_or_undefined(1)
                .to_string(ctx)?
                .to_std_string_escaped();
            log_bridge.log(&level, &message);
            Ok(JsValue::undefined())
        })
    };

    let http_fn = unsafe {
        NativeFunction::from_closure(move |_this, args, ctx| -> JsResult<JsValue> {
            let req_arg = args.get_or_undefined(0);
            let json_val = req_arg.to_json(ctx)?.ok_or_else(|| {
                JsError::from_native(
                    JsNativeError::typ().with_message("httpRequest expects an object"),
                )
            })?;
            let req: PluginHttpRequest = serde_json::from_value(json_val).map_err(|e| {
                JsError::from_native(
                    JsNativeError::typ().with_message(format!("invalid httpRequest: {e}")),
                )
            })?;
            let resp = http_bridge.http_request(&req).map_err(map_host_error)?;
            let resp_val = serde_json::to_value(&resp).unwrap_or(Value::Null);
            json_value_to_js(&resp_val, ctx)
        })
    };

    let fs_read_fn = unsafe {
        NativeFunction::from_closure(move |_this, args, ctx| -> JsResult<JsValue> {
            let path = args
                .get_or_undefined(0)
                .to_string(ctx)?
                .to_std_string_escaped();
            let content = read_bridge.fs_read_text(&path).map_err(map_host_error)?;
            Ok(JsValue::from(js_string!(content)))
        })
    };

    let fs_write_fn = unsafe {
        NativeFunction::from_closure(move |_this, args, ctx| -> JsResult<JsValue> {
            let path = args
                .get_or_undefined(0)
                .to_string(ctx)?
                .to_std_string_escaped();
            let content = args
                .get_or_undefined(1)
                .to_string(ctx)?
                .to_std_string_escaped();
            write_bridge
                .fs_write_text(&path, &content)
                .map_err(map_host_error)?;
            Ok(JsValue::undefined())
        })
    };

    let run_proc_fn = unsafe {
        NativeFunction::from_closure(move |_this, args, ctx| -> JsResult<JsValue> {
            let program = args
                .get_or_undefined(0)
                .to_string(ctx)?
                .to_std_string_escaped();
            let args_val = args
                .get_or_undefined(1)
                .to_json(ctx)?
                .unwrap_or_else(|| Value::Array(Vec::new()));
            let proc_args: Vec<String> = serde_json::from_value(args_val).unwrap_or_default();
            let out = proc_bridge
                .run_process(&program, &proc_args)
                .map_err(map_host_error)?;
            let out_val = serde_json::to_value(&out).unwrap_or(Value::Null);
            json_value_to_js(&out_val, ctx)
        })
    };

    let adm_obj = ObjectInitializer::new(ctx)
        .function(get_settings_fn, js_string!("getSettings"), 0)
        .function(log_fn, js_string!("log"), 2)
        .function(http_fn, js_string!("httpRequest"), 1)
        .function(fs_read_fn, js_string!("fsReadText"), 1)
        .function(fs_write_fn, js_string!("fsWriteText"), 2)
        .function(run_proc_fn, js_string!("runProcess"), 2)
        .build();

    ctx.register_global_property(js_string!("adm"), adm_obj, Attribute::CONFIGURABLE)
        .map_err(|e| PluginError::Runtime(format!("failed to register adm host object: {e}")))?;
    Ok(())
}
