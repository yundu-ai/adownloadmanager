//! Embedded JavaScript PAC evaluator powered by pure-Rust `boa_engine`.

use boa_engine::{js_string, Context, JsValue, Source};
use std::collections::HashMap;
use tracing::warn;

use super::dns::with_scoped_dns_overrides;
use super::host_fns::register_pac_host_functions;

const PAC_LOOP_LIMIT: u64 = 200_000;
const PAC_RECURSION_LIMIT: usize = 256;

/// Evaluate a full JavaScript PAC script's `FindProxyForURL(url, host)` function,
/// returning the raw PAC directive string (e.g. `"PROXY 127.0.0.1:8080; DIRECT"`).
pub fn eval_pac_directive(script: &str, url: &str, host: &str) -> Option<String> {
    eval_pac_inner(script, url, host)
}

/// Evaluate a PAC script with deterministic scoped DNS overrides (offline-safe for tests).
pub fn eval_pac_directive_with_dns(
    script: &str,
    url: &str,
    host: &str,
    dns_overrides: HashMap<String, Option<String>>,
) -> Option<String> {
    with_scoped_dns_overrides(dns_overrides, || eval_pac_inner(script, url, host))
}

fn eval_pac_inner(script: &str, url: &str, host: &str) -> Option<String> {
    if script.trim().is_empty() {
        return None;
    }
    let mut ctx = Context::default();
    ctx.runtime_limits_mut()
        .set_loop_iteration_limit(PAC_LOOP_LIMIT);
    ctx.runtime_limits_mut()
        .set_recursion_limit(PAC_RECURSION_LIMIT);

    if let Err(err) = register_pac_host_functions(&mut ctx) {
        warn!(error = %err, "failed to register PAC host functions");
        return None;
    }

    if let Err(err) = ctx.eval(Source::from_bytes(script.as_bytes())) {
        warn!(error = %err, "failed to evaluate PAC script");
        return None;
    }

    let func_val = match ctx
        .global_object()
        .get(js_string!("FindProxyForURL"), &mut ctx)
    {
        Ok(v) => v,
        Err(err) => {
            warn!(error = %err, "FindProxyForURL lookup failed");
            return None;
        }
    };

    let Some(func) = func_val.as_callable() else {
        warn!("PAC script does not define callable FindProxyForURL");
        return None;
    };

    let args = [
        JsValue::from(js_string!(url)),
        JsValue::from(js_string!(host)),
    ];
    let result = match func.call(&JsValue::undefined(), &args, &mut ctx) {
        Ok(val) => val,
        Err(err) => {
            warn!(error = %err, url, host, "FindProxyForURL execution threw error");
            return None;
        }
    };

    if result.is_undefined() || result.is_null() {
        return None;
    }
    match result.to_string(&mut ctx) {
        Ok(s) => {
            let out = s.to_std_string_escaped();
            let trimmed = out.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        }
        Err(err) => {
            warn!(error = %err, "failed to coerce PAC return value to string");
            None
        }
    }
}
