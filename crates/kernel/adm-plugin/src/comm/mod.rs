#[cfg(test)]
mod tests;

use crate::manifest::matches_host_pattern;
use crate::{PluginError, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

/// Default bounded history size retained by `PluginEventBus`.
pub const DEFAULT_EVENT_HISTORY_CAPACITY: usize = 128;

/// Default maximum synchronous nested dispatch depth before tripping recursion protection.
pub const DEFAULT_MAX_DISPATCH_DEPTH: usize = 8;

/// Descriptor of a plugin-provided service bound to an extension point
/// (e.g. `"url.resolver"`, `"transfer.executor"`, `"subtitle.provider"`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceProvider {
    pub extension_point: String,
    pub plugin_id: String,
    pub priority: i32,
    #[serde(default)]
    pub host_patterns: Vec<String>,
}

/// OSGi-style service registry mapping extension points to prioritized plugin providers,
/// guarded by per-caller extension-point permissions.
#[derive(Debug, Default)]
pub struct ServiceRegistry {
    providers: RwLock<BTreeMap<String, Vec<ServiceProvider>>>,
    caller_permissions: RwLock<BTreeMap<String, BTreeSet<String>>>,
}

impl ServiceRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register or replace a service provider for `(extension_point, plugin_id)`.
    pub fn register(&self, provider: ServiceProvider) -> Result<()> {
        let ep = provider.extension_point.trim();
        let pid = provider.plugin_id.trim();
        if ep.is_empty() || pid.is_empty() {
            return Err(PluginError::Validation(vec![
                "service provider requires non-empty extension_point and plugin_id".to_string(),
            ]));
        }

        let normalized = ServiceProvider {
            extension_point: ep.to_string(),
            plugin_id: pid.to_string(),
            priority: provider.priority,
            host_patterns: provider.host_patterns,
        };

        let mut guard = self
            .providers
            .write()
            .map_err(|_| PluginError::Runtime("service registry lock poisoned".to_string()))?;
        let entries = guard.entry(normalized.extension_point.clone()).or_default();
        entries.retain(|existing| existing.plugin_id != normalized.plugin_id);
        entries.push(normalized);
        entries.sort_by(|a, b| {
            b.priority
                .cmp(&a.priority)
                .then_with(|| a.plugin_id.cmp(&b.plugin_id))
        });
        Ok(())
    }

    /// Unregister a single provider from an extension point.
    pub fn unregister(&self, extension_point: &str, plugin_id: &str) -> bool {
        let Ok(mut guard) = self.providers.write() else {
            return false;
        };
        let Some(entries) = guard.get_mut(extension_point) else {
            return false;
        };
        let before = entries.len();
        entries.retain(|p| p.plugin_id != plugin_id);
        let removed = entries.len() != before;
        if entries.is_empty() {
            guard.remove(extension_point);
        }
        removed
    }

    /// Unregister all services provided by `plugin_id` and revoke its caller permissions.
    pub fn unregister_plugin(&self, plugin_id: &str) -> usize {
        let mut removed_count = 0;
        if let Ok(mut guard) = self.providers.write() {
            let mut empty_keys = Vec::new();
            for (ep, entries) in guard.iter_mut() {
                let before = entries.len();
                entries.retain(|p| p.plugin_id != plugin_id);
                removed_count += before.saturating_sub(entries.len());
                if entries.is_empty() {
                    empty_keys.push(ep.clone());
                }
            }
            for key in empty_keys {
                guard.remove(&key);
            }
        }
        self.revoke_caller_permissions(plugin_id);
        removed_count
    }

    /// Grant `caller_plugin_id` permission to invoke `extension_point` (supports `"*"` wildcard).
    pub fn grant_caller_permission(
        &self,
        caller_plugin_id: impl Into<String>,
        extension_point: impl Into<String>,
    ) {
        if let Ok(mut guard) = self.caller_permissions.write() {
            guard
                .entry(caller_plugin_id.into())
                .or_default()
                .insert(extension_point.into());
        }
    }

    /// Replace all extension-point invocation permissions for `caller_plugin_id`.
    pub fn set_caller_permissions(
        &self,
        caller_plugin_id: impl Into<String>,
        extension_points: impl IntoIterator<Item = String>,
    ) {
        if let Ok(mut guard) = self.caller_permissions.write() {
            guard.insert(
                caller_plugin_id.into(),
                extension_points.into_iter().collect(),
            );
        }
    }

    pub fn revoke_caller_permissions(&self, caller_plugin_id: &str) {
        if let Ok(mut guard) = self.caller_permissions.write() {
            guard.remove(caller_plugin_id);
        }
    }

    pub fn has_caller_permission(&self, caller_plugin_id: &str, extension_point: &str) -> bool {
        let Ok(guard) = self.caller_permissions.read() else {
            return false;
        };
        guard.get(caller_plugin_id).is_some_and(|allowed| {
            allowed.contains("*") || allowed.contains(extension_point)
        })
    }

    /// Query providers for `extension_point`, ordered by descending priority.
    /// If `host` is `Some`, providers with non-empty `host_patterns` are filtered via `matches_host_pattern`.
    pub fn query(&self, extension_point: &str, host: Option<&str>) -> Vec<ServiceProvider> {
        let Ok(guard) = self.providers.read() else {
            return Vec::new();
        };
        let Some(entries) = guard.get(extension_point) else {
            return Vec::new();
        };
        entries
            .iter()
            .filter(|provider| match host {
                None => true,
                Some(h) => {
                    provider.host_patterns.is_empty()
                        || provider
                            .host_patterns
                            .iter()
                            .any(|pat| matches_host_pattern(h, pat))
                }
            })
            .cloned()
            .collect()
    }

    /// Permission-checked query for inter-plugin service calls.
    pub fn query_authorized(
        &self,
        caller_plugin_id: &str,
        extension_point: &str,
        host: Option<&str>,
    ) -> Result<Vec<ServiceProvider>> {
        if !self.has_caller_permission(caller_plugin_id, extension_point) {
            return Err(PluginError::PermissionDenied(format!(
                "plugin '{caller_plugin_id}' is not permitted to invoke extension point '{extension_point}'"
            )));
        }
        Ok(self.query(extension_point, host))
    }

    pub fn list_extension_points(&self) -> Vec<String> {
        self.providers
            .read()
            .map(|guard| guard.keys().cloned().collect())
            .unwrap_or_default()
    }
}

/// Typed event payload exchanged over `PluginEventBus`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginEvent {
    pub topic: String,
    pub source_plugin_id: String,
    pub payload: Value,
    pub timestamp_ms: u64,
}

/// Opaque handle returned when subscribing to `PluginEventBus`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SubscriptionId(pub u64);

pub type EventHandler = Arc<dyn Fn(&PluginEvent) + Send + Sync>;

struct SubscriptionEntry {
    id: SubscriptionId,
    subscriber_plugin_id: String,
    topic_pattern: String,
    handler: EventHandler,
}

thread_local! {
    static EVENT_DISPATCH_DEPTH: Cell<usize> = const { Cell::new(0) };
}

struct DispatchDepthGuard;

impl DispatchDepthGuard {
    fn enter(max_depth: usize, topic: &str) -> Result<Self> {
        let current = EVENT_DISPATCH_DEPTH.with(Cell::get);
        if current >= max_depth {
            return Err(PluginError::Runtime(format!(
                "event bus recursion depth limit ({max_depth}) exceeded on topic '{topic}'"
            )));
        }
        EVENT_DISPATCH_DEPTH.with(|depth| depth.set(current + 1));
        Ok(Self)
    }
}

impl Drop for DispatchDepthGuard {
    fn drop(&mut self) {
        EVENT_DISPATCH_DEPTH.with(|depth| {
            let current = depth.get();
            depth.set(current.saturating_sub(1));
        });
    }
}

/// Match an event topic against a subscription pattern:
/// - `"*"` matches every topic
/// - `"prefix.*"` matches `"prefix"` and `"prefix.anything"`
/// - exact string matches literally
pub fn topic_matches(pattern: &str, topic: &str) -> bool {
    let p = pattern.trim();
    let t = topic.trim();
    if p.is_empty() || t.is_empty() {
        return false;
    }
    if p == "*" {
        return true;
    }
    if let Some(prefix) = p.strip_suffix(".*") {
        return t == prefix || t.starts_with(&format!("{prefix}."));
    }
    p == t
}

/// Controlled inter-plugin typed event bus with topic filtering, bounded ring-buffer history,
/// and synchronous recursion-storm protection.
pub struct PluginEventBus {
    history_capacity: usize,
    max_dispatch_depth: usize,
    next_sub_id: AtomicU64,
    subscriptions: RwLock<Vec<SubscriptionEntry>>,
    history: RwLock<VecDeque<PluginEvent>>,
}

impl Default for PluginEventBus {
    fn default() -> Self {
        Self::new()
    }
}

impl PluginEventBus {
    pub fn new() -> Self {
        Self::with_limits(DEFAULT_EVENT_HISTORY_CAPACITY, DEFAULT_MAX_DISPATCH_DEPTH)
    }

    pub fn with_limits(history_capacity: usize, max_dispatch_depth: usize) -> Self {
        Self {
            history_capacity,
            max_dispatch_depth: max_dispatch_depth.max(1),
            next_sub_id: AtomicU64::new(1),
            subscriptions: RwLock::new(Vec::new()),
            history: RwLock::new(VecDeque::with_capacity(history_capacity)),
        }
    }

    pub fn subscribe(
        &self,
        subscriber_plugin_id: impl Into<String>,
        topic_pattern: impl Into<String>,
        handler: EventHandler,
    ) -> SubscriptionId {
        let id = SubscriptionId(self.next_sub_id.fetch_add(1, Ordering::Relaxed));
        let entry = SubscriptionEntry {
            id,
            subscriber_plugin_id: subscriber_plugin_id.into(),
            topic_pattern: topic_pattern.into(),
            handler,
        };
        if let Ok(mut guard) = self.subscriptions.write() {
            guard.push(entry);
        }
        id
    }

    pub fn unsubscribe(&self, id: SubscriptionId) -> bool {
        let Ok(mut guard) = self.subscriptions.write() else {
            return false;
        };
        let before = guard.len();
        guard.retain(|s| s.id != id);
        guard.len() != before
    }

    pub fn unsubscribe_plugin(&self, plugin_id: &str) -> usize {
        let Ok(mut guard) = self.subscriptions.write() else {
            return 0;
        };
        let before = guard.len();
        guard.retain(|s| s.subscriber_plugin_id != plugin_id);
        before.saturating_sub(guard.len())
    }

    /// Publish an event to all matching subscribers, returning the number of notified subscribers.
    ///
    /// Rejects recursive re-entrant publishes once `max_dispatch_depth` is reached.
    pub fn publish(&self, event: PluginEvent) -> Result<usize> {
        if event.topic.trim().is_empty() {
            return Err(PluginError::Validation(vec![
                "event topic must not be empty".to_string(),
            ]));
        }

        let _depth_guard = DispatchDepthGuard::enter(self.max_dispatch_depth, &event.topic)?;

        if self.history_capacity > 0 {
            if let Ok(mut hist) = self.history.write() {
                while hist.len() >= self.history_capacity {
                    hist.pop_front();
                }
                hist.push_back(event.clone());
            }
        }

        // Snapshot matching handlers before invoking so callbacks may subscribe/publish safely.
        let handlers: Vec<EventHandler> = self
            .subscriptions
            .read()
            .map(|subs| {
                subs.iter()
                    .filter(|s| topic_matches(&s.topic_pattern, &event.topic))
                    .map(|s| Arc::clone(&s.handler))
                    .collect()
            })
            .unwrap_or_default();

        for handler in &handlers {
            handler(&event);
        }

        Ok(handlers.len())
    }

    /// Return recent events from the bounded ring buffer, optionally filtered by topic pattern.
    pub fn history(&self, topic_filter: Option<&str>) -> Vec<PluginEvent> {
        let Ok(guard) = self.history.read() else {
            return Vec::new();
        };
        guard
            .iter()
            .filter(|ev| match topic_filter {
                None => true,
                Some(pattern) => topic_matches(pattern, &ev.topic),
            })
            .cloned()
            .collect()
    }

    pub fn clear_history(&self) {
        if let Ok(mut guard) = self.history.write() {
            guard.clear();
        }
    }

    pub fn subscriber_count(&self) -> usize {
        self.subscriptions.read().map(|g| g.len()).unwrap_or(0)
    }
}
