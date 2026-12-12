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
) -> Result<Option<Value>> {
    let source = source.to_string();
    let req_json = serde_json::to_string(request)?;
    let timeout_ms = hook.timeout_ms();
    let (tx, rx) = mpsc::channel();

    std::thread::spawn(move || {
        let res = run_js_in_context(&source, hook, &req_json, bridge);
        let _ = tx.send(res);
    });

    match rx.recv_timeout(Duration::from_millis(timeout_ms)) {
        Ok(res) => res,
        Err(mpsc::RecvTimeoutError::Timeout) => Err(PluginError::Timeout(timeout_ms)),
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            Err(PluginError::Runtime("JS sandbox worker terminated unexpectedly".to_string()))
        }
    }
}

fn run_js_in_context(
    source: &str,
    hook: HookKind,
    req_json: &str,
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
    let req_literal = serde_json::to_string(req_json)?;
    let call_script = format!(
        "(function() {{
            if (typeof {fn_name} !== 'function') {{
                return '__ADM_NOT_IMPLEMENTED__';
            }}
            var req = JSON.parse({req_literal});
            var out = {fn_name}(req);
            if (out === null || typeof out === 'undefined') {{
                return '__ADM_NULL__';
            }}
            return JSON.stringify(out);
        }})()"
    );

    let val = ctx
        .eval(Source::from_bytes(call_script.as_bytes()))
        .map_err(|e| {
            let msg = e.to_string();
            if msg.contains("Permission denied") || msg.contains("not permitted") {
                PluginError::PermissionDenied(msg)
            } else {
                PluginError::Runtime(format!("JS hook '{fn_name}' failed: {msg}"))
            }
        })?;

    let text = val
        .to_string(&mut ctx)
        .map_err(|e| PluginError::Runtime(format!("JS result conversion failed: {e}")))?
        .to_std_string_escaped();

    if text == "__ADM_NOT_IMPLEMENTED__" || text == "__ADM_NULL__" {
        return Ok(None);
    }

    let parsed: Value = serde_json::from_str(&text).map_err(|e| {
        PluginError::Runtime(format!("JS hook '{fn_name}' returned non-JSON value: {e}"))
    })?;
    if parsed.is_null() {
        return Ok(None);
    }
    Ok(Some(parsed))
}

fn install_adm_host_object(ctx: &mut Context, bridge: PluginHostBridge) -> Result<()> {
    let settings_json = bridge.settings_json();
    let log_bridge = bridge.clone();
    let http_bridge = bridge.clone();
    let read_bridge = bridge.clone();
    let write_bridge = bridge.clone();
    let proc_bridge = bridge;

    let get_settings_fn = unsafe {
        NativeFunction::from_closure(move |_this, _args, ctx| -> JsResult<JsValue> {
            let escaped = serde_json::to_string(&settings_json).unwrap_or_else(|_| "\"{}\"".into());
            let script = format!("JSON.parse({escaped})");
            ctx.eval(Source::from_bytes(script.as_bytes()))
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
                JsError::from_native(JsNativeError::typ().with_message("httpRequest expects an object"))
            })?;
            let req: PluginHttpRequest = serde_json::from_value(json_val).map_err(|e| {
                JsError::from_native(JsNativeError::typ().with_message(format!("invalid httpRequest: {e}")))
            })?;
            let resp = http_bridge
                .http_request(&req)
                .map_err(|e| JsError::from_native(JsNativeError::error().with_message(e.to_string())))?;
            let resp_json = serde_json::to_string(&resp).unwrap_or_else(|_| "{}".to_string());
            let escaped = serde_json::to_string(&resp_json).unwrap_or_else(|_| "\"{}\"".into());
            ctx.eval(Source::from_bytes(format!("JSON.parse({escaped})").as_bytes()))
        })
    };

    let fs_read_fn = unsafe {
        NativeFunction::from_closure(move |_this, args, ctx| -> JsResult<JsValue> {
            let path = args
                .get_or_undefined(0)
                .to_string(ctx)?
                .to_std_string_escaped();
            let content = read_bridge
                .fs_read_text(&path)
                .map_err(|e| JsError::from_native(JsNativeError::error().with_message(e.to_string())))?;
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
                .map_err(|e| JsError::from_native(JsNativeError::error().with_message(e.to_string())))?;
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
                .map_err(|e| JsError::from_native(JsNativeError::error().with_message(e.to_string())))?;
            let out_json = serde_json::to_string(&out).unwrap_or_else(|_| "{}".to_string());
            let escaped = serde_json::to_string(&out_json).unwrap_or_else(|_| "\"{}\"".into());
            ctx.eval(Source::from_bytes(format!("JSON.parse({escaped})").as_bytes()))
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
