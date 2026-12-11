mod common;

use adm_daemon::{run_ws_server_on_listener, DownloadManager};
use adm_ipc::{Envelope, MessageBody};
use adm_platform::FakeOsPlatform;
use adm_store::TaskStore;
use common::{connect_ws, send_req, temp_test_dir};
use futures_util::StreamExt;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::time::{timeout, Duration};
use tokio_tungstenite::tungstenite::Message;

async fn spawn_file_backed_daemon(
    download_dir: PathBuf,
    db_path: PathBuf,
    token: &str,
) -> (SocketAddr, DownloadManager) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let platform = Arc::new(FakeOsPlatform::new());
    let store = TaskStore::open(&db_path).unwrap();
    let mgr = DownloadManager::with_platform(
        download_dir,
        token.to_string(),
        addr.port(),
        store,
        platform,
    )
    .unwrap();
    let server_mgr = mgr.clone();
    tokio::spawn(async move {
        let _ = run_ws_server_on_listener(listener, server_mgr).await;
    });
    (addr, mgr)
}

#[tokio::test]
async fn exclude_media_panel_domain_persists_to_sqlite_and_hot_pushes_config_updated() {
    let dir = temp_test_dir("t11_panel_exclude");
    let db_path = dir.join("adm.db");
    let token = "tok_t11_panel_exclude";
    let (addr, _mgr) = spawn_file_backed_daemon(dir.clone(), db_path.clone(), token).await;

    let mut ext_ws = connect_ws(addr, token).await;
    let mut observer_ws = connect_ws(addr, token).await;

    // 1. Reject blank domain cleanly.
    let err_reply = send_req(
        &mut ext_ws,
        1,
        MessageBody::ExcludeMediaPanelDomain {
            domain: "   ".into(),
        },
    )
    .await;
    assert!(
        matches!(err_reply.body, MessageBody::Error { .. }),
        "expected Error for blank domain, got {:?}",
        err_reply.body
    );

    // 2. Permanent exclusion normalizes domain, persists to SQLite, and hot-pushes ConfigUpdated.
    let ack = send_req(
        &mut ext_ws,
        2,
        MessageBody::ExcludeMediaPanelDomain {
            domain: "  Ads.Video.Example.COM  ".into(),
        },
    )
    .await;
    assert!(
        matches!(ack.body, MessageBody::Ack { ok: true, .. }),
        "expected Ack ok=true, got {:?}",
        ack.body
    );

    let pushed_excluded = timeout(Duration::from_secs(5), async {
        while let Some(Ok(Message::Text(txt))) = observer_ws.next().await {
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            if let MessageBody::ConfigUpdated { media_panel, .. } = env.body {
                return media_panel.excluded_domains;
            }
        }
        panic!("WS closed before ConfigUpdated");
    })
    .await
    .expect("timed out waiting for ConfigUpdated");

    assert_eq!(pushed_excluded, vec!["ads.video.example.com".to_string()]);

    // 3. Re-excluding the same domain (different case) is idempotent without duplicates.
    let ack_dup = send_req(
        &mut ext_ws,
        3,
        MessageBody::ExcludeMediaPanelDomain {
            domain: "ads.video.example.com".into(),
        },
    )
    .await;
    assert!(matches!(ack_dup.body, MessageBody::Ack { ok: true, .. }));

    // 4. Verify live GetSettings snapshot and reopened SQLite persistence.
    let snap = send_req(&mut ext_ws, 4, MessageBody::GetSettings).await;
    let MessageBody::SettingsSnapshot { settings, .. } = snap.body else {
        panic!("expected SettingsSnapshot");
    };
    assert_eq!(
        settings.media_panel.excluded_domains,
        vec!["ads.video.example.com".to_string()]
    );

    let reopened = TaskStore::open(&db_path).unwrap();
    let persisted = reopened.load_settings().expect("settings must be persisted");
    assert_eq!(
        persisted.media_panel.excluded_domains,
        vec!["ads.video.example.com".to_string()]
    );

    let _ = std::fs::remove_dir_all(&dir);
}
