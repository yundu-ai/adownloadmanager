use std::time::Duration;

use adm_ipc::MessageBody;

use crate::ipc_client::*;

#[test]
fn exponential_backoff_grows_and_caps_at_five_seconds() {
    assert_eq!(reconnect_backoff_delay(0), Duration::from_millis(250));
    assert_eq!(reconnect_backoff_delay(1), Duration::from_millis(500));
    assert_eq!(reconnect_backoff_delay(2), Duration::from_millis(1000));
    assert_eq!(reconnect_backoff_delay(3), Duration::from_millis(2000));
    assert_eq!(reconnect_backoff_delay(4), Duration::from_millis(4000));
    assert_eq!(reconnect_backoff_delay(5), Duration::from_millis(5000));
    assert_eq!(reconnect_backoff_delay(20), Duration::from_millis(5000));
}

#[test]
fn hydration_plan_includes_all_required_snapshots() {
    let reqs = hydration_requests();
    assert!(reqs.iter().any(|m| matches!(m, MessageBody::ListTasks)));
    assert!(reqs.iter().any(|m| matches!(m, MessageBody::ListQueues)));
    assert!(
        reqs.iter()
            .any(|m| matches!(m, MessageBody::ListCategories))
    );
    assert!(reqs.iter().any(|m| matches!(m, MessageBody::GetSettings)));
    assert!(reqs.iter().any(|m| matches!(m, MessageBody::ListSiteRules)));
    assert!(reqs.iter().any(|m| matches!(m, MessageBody::ListPlugins)));
    assert!(
        reqs.iter()
            .any(|m| matches!(m, MessageBody::GetQuotaStatus))
    );
    assert!(
        reqs.iter()
            .any(|m| matches!(m, MessageBody::ListGrabberProjects))
    );
    assert!(
        reqs.iter()
            .any(|m| matches!(m, MessageBody::ListGrabberTemplates))
    );
    assert!(
        reqs.iter()
            .any(|m| matches!(m, MessageBody::ListPendingOffers))
    );
    assert!(
        reqs.iter()
            .any(|m| matches!(m, MessageBody::GetDiagnostics))
    );
}

#[tokio::test]
async fn immediate_drop_without_server_message_backs_off_instead_of_looping_at_250ms() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let accepts = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let accepts_srv = accepts.clone();
    let srv = tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            accepts_srv.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let _ = tokio_tungstenite::accept_async(stream).await;
            // Immediately drop ws_stream without sending any envelope.
        }
    });

    let (client, _rx) = AdmWsClient::start(WsClientConfig::with_token(port, "test-tok"));
    // Over ~950ms: attempt 0 (0ms) -> 250ms (attempt 1) -> +500ms = 750ms (attempt 2) -> +1000ms (>950ms).
    // With the old bug (attempt reset on handshake), 950ms would see 4-5 connections; with backoff, at most 3.
    tokio::time::sleep(Duration::from_millis(950)).await;
    client.shutdown();
    srv.abort();
    let count = accepts.load(std::sync::atomic::Ordering::SeqCst);
    assert!(
        (2..=3).contains(&count),
        "expected exponential backoff (2-3 attempts in 950ms), got {count}"
    );
}
