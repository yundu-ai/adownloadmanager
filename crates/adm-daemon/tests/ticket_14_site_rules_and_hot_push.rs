mod common;

use adm_ipc::{Envelope, MessageBody, SiteRule};
use common::{connect_ws, send_req, spawn_test_daemon, temp_test_dir};
use futures_util::StreamExt;
use tokio::time::{timeout, Duration};
use tokio_tungstenite::tungstenite::Message;

#[tokio::test]
async fn site_rules_import_persists_and_hot_pushes_config_updated_to_extensions() {
    let dir = temp_test_dir("t14_site_rules");
    let token = "tok_t14_rules";
    let (addr, _mgr, _store) = spawn_test_daemon(dir.clone(), token).await;

    let mut ext_ws = connect_ws(addr, token).await;
    let mut gui_ws = connect_ws(addr, token).await;

    // 1. Extension Hello receives initial site_rules in Welcome.
    let hello = send_req(
        &mut ext_ws,
        1,
        MessageBody::Hello {
            client_version: "0.2.0".into(),
            browser: "chrome".into(),
            auth_token: Some(token.into()),
        },
    )
    .await;
    let MessageBody::Welcome { site_rules, .. } = hello.body else {
        panic!("expected Welcome");
    };
    assert!(!site_rules.is_empty(), "default site_rules must be seeded");

    // 2. GUI imports updated declarative JSON Site Rules -> daemon persists and broadcasts ConfigUpdated.
    let custom_rules = vec![SiteRule {
        id: "demo_video_site".into(),
        name: "Demo Video Site".into(),
        host_patterns: vec!["*.video.example.com".into(), "video.example.com".into()],
        title_selector: Some("h1.player-title".into()),
        response_url_patterns: vec!["/api/player/config".into()],
        media_json_paths: vec!["result.streams.*.hls_url".into()],
        media_regexes: vec![],
        subtitle_url_patterns: vec![],
        subtitle_json_paths: vec![],
        subtitle_regexes: vec![],
        subtitle_protocol: adm_ipc::SubtitleProtocolKind::Generic,
        enabled: true,
    }];
    let json = serde_json::to_string(&custom_rules).unwrap();
    let imp = send_req(&mut gui_ws, 2, MessageBody::ImportSiteRulesJson { json }).await;
    let MessageBody::SiteRulesList { version, rules } = imp.body else {
        panic!("expected SiteRulesList, got {:?}", imp.body);
    };
    assert!(version >= 2);
    assert_eq!(rules, custom_rules);

    // Extension immediately receives ConfigUpdated with the new Site Rules.
    let pushed = timeout(Duration::from_secs(5), async {
        while let Some(Ok(Message::Text(txt))) = ext_ws.next().await {
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            if let MessageBody::ConfigUpdated { site_rules, .. } = env.body {
                return site_rules;
            }
        }
        panic!("WS closed before ConfigUpdated");
    })
    .await
    .expect("timed out waiting for ConfigUpdated");
    assert_eq!(pushed, custom_rules);

    // 3. Updating capture_extensions / excluded_domains in settings also pushes ConfigUpdated immediately.
    let snap = send_req(&mut gui_ws, 3, MessageBody::GetSettings).await;
    let MessageBody::SettingsSnapshot { mut settings, .. } = snap.body else {
        panic!("expected SettingsSnapshot");
    };
    settings.capture_extensions.push("flac".into());
    settings.excluded_domains.push("*.internal.corp".into());
    let _ = send_req(&mut gui_ws, 4, MessageBody::UpdateSettings { settings }).await;

    let (exts, excl) = timeout(Duration::from_secs(5), async {
        while let Some(Ok(Message::Text(txt))) = ext_ws.next().await {
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            if let MessageBody::ConfigUpdated {
                capture_extensions,
                excluded_domains,
                ..
            } = env.body
            {
                if capture_extensions.iter().any(|e| e == "flac") {
                    return (capture_extensions, excluded_domains);
                }
            }
        }
        panic!("WS closed before settings ConfigUpdated");
    })
    .await
    .expect("timed out waiting for settings ConfigUpdated");
    assert!(exts.iter().any(|e| e == "flac"));
    assert!(excl.iter().any(|d| d == "*.internal.corp"));

    let _ = std::fs::remove_dir_all(&dir);
}
