mod common;

use adm_ipc::{
    expand_batch_pattern, parse_ef2, parse_txt_urls, BatchDownloadItem, MessageBody,
    DEFAULT_MAX_BATCH_ITEMS, MAIN_QUEUE_ID,
};
use common::{
    connect_ws, make_payload, send_req, spawn_mock_range_server, spawn_test_daemon, temp_test_dir,
    wait_for_tasks_completed,
};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::time::Duration;

#[tokio::test]
async fn batch_pattern_submission_and_ef2_txt_export_roundtrip() {
    let dir = temp_test_dir("t18_batch_ef2");
    let token = "tok_t18_batch";
    let (addr, _mgr, _store) = spawn_test_daemon(dir.clone(), token).await;
    let payload = Arc::new(make_payload(181, 12 * 1024));
    let base_url = spawn_mock_range_server(payload.clone(), 0, 0).await;
    let host_prefix = base_url.rsplit_once('/').unwrap().0;

    let mut ws = connect_ws(addr, token).await;

    // 1. Expand Batch Pattern `[01-03]` and submit via BatchDownloadFiles with metadata.
    let urls = expand_batch_pattern(
        &format!("{host_prefix}/pack_[01-03].zip"),
        DEFAULT_MAX_BATCH_ITEMS,
    )
    .unwrap();
    assert_eq!(urls.len(), 3);

    let items: Vec<BatchDownloadItem> = urls
        .iter()
        .enumerate()
        .map(|(i, u)| BatchDownloadItem {
            url: u.clone(),
            filename: Some(format!("pack_{:02}.zip", i + 1)),
            referer: Some("https://gallery.example.com/set/1".into()),
            cookies: Some("auth=tok18".into()),
            user_agent: Some("ADM-Test/1.0".into()),
            username: Some("ef2user".into()),
            password: Some("ef2secret".into()),
            description: Some(format!("Volume {}", i + 1)),
            headers: HashMap::new(),
        })
        .collect();

    let res = send_req(
        &mut ws,
        1,
        MessageBody::BatchDownloadFiles {
            items,
            queue_id: Some(MAIN_QUEUE_ID.into()),
            category: Some("Compressed".into()),
        },
    )
    .await;
    let MessageBody::BatchDownloadResult {
        accepted_count,
        task_ids,
    } = res.body
    else {
        panic!("expected BatchDownloadResult");
    };
    assert_eq!(accepted_count, 3);
    wait_for_tasks_completed(&mut ws, &task_ids, Duration::from_secs(10)).await;

    // 2. Export first 2 selected tasks to IDM `.ef2` format and verify full metadata roundtrip.
    let exp_ef2 = send_req(
        &mut ws,
        2,
        MessageBody::ExportTasks {
            format: "ef2".into(),
            task_ids: vec![task_ids[0].clone(), task_ids[1].clone()],
            queue_id: None,
        },
    )
    .await;
    let MessageBody::ExportedTasks {
        format,
        content,
        count,
    } = exp_ef2.body
    else {
        panic!("expected ExportedTasks");
    };
    assert_eq!(format, "ef2");
    assert_eq!(count, 2);
    let parsed = parse_ef2(&content).unwrap();
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].url, urls[0]);
    assert_eq!(
        parsed[0].referer.as_deref(),
        Some("https://gallery.example.com/set/1")
    );
    assert_eq!(parsed[0].cookies.as_deref(), Some("auth=tok18"));
    assert_eq!(parsed[0].user_agent.as_deref(), Some("ADM-Test/1.0"));
    assert_eq!(parsed[0].username.as_deref(), Some("ef2user"));
    assert_eq!(parsed[0].password.as_deref(), Some("ef2secret"));
    assert_eq!(parsed[0].description.as_deref(), Some("Volume 1"));

    // 3. Export entire Main Queue to `.txt` URL list.
    let exp_txt = send_req(
        &mut ws,
        3,
        MessageBody::ExportTasks {
            format: "txt".into(),
            task_ids: vec![],
            queue_id: Some(MAIN_QUEUE_ID.into()),
        },
    )
    .await;
    let MessageBody::ExportedTasks {
        format: txt_fmt,
        content: txt_content,
        count: txt_count,
    } = exp_txt.body
    else {
        panic!("expected ExportedTasks txt");
    };
    assert_eq!(txt_fmt, "txt");
    assert_eq!(txt_count, 3);
    let txt_parsed = parse_txt_urls(&txt_content);
    assert_eq!(txt_parsed.len(), 3);
    assert_eq!(txt_parsed[2].url, urls[2]);

    let _ = std::fs::remove_dir_all(&dir);
}
