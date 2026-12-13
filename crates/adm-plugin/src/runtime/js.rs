use boa_engine::object::ObjectInitializer;
use boa_engine::property::Attribute;
use boa_engine::{
    js_string, Context, JsArgs, JsError, JsNativeError, JsResult, JsValue, NativeFunction, Source,
};
use serde_json::Value;
use std::sync::mpsc;
use std::time::Duration;

use crate::host::{PluginHostBridge, PluginHttpRequest};
use crate::runtime::HookKind;
use crate::{PluginError, Result};

const JS_RECURSION_LIMIT: usize = 128;

/// Execute a JS plugin hook inside an isolated `boa_engine` context with strict loop,
/// recursion, and wall-clock timeout limits.
pub fn invoke_js_hook(
    source: &str,
    hook: HookKind,
    request: &Value,
    bridge: PluginHostBridge,
    timeout_ms: u64,
) -> Result<Option<Value>> {
    let source = source.to_string();
    let request = request.clone();
    let (tx, rx) = mpsc::channel();

    std::thread::spawn(move || {
        let res = run_js_in_context(&source, hook, &request, bridge);
        let _ = tx.send(res);
    });

    match rx.recv_timeout(Duration::from_millis(timeout_ms)) {
        Ok(res) => res,
        Err(mpsc::RecvTimeoutError::Timeout) => Err(PluginError::Timeout(timeout_ms)),
        Err(mpsc::RecvTimeoutError::Disconnected) => Err(PluginError::Runtime(
            "JS sandbox worker terminated unexpectedly".to_string(),
        )),
    }
}

fn json_value_to_js(value: &Value, ctx: &mut Context) -> JsResult<JsValue> {
    JsValue::from_json(value, ctx)
}

fn map_host_error(err: PluginError) -> JsError {
    JsError::from_native(JsNativeError::error().with_message(err.to_string()))
}

/// Resolve a top-level hook function whether declared via `function foo()` (global object property)
/// or lexical `const foo = (...) => ...` / `let foo = ...` (global lexical environment).
fn lookup_hook_binding(ctx: &mut Context, fn_name: &str) -> Result<JsValue> {
    let global_val = ctx
        .global_object()
        .get(js_string!(fn_name), ctx)
        .map_err(|e| PluginError::Runtime(format!("JS lookup '{fn_name}' failed: {e}")))?;
    if global_val.is_callable() {
        return Ok(global_val);
    }

    let probe = format!("typeof {fn_name} === 'function' ? {fn_name} : undefined");
    ctx.eval(Source::from_bytes(probe.as_bytes()))
        .map_err(|e| PluginError::Runtime(format!("JS lookup '{fn_name}' failed: {e}")))
}

fn run_js_in_context(
    source: &str,
    hook: HookKind,
    request: &Value,
    bridge: PluginHostBridge,
) -> Result<Option<Value>> {
    let mut ctx = Context::default();
    ctx.runtime_limits_mut()
        .set_loop_iteration_limit(hook.js_loop_limit());
    ctx.runtime_limits_mut()
        .set_recursion_limit(JS_RECURSION_LIMIT);

    install_adm_host_object(&mut ctx, bridge)?;

    ctx.eval(Source::from_bytes(source.as_bytes()))
        .map_err(|e| PluginError::Runtime(format!("JS evaluation error: {e}")))?;

    let fn_name = hook.js_fn_name();
    let hook_val = lookup_hook_binding(&mut ctx, fn_name)?;
    let Some(callable) = hook_val.as_callable() else {
        return Ok(None);
    };

    let req_js = json_value_to_js(request, &mut ctx)
        .map_err(|e| PluginError::Runtime(format!("JS request conversion failed: {e}")))?;
    let out = callable
        .call(&JsValue::undefined(), &[req_js], &mut ctx)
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
        .to_json(&mut ctx)
        .map_err(|e| {
            PluginError::Runtime(format!("JS hook '{fn_name}' returned non-JSON value: {e}"))
        })?
        .unwrap_or(Value::Null);
    if parsed.is_null() {
        return Ok(None);
    }
    Ok(Some(parsed))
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

    ctx.register_global_property(js_string!("adm"), adm_obj, Attribute::READONLY)
        .map_err(|e| PluginError::Runtime(format!("failed to register adm host object: {e}")))?;
    Ok(())
}
