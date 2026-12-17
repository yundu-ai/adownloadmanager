//! Embedded JavaScript PAC evaluator powered by pure-Rust `boa_engine`.
//!
//! Uses a two-layer acceleration pipeline:
//! 1. A bounded in-memory result cache keyed by `(script_hash, script_len, url, host)` with a
//!    short TTL (bypassed for time-dependent PAC scripts and active DNS overrides).
//! 2. A reusable dedicated PAC worker thread holding the compiled `boa_engine::Context` and
//!    `FindProxyForURL` callable across invocations so distinct URLs skip VM bootstrap,
//!    host-function registration, and script re-parsing.

use boa_engine::{js_string, Context, JsObject, JsValue, Source};
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tracing::warn;

use super::dns::{
    current_scoped_dns_overrides, has_active_dns_overrides, with_scoped_dns_overrides,
};
use super::host_fns::register_pac_host_functions;

const PAC_LOOP_LIMIT: u64 = 200_000;
const PAC_RECURSION_LIMIT: usize = 256;
const PAC_RESULT_CACHE_MAX_ENTRIES: usize = 1_024;
const PAC_RESULT_CACHE_TTL: Duration = Duration::from_secs(15);

type PacCacheKey = (u64, usize, String, String);

struct PacCacheEntry {
    result: Option<String>,
    expires_at: Instant,
}

static PAC_RESULT_CACHE: OnceLock<Mutex<HashMap<PacCacheKey, PacCacheEntry>>> = OnceLock::new();
static PAC_WORKER: OnceLock<Mutex<PacWorkerClient>> = OnceLock::new();

fn result_cache() -> &'static Mutex<HashMap<PacCacheKey, PacCacheEntry>> {
    PAC_RESULT_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn worker_client() -> &'static Mutex<PacWorkerClient> {
    PAC_WORKER.get_or_init(|| Mutex::new(PacWorkerClient::spawn()))
}

fn hash_script(script: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in script.as_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn script_uses_time_functions(script: &str) -> bool {
    script.contains("timeRange")
        || script.contains("dateRange")
        || script.contains("weekdayRange")
}

struct PacRequest {
    /// `Some(script)` loads/recompiles the PAC script in the worker VM; `None` reuses the active VM.
    script: Option<String>,
    url: String,
    host: String,
    dns_overrides: Option<HashMap<String, Option<String>>>,
}

enum EvalOutcome {
    Ok(Option<String>),
    /// Script compile/runtime error; worker VM has been reset.
    Error,
}

struct PacWorkerClient {
    req_tx: SyncSender<PacRequest>,
    resp_rx: Receiver<EvalOutcome>,
    loaded_hash: u64,
    loaded_script: String,
    has_loaded: bool,
}

impl PacWorkerClient {
    fn spawn() -> Self {
        let (req_tx, req_rx) = mpsc::sync_channel::<PacRequest>(1);
        let (resp_tx, resp_rx) = mpsc::sync_channel::<EvalOutcome>(1);

        std::thread::Builder::new()
            .name("adm-pac-worker".into())
            .spawn(move || {
                let mut vm = PacVmState::default();
                while let Ok(req) = req_rx.recv() {
                    let outcome = vm.eval_request(req);
                    if resp_tx.send(outcome).is_err() {
                        break;
                    }
                }
            })
            .expect("failed to spawn PAC evaluator worker thread");

        Self {
            req_tx,
            resp_rx,
            loaded_hash: 0,
            loaded_script: String::new(),
            has_loaded: false,
        }
    }

    fn eval(
        &mut self,
        script: &str,
        script_hash: u64,
        url: &str,
        host: &str,
        dns_overrides: Option<HashMap<String, Option<String>>>,
    ) -> EvalOutcome {
        let reuse = self.has_loaded
            && self.loaded_hash == script_hash
            && self.loaded_script == script;

        let req = PacRequest {
            script: if reuse { None } else { Some(script.to_string()) },
            url: url.to_string(),
            host: host.to_string(),
            dns_overrides: dns_overrides.clone(),
        };

        let outcome = match self.req_tx.send(req).ok().and_then(|()| self.resp_rx.recv().ok()) {
            Some(res) => res,
            None => {
                // Worker thread exited unexpectedly; respawn and retry once with full script.
                *self = Self::spawn();
                let retry = PacRequest {
                    script: Some(script.to_string()),
                    url: url.to_string(),
                    host: host.to_string(),
                    dns_overrides,
                };
                self.req_tx
                    .send(retry)
                    .ok()
                    .and_then(|()| self.resp_rx.recv().ok())
                    .unwrap_or(EvalOutcome::Error)
            }
        };

        match &outcome {
            EvalOutcome::Ok(_) => {
                if !reuse {
                    self.loaded_hash = script_hash;
                    self.loaded_script.clear();
                    self.loaded_script.push_str(script);
                    self.has_loaded = true;
                }
            }
            EvalOutcome::Error => {
                self.has_loaded = false;
                self.loaded_script.clear();
                self.loaded_hash = 0;
            }
        }

        outcome
    }
}

#[derive(Default)]
struct PacVmState {
    ctx: Option<Context>,
    find_proxy_fn: Option<JsObject>,
}

impl PacVmState {
    fn reset(&mut self) {
        self.ctx = None;
        self.find_proxy_fn = None;
    }

    fn load_script(&mut self, script: &str) -> bool {
        self.reset();

        let mut ctx = Context::default();
        ctx.runtime_limits_mut()
            .set_loop_iteration_limit(PAC_LOOP_LIMIT);
        ctx.runtime_limits_mut()
            .set_recursion_limit(PAC_RECURSION_LIMIT);

        if let Err(err) = register_pac_host_functions(&mut ctx) {
            warn!(error = %err, "failed to register PAC host functions");
            return false;
        }

        if let Err(err) = ctx.eval(Source::from_bytes(script.as_bytes())) {
            warn!(error = %err, "failed to evaluate PAC script");
            return false;
        }

        let func_val = match ctx
            .global_object()
            .get(js_string!("FindProxyForURL"), &mut ctx)
        {
            Ok(v) => v,
            Err(err) => {
                warn!(error = %err, "FindProxyForURL lookup failed");
                return false;
            }
        };

        let Some(func) = func_val.as_callable() else {
            warn!("PAC script does not define callable FindProxyForURL");
            return false;
        };

        self.find_proxy_fn = Some(func.clone());
        self.ctx = Some(ctx);
        true
    }

    fn eval_request(&mut self, req: PacRequest) -> EvalOutcome {
        let PacRequest {
            script,
            url,
            host,
            dns_overrides,
        } = req;

        let mut run = || {
            if let Some(src) = script.as_deref() {
                if !self.load_script(src) {
                    return EvalOutcome::Error;
                }
            }

            let (Some(ctx), Some(func)) = (self.ctx.as_mut(), self.find_proxy_fn.as_ref()) else {
                self.reset();
                return EvalOutcome::Error;
            };

            ctx.runtime_limits_mut()
                .set_loop_iteration_limit(PAC_LOOP_LIMIT);
            ctx.runtime_limits_mut()
                .set_recursion_limit(PAC_RECURSION_LIMIT);

            let args = [
                JsValue::from(js_string!(url.as_str())),
                JsValue::from(js_string!(host.as_str())),
            ];
            let result = match func.call(&JsValue::undefined(), &args, ctx) {
                Ok(val) => val,
                Err(err) => {
                    warn!(error = %err, url, host, "FindProxyForURL execution threw error");
                    self.reset();
                    return EvalOutcome::Error;
                }
            };

            if result.is_undefined() || result.is_null() {
                return EvalOutcome::Ok(None);
            }
            match result.to_string(ctx) {
                Ok(s) => {
                    let out = s.to_std_string_escaped();
                    let trimmed = out.trim();
                    let val = (!trimmed.is_empty()).then(|| trimmed.to_string());
                    EvalOutcome::Ok(val)
                }
                Err(err) => {
                    warn!(error = %err, "failed to coerce PAC return value to string");
                    self.reset();
                    EvalOutcome::Error
                }
            }
        };

        match dns_overrides {
            Some(overrides) => with_scoped_dns_overrides(overrides, run),
            None => run(),
        }
    }
}

/// Evaluate a full JavaScript PAC script's `FindProxyForURL(url, host)` function,
/// returning the raw PAC directive string (e.g. `"PROXY 127.0.0.1:8080; DIRECT"`).
pub fn eval_pac_directive(script: &str, url: &str, host: &str) -> Option<String> {
    eval_pac_inner(script, url, host, None)
}

/// Evaluate a PAC script with deterministic scoped DNS overrides (offline-safe for tests).
pub fn eval_pac_directive_with_dns(
    script: &str,
    url: &str,
    host: &str,
    dns_overrides: HashMap<String, Option<String>>,
) -> Option<String> {
    eval_pac_inner(script, url, host, Some(dns_overrides))
}

fn eval_pac_inner(
    script: &str,
    url: &str,
    host: &str,
    explicit_dns: Option<HashMap<String, Option<String>>>,
) -> Option<String> {
    if script.trim().is_empty() {
        return None;
    }

    let script_hash = hash_script(script);
    let script_len = script.len();
    let cacheable = explicit_dns.is_none()
        && !has_active_dns_overrides()
        && !script_uses_time_functions(script);

    if cacheable {
        let now = Instant::now();
        let key = (script_hash, script_len, url.to_string(), host.to_string());
        if let Ok(guard) = result_cache().lock() {
            if let Some(entry) = guard.get(&key) {
                if entry.expires_at > now {
                    return entry.result.clone();
                }
            }
        }
    }

    let dns_overrides = explicit_dns.or_else(current_scoped_dns_overrides);
    let outcome = {
        let mut client = match worker_client().lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        client.eval(script, script_hash, url, host, dns_overrides)
    };

    match outcome {
        EvalOutcome::Ok(result) => {
            if cacheable {
                let now = Instant::now();
                let key = (script_hash, script_len, url.to_string(), host.to_string());
                if let Ok(mut guard) = result_cache().lock() {
                    if guard.len() >= PAC_RESULT_CACHE_MAX_ENTRIES {
                        guard.retain(|_, v| v.expires_at > now);
                        if guard.len() >= PAC_RESULT_CACHE_MAX_ENTRIES {
                            guard.clear();
                        }
                    }
                    guard.insert(
                        key,
                        PacCacheEntry {
                            result: result.clone(),
                            expires_at: now + PAC_RESULT_CACHE_TTL,
                        },
                    );
                }
            }
            result
        }
        EvalOutcome::Error => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pac_worker_reuses_vm_across_distinct_urls_and_recovers_after_loop_error() {
        let good_script = r#"
            var callCount = 0;
            function FindProxyForURL(url, host) {
                callCount += 1;
                if (host === "direct.example.com") return "DIRECT";
                return "PROXY 127.0.0.1:8080";
            }
        "#;
        let bad_loop = r#"
            function FindProxyForURL(url, host) {
                while (true) {}
            }
        "#;

        assert_eq!(
            eval_pac_directive(good_script, "https://a.example.com/1", "a.example.com").as_deref(),
            Some("PROXY 127.0.0.1:8080")
        );
        assert_eq!(
            eval_pac_directive(good_script, "https://direct.example.com/2", "direct.example.com")
                .as_deref(),
            Some("DIRECT")
        );
        // Infinite loop must terminate via PAC_LOOP_LIMIT and reset VM cleanly.
        assert_eq!(
            eval_pac_directive(bad_loop, "https://loop.example.com/", "loop.example.com"),
            None
        );
        // Subsequent valid evaluation must still succeed.
        assert_eq!(
            eval_pac_directive(good_script, "https://b.example.com/3", "b.example.com").as_deref(),
            Some("PROXY 127.0.0.1:8080")
        );
    }

    #[test]
    fn pac_result_cache_bypasses_time_functions_and_dns_overrides() {
        let normal_script = r#"
            function FindProxyForURL(url, host) {
                return "PROXY 127.0.0.1:8080";
            }
        "#;
        let normal_url = "https://cache-check.example.com/item";
        let normal_host = "cache-check.example.com";
        assert_eq!(
            eval_pac_directive(normal_script, normal_url, normal_host).as_deref(),
            Some("PROXY 127.0.0.1:8080")
        );
        let normal_key = (
            hash_script(normal_script),
            normal_script.len(),
            normal_url.to_string(),
            normal_host.to_string(),
        );
        assert!(
            result_cache().lock().unwrap().contains_key(&normal_key),
            "deterministic PAC evaluation should populate result cache"
        );

        let time_script = r#"
            function FindProxyForURL(url, host) {
                if (timeRange(0, 23)) return "PROXY 127.0.0.1:8001";
                return "DIRECT";
            }
        "#;
        let time_url = "https://time-bypass-check.example.com/";
        let time_host = "time-bypass-check.example.com";
        assert_eq!(
            eval_pac_directive(time_script, time_url, time_host).as_deref(),
            Some("PROXY 127.0.0.1:8001")
        );
        let time_key = (
            hash_script(time_script),
            time_script.len(),
            time_url.to_string(),
            time_host.to_string(),
        );
        assert!(
            !result_cache().lock().unwrap().contains_key(&time_key),
            "timeRange PAC script must bypass result cache"
        );

        let dns_script = r#"
            function FindProxyForURL(url, host) {
                return dnsResolve(host) === "10.0.0.1" ? "DIRECT" : "PROXY 1.2.3.4:8080";
            }
        "#;
        let mut d1 = HashMap::new();
        d1.insert("svc.internal".into(), Some("10.0.0.1".into()));
        let mut d2 = HashMap::new();
        d2.insert("svc.internal".into(), Some("203.0.113.9".into()));

        assert_eq!(
            eval_pac_directive_with_dns(dns_script, "http://svc.internal/", "svc.internal", d1)
                .as_deref(),
            Some("DIRECT")
        );
        assert_eq!(
            eval_pac_directive_with_dns(dns_script, "http://svc.internal/", "svc.internal", d2)
                .as_deref(),
            Some("PROXY 1.2.3.4:8080")
        );
    }
}
