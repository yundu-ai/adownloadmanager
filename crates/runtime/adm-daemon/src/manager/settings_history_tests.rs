use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use adm_ipc::{MessageBody, REDACTED_SECRET};
use adm_platform::FakeOsPlatform;
use adm_store::{AppSettings, TaskStore};

use super::super::DownloadManager;
use super::{merge_download_history, seed_download_history};

fn manager() -> (DownloadManager, PathBuf, TaskStore) {
    let dir = std::env::temp_dir().join(format!(
        "adm_settings_history_test_{}_{}",
        std::process::id(),
        uuid::Uuid::new_v4()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let store = TaskStore::open_in_memory().unwrap();
    let mgr = DownloadManager::with_platform(
        dir.clone(),
        "test-token".into(),
        0,
        store.clone(),
        Arc::new(FakeOsPlatform::new()),
    )
    .unwrap();
    (mgr, dir, store)
}

#[test]
fn seeding_only_populates_an_empty_history() {
    let mut settings = AppSettings {
        download_dir: "D:\\Downloads\\Current".into(),
        ..AppSettings::default()
    };
    seed_download_history(&mut settings);
    assert_eq!(
        settings.download_dir_history,
        vec!["D:\\Downloads\\Current"]
    );

    settings.download_dir_history = vec!["E:\\Kept".into()];
    seed_download_history(&mut settings);
    assert_eq!(settings.download_dir_history, vec!["E:\\Kept"]);
}

#[test]
fn merging_keeps_order_and_records_a_changed_current_directory() {
    let prev = AppSettings {
        download_dir: "D:\\Downloads\\Current".into(),
        download_dir_history: vec!["E:\\Picked\\Latest".into(), "D:\\Downloads\\Current".into()],
        ..AppSettings::default()
    };
    let mut unchanged = prev.clone();
    merge_download_history(&prev, &mut unchanged);
    assert_eq!(unchanged.download_dir_history, prev.download_dir_history);

    let mut changed = prev.clone();
    changed.download_dir = "F:\\New".into();
    changed.download_dir_history = vec!["client stale value".into()];
    merge_download_history(&prev, &mut changed);
    assert_eq!(
        changed.download_dir_history,
        vec!["F:\\New", "E:\\Picked\\Latest", "D:\\Downloads\\Current"]
    );
}

#[test]
fn remembering_persists_broadcasts_and_deduplicates_without_extra_events() {
    let (mgr, dir, store) = manager();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let dir_text = dir.display().to_string();
        let mut events = mgr.subscribe_events();
        assert_eq!(
            mgr.settings().await.download_dir_history,
            vec![dir_text.clone()]
        );
        assert_eq!(
            store.load_settings().unwrap().download_dir_history,
            vec![dir_text.clone()]
        );

        mgr.remember_download_dir("D:\\Media\\History").await;
        assert_eq!(
            mgr.settings().await.download_dir_history,
            vec!["D:\\Media\\History", dir_text.as_str()]
        );
        assert_eq!(
            store.load_settings().unwrap().download_dir_history,
            vec!["D:\\Media\\History", dir_text.as_str()]
        );
        let event = tokio::time::timeout(Duration::from_secs(1), events.recv())
            .await
            .unwrap()
            .unwrap();
        match event.body {
            MessageBody::SettingsUpdated { settings, .. } => assert_eq!(
                settings.download_dir_history,
                vec!["D:\\Media\\History", dir_text.as_str()]
            ),
            other => panic!("expected settings update, got {other:?}"),
        }

        mgr.remember_download_dir("D:\\Media\\History").await;
        assert!(
            tokio::time::timeout(Duration::from_millis(50), events.recv())
                .await
                .is_err()
        );
    });
}

#[test]
fn apply_settings_does_not_drop_server_owned_history() {
    let (mgr, _dir, _store) = manager();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        mgr.remember_download_dir("D:\\Media\\History").await;
        let mut next = mgr.settings().await;
        next.download_dir_history.clear();
        next.download_dir = "F:\\New".into();
        mgr.apply_settings(next).await.unwrap();

        let history = mgr.settings().await.download_dir_history;
        assert_eq!(history.first().map(String::as_str), Some("F:\\New"));
        assert!(history.contains(&"D:\\Media\\History".to_string()));
        assert!(history.contains(&mgr.settings().await.download_dir));

        let mut redacted = mgr.settings().await;
        redacted.proxy_password = REDACTED_SECRET.into();
        redacted.download_dir_history = vec![];
        mgr.apply_settings(redacted).await.unwrap();
        assert_eq!(mgr.settings().await.download_dir_history, history);
    });
}
