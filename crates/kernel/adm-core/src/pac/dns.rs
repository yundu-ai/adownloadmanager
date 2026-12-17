//! DNS resolution for PAC `dnsResolve()` / `isResolvable()` / `myIpAddress()`
//! with an in-memory TTL cache and deterministic test override hooks.

use std::cell::RefCell;
use std::collections::HashMap;
use std::net::{IpAddr, ToSocketAddrs, UdpSocket};
use std::sync::{Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};

const DNS_CACHE_TTL: Duration = Duration::from_secs(60);

struct CacheEntry {
    ip: Option<String>,
    expires_at: Instant,
}

static DNS_CACHE: OnceLock<Mutex<HashMap<String, CacheEntry>>> = OnceLock::new();
static GLOBAL_DNS_OVERRIDES: OnceLock<RwLock<HashMap<String, Option<String>>>> = OnceLock::new();

thread_local! {
    static SCOPED_DNS_OVERRIDES: RefCell<Option<HashMap<String, Option<String>>>> =
        const { RefCell::new(None) };
}

fn cache() -> &'static Mutex<HashMap<String, CacheEntry>> {
    DNS_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn global_overrides() -> &'static RwLock<HashMap<String, Option<String>>> {
    GLOBAL_DNS_OVERRIDES.get_or_init(|| RwLock::new(HashMap::new()))
}

fn normalize_lookup_host(host: &str) -> String {
    host.trim()
        .trim_matches(['[', ']'])
        .trim_end_matches('.')
        .to_ascii_lowercase()
}

/// RAII guard registering deterministic DNS overrides (including cross-thread async tasks)
/// and removing them automatically on drop.
pub struct DnsOverrideGuard {
    hosts: Vec<String>,
}

impl DnsOverrideGuard {
    pub fn register<I, K, V>(entries: I) -> Self
    where
        I: IntoIterator<Item = (K, Option<V>)>,
        K: AsRef<str>,
        V: Into<String>,
    {
        let mut registered = Vec::new();
        if let Ok(mut map) = global_overrides().write() {
            for (k, v) in entries {
                let norm = normalize_lookup_host(k.as_ref());
                if !norm.is_empty() {
                    map.insert(norm.clone(), v.map(Into::into));
                    registered.push(norm);
                }
            }
        }
        Self { hosts: registered }
    }
}

impl Drop for DnsOverrideGuard {
    fn drop(&mut self) {
        if let Ok(mut map) = global_overrides().write() {
            for h in &self.hosts {
                map.remove(h);
            }
        }
    }
}

/// Run `f` with thread-local DNS overrides that bypass live DNS lookups.
pub fn with_scoped_dns_overrides<F, R>(overrides: HashMap<String, Option<String>>, f: F) -> R
where
    F: FnOnce() -> R,
{
    let normalized: HashMap<String, Option<String>> = overrides
        .into_iter()
        .map(|(k, v)| (normalize_lookup_host(&k), v))
        .collect();
    let prev = SCOPED_DNS_OVERRIDES.with(|cell| cell.borrow_mut().replace(normalized));
    let res = f();
    SCOPED_DNS_OVERRIDES.with(|cell| {
        *cell.borrow_mut() = prev;
    });
    res
}

/// Clear the in-memory DNS resolution cache (useful in tests).
pub fn clear_dns_cache() {
    if let Ok(mut c) = cache().lock() {
        c.clear();
    }
}

pub(crate) fn current_scoped_dns_overrides() -> Option<HashMap<String, Option<String>>> {
    SCOPED_DNS_OVERRIDES.with(|cell| cell.borrow().clone())
}

pub(crate) fn has_active_dns_overrides() -> bool {
    let has_scoped = SCOPED_DNS_OVERRIDES.with(|cell| cell.borrow().is_some());
    if has_scoped {
        return true;
    }
    global_overrides()
        .read()
        .map(|map| !map.is_empty())
        .unwrap_or(false)
}

/// Resolve `host` to an IP address string (preferring IPv4) using overrides, TTL cache, or OS DNS.
pub fn dns_resolve(host: &str) -> Option<String> {
    let norm = normalize_lookup_host(host);
    if norm.is_empty() {
        return None;
    }

    // 1. Thread-local scoped override (takes highest precedence).
    let scoped = SCOPED_DNS_OVERRIDES.with(|cell| {
        cell.borrow()
            .as_ref()
            .and_then(|map| map.get(&norm).cloned())
    });
    if let Some(val) = scoped {
        return val;
    }

    // 2. Process-wide test override (works across Tokio worker threads).
    if let Ok(map) = global_overrides().read() {
        if let Some(val) = map.get(&norm) {
            return val.clone();
        }
    }

    // 3. Literal IP addresses resolve directly without OS DNS.
    if let Ok(ip) = norm.parse::<IpAddr>() {
        return Some(ip.to_string());
    }

    // 4. In-memory TTL cache.
    let now = Instant::now();
    if let Ok(guard) = cache().lock() {
        if let Some(entry) = guard.get(&norm) {
            if entry.expires_at > now {
                return entry.ip.clone();
            }
        }
    }

    // 5. Real OS DNS resolution via `ToSocketAddrs` (prefer IPv4, fall back to IPv6).
    let resolved = resolve_via_os(&norm);
    if let Ok(mut guard) = cache().lock() {
        if guard.len() > 2048 {
            guard.retain(|_, v| v.expires_at > now);
        }
        guard.insert(
            norm,
            CacheEntry {
                ip: resolved.clone(),
                expires_at: now + DNS_CACHE_TTL,
            },
        );
    }
    resolved
}

fn resolve_via_os(host: &str) -> Option<String> {
    let addrs = (host, 0).to_socket_addrs().ok()?;
    let mut ipv6_fallback = None;
    for sa in addrs {
        match sa.ip() {
            IpAddr::V4(v4) => return Some(v4.to_string()),
            IpAddr::V6(v6) if ipv6_fallback.is_none() => {
                ipv6_fallback = Some(v6.to_string());
            }
            _ => {}
        }
    }
    ipv6_fallback
}

/// Return the primary local non-loopback IPv4 address via routing-table UDP probe,
/// falling back to `"127.0.0.1"`.
pub fn my_ip_address() -> String {
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        // TEST-NET-1 documentation address: connect() performs a pure local routing lookup
        // without transmitting any network packets.
        if sock.connect("192.0.2.1:80").is_ok() {
            if let Ok(addr) = sock.local_addr() {
                if let IpAddr::V4(v4) = addr.ip() {
                    if !v4.is_loopback() && !v4.is_unspecified() {
                        return v4.to_string();
                    }
                }
            }
        }
    }
    "127.0.0.1".to_string()
}
