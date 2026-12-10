mod common;

use adm_ipc::{BatchDownloadItem, Envelope, MessageBody, MAIN_QUEUE_ID};
use common::{
    connect_ws, make_payload, send_req, spawn_mock_range_server, spawn_test_daemon, temp_test_dir,
    wait_for_tasks_completed,
};
use futures_util::StreamExt;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::time::{timeout, Duration};
use tokio_tungstenite::tungstenite::Message;

#[tokio::test]
async fn batch_download_files_enqueues_into_target_queue_and_hot_pushes_hotkey() {
    let dir = temp_test_dir("t16_batch");
    let token = "tok_t16_batch";
    let (addr, _mgr, _store) = spawn_test_daemon(dir.clone(), token).await;
    let payload = Arc::new(make_payload(161, 16 * 1024));
    let url = spawn_mock_range_server(payload.clone(), 0, 0).await;

    let mut ext_ws = connect_ws(addr, token).await;
    let mut gui_ws = connect_ws(addr, token).await;

    // 1. Hello returns default force_capture_hotkey ("Alt+Shift").
    let hello = send_req(
        &mut ext_ws,
        1,
        MessageBody::Hello {
            client_version: "0.2.0".into(),
            browser: "firefox".into(),
            auth_token: Some(token.into()),
        },
    )
    .await;
    let MessageBody::Welcome {
        force_capture_hotkey,
        ..
    } = hello.body
    else {
        panic!("expected Welcome");
    };
    assert_eq!(force_capture_hotkey, "Alt+Shift");

    // 2. Updating force_capture_hotkey pushes ConfigUpdated immediately to extension.
    let snap = send_req(&mut gui_ws, 2, MessageBody::GetSettings).await;
    let MessageBody::SettingsSnapshot { mut settings, .. } = snap.body else {
        panic!("expected SettingsSnapshot");
    };
    settings.force_capture_hotkey = "Ctrl+Shift".into();
    let _ = send_req(&mut gui_ws, 3, MessageBody::UpdateSettings { settings }).await;

    let pushed_hotkey = timeout(Duration::from_secs(5), async {
        while let Some(Ok(Message::Text(txt))) = ext_ws.next().await {
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            if let MessageBody::ConfigUpdated {
                force_capture_hotkey,
                ..
            } = env.body
            {
                return force_capture_hotkey;
            }
        }
        panic!("WS closed before ConfigUpdated");
    })
    .await
    .expect("timed out waiting for ConfigUpdated");
    assert_eq!(pushed_hotkey, "Ctrl+Shift");

    // 3. BatchDownloadFiles submits multiple captured links into Main Queue and completes all of them.
    let batch = send_req(
        &mut ext_ws,
        4,
        MessageBody::BatchDownloadFiles {
            items: vec![
                BatchDownloadItem {
                    url: url.clone(),
                    filename: Some("batch_1.zip".into()),
                    referer: Some("https://gallery.example/page".into()),
                    cookies: None,
                    user_agent: None,
                    username: None,
                    password: None,
                    description: None,
                    headers: HashMap::new(),
                },
                BatchDownloadItem {
                    url: url.clone(),
                    filename: Some("batch_2.pdf".into()),
                    referer: Some("https://gallery.example/page".into()),
                    cookies: None,
                    user_agent: None,
                    username: None,
                    password: None,
                    description: None,
                    headers: HashMap::new(),
                },
                BatchDownloadItem {
                    url,
                    filename: Some("batch_3.zip".into()),
                    referer: None,
                    cookies: None,
                    user_agent: None,
                    username: None,
                    password: None,
                    description: None,
                    headers: HashMap::new(),
                },
            ],
            queue_id: Some(MAIN_QUEUE_ID.into()),
            category: None,
        },
    )
    .await;
    let MessageBody::BatchDownloadResult {
        accepted_count,
        task_ids,
    } = batch.body
    else {
        panic!("expected BatchDownloadResult, got {:?}", batch.body);
    };
    assert_eq!(accepted_count, 3);
    assert_eq!(task_ids.len(), 3);

    wait_for_tasks_completed(&mut ext_ws, &task_ids, Duration::from_secs(10)).await;
    assert_eq!(
        std::fs::read(dir.join("Compressed").join("batch_1.zip")).unwrap(),
        *payload
    );
    assert_eq!(
        std::fs::read(dir.join("Documents").join("batch_2.pdf")).unwrap(),
        *payload
    );
    assert_eq!(
        std::fs::read(dir.join("Compressed").join("batch_3.zip")).unwrap(),
        *payload
    );

    let _ = std::fs::remove_dir_all(&dir);
}
