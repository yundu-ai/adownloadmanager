use super::*;
use serde_json::json;
use std::sync::Mutex;

#[test]
fn service_registry_registers_orders_filters_and_enforces_permissions() {
    let registry = ServiceRegistry::new();

    registry
        .register(ServiceProvider {
            extension_point: "url.resolver".to_string(),
            plugin_id: "community.low".to_string(),
            priority: 10,
            host_patterns: vec!["*.bilibili.com".to_string()],
        })
        .unwrap();
    registry
        .register(ServiceProvider {
            extension_point: "url.resolver".to_string(),
            plugin_id: "community.high".to_string(),
            priority: 50,
            host_patterns: vec!["www.bilibili.com".to_string()],
        })
        .unwrap();
    registry
        .register(ServiceProvider {
            extension_point: "url.resolver".to_string(),
            plugin_id: "community.global".to_string(),
            priority: 20,
            host_patterns: vec![],
        })
        .unwrap();

    let all = registry.query("url.resolver", None);
    let ids: Vec<&str> = all.iter().map(|p| p.plugin_id.as_str()).collect();
    assert_eq!(ids, vec!["community.high", "community.global", "community.low"]);

    let sub_match = registry.query("url.resolver", Some("m.bilibili.com"));
    let sub_ids: Vec<&str> = sub_match.iter().map(|p| p.plugin_id.as_str()).collect();
    assert_eq!(sub_ids, vec!["community.global", "community.low"]);

    // Unauthorized caller is denied.
    let err = registry
        .query_authorized("community.caller", "url.resolver", Some("www.bilibili.com"))
        .unwrap_err();
    assert!(matches!(err, PluginError::PermissionDenied(_)));

    // After granting permission, caller receives prioritized providers.
    registry.grant_caller_permission("community.caller", "url.resolver");
    let authorized = registry
        .query_authorized("community.caller", "url.resolver", Some("www.bilibili.com"))
        .unwrap();
    assert_eq!(authorized.len(), 3);
    assert_eq!(authorized[0].plugin_id, "community.high");

    // Unregistering a plugin removes all its services.
    assert_eq!(registry.unregister_plugin("community.high"), 1);
    assert_eq!(registry.query("url.resolver", None).len(), 2);
}

#[test]
fn event_bus_filters_topics_and_maintains_bounded_ring_buffer() {
    let bus = PluginEventBus::with_limits(3, DEFAULT_MAX_DISPATCH_DEPTH);
    let received_download = Arc::new(Mutex::new(Vec::<String>::new()));
    let received_all = Arc::new(Mutex::new(Vec::<String>::new()));

    let dl_sink = Arc::clone(&received_download);
    let sub_dl = bus.subscribe(
        "community.listener",
        "download.*",
        Arc::new(move |ev| {
            dl_sink.lock().unwrap().push(ev.topic.clone());
        }),
    );

    let all_sink = Arc::clone(&received_all);
    let _sub_all = bus.subscribe(
        "community.audit",
        "*",
        Arc::new(move |ev| {
            all_sink.lock().unwrap().push(ev.topic.clone());
        }),
    );

    for (idx, topic) in [
        "download.started",
        "subtitle.ready",
        "download.completed",
        "transfer.failed",
    ]
    .into_iter()
    .enumerate()
    {
        bus.publish(PluginEvent {
            topic: topic.to_string(),
            source_plugin_id: "adm.core".to_string(),
            payload: json!({ "seq": idx }),
            timestamp_ms: 1000 + idx as u64,
        })
        .unwrap();
    }

    assert_eq!(
        *received_download.lock().unwrap(),
        vec!["download.started".to_string(), "download.completed".to_string()]
    );
    assert_eq!(received_all.lock().unwrap().len(), 4);

    // Bounded history keeps only the latest 3 events.
    let hist = bus.history(None);
    let hist_topics: Vec<&str> = hist.iter().map(|e| e.topic.as_str()).collect();
    assert_eq!(
        hist_topics,
        vec!["subtitle.ready", "download.completed", "transfer.failed"]
    );

    let filtered_hist = bus.history(Some("download.*"));
    assert_eq!(filtered_hist.len(), 1);
    assert_eq!(filtered_hist[0].topic, "download.completed");

    assert!(bus.unsubscribe(sub_dl));
    assert_eq!(bus.subscriber_count(), 1);
}

#[test]
fn event_bus_stops_recursive_publish_storms() {
    let bus = Arc::new(PluginEventBus::with_limits(16, 3));
    let storm_errors = Arc::new(Mutex::new(0usize));

    let bus_ref = Arc::clone(&bus);
    let err_counter = Arc::clone(&storm_errors);
    bus.subscribe(
        "community.looper",
        "ping",
        Arc::new(move |ev| {
            let res = bus_ref.publish(PluginEvent {
                topic: "ping".to_string(),
                source_plugin_id: "community.looper".to_string(),
                payload: ev.payload.clone(),
                timestamp_ms: ev.timestamp_ms + 1,
            });
            if matches!(res, Err(PluginError::Runtime(ref msg)) if msg.contains("recursion depth limit"))
            {
                *err_counter.lock().unwrap() += 1;
            }
        }),
    );

    bus.publish(PluginEvent {
        topic: "ping".to_string(),
        source_plugin_id: "adm.core".to_string(),
        payload: json!({}),
        timestamp_ms: 1,
    })
    .unwrap();

    // Depth 0 -> 1 -> 2 succeed (3 events stored); depth 3 is rejected.
    assert_eq!(*storm_errors.lock().unwrap(), 1);
    assert_eq!(bus.history(Some("ping")).len(), 3);

    // Depth counter resets cleanly after the storm unwinds.
    bus.unsubscribe_plugin("community.looper");
    bus.publish(PluginEvent {
        topic: "ping".to_string(),
        source_plugin_id: "adm.core".to_string(),
        payload: json!({"after": true}),
        timestamp_ms: 99,
    })
    .unwrap();
    assert_eq!(bus.history(Some("ping")).len(), 4);
}
