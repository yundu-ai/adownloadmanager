use crate::common;
use adm_ipc::{
    Envelope, MessageBody, SiteRule, SubtitleProtocolKind, SubtitleSourceKind, SubtitleTrackDto,
    SubtitlesDetectedPayload,
};
use futures_util::StreamExt;
use std::time::Duration;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;

#[tokio::test]
async fn seeds_youtube_and_bilibili_subtitle_site_rules_and_hot_pushes_updates() {
    let dir = common::temp_test_dir("creator_t02_rules");
    let token = "tok-t02";
    let (ws_addr, _mgr, _store) = common::spawn_test_daemon(dir, token).await;
    let mut ext_ws = common::connect_ws(ws_addr, token).await;
    let mut gui_ws = common::connect_ws(ws_addr, token).await;

    let hello = common::send_req(
        &mut ext_ws,
        1,
        MessageBody::Hello {
            client_version: "0.2.0".into(),
            browser: "chrome".into(),
            auth_token: Some(token.into()),
        },
    )
    .await;
    let MessageBody::Welcome {
        site_rules,
        subtitle_preferences,
        ..
    } = hello.body
    else {
        panic!("expected Welcome");
    };
    assert!(site_rules.iter().any(|r| {
        r.id == "youtube_subtitles" && r.subtitle_protocol == SubtitleProtocolKind::YoutubeTimedtext
    }));
    assert!(site_rules.iter().any(|r| {
        r.id == "bilibili_subtitles" && r.subtitle_protocol == SubtitleProtocolKind::BilibiliBcc
    }));
    assert!(subtitle_preferences
        .preferred_translate_languages
        .contains(&"zh-Hans".to_string()));

    let updated_rules = vec![SiteRule {
        id: "youtube_subtitles_v2".into(),
        name: "YouTube v2".into(),
        host_patterns: vec!["*.youtube.com".into()],
        title_selector: Some("h1".into()),
        response_url_patterns: vec![],
        media_json_paths: vec![],
        media_regexes: vec![],
        subtitle_url_patterns: vec!["/youtubei/v2/player".into()],
        subtitle_json_paths: vec!["captions.playerCaptionsTracklistRenderer".into()],
        subtitle_regexes: vec![],
        subtitle_protocol: SubtitleProtocolKind::YoutubeTimedtext,
        enabled: true,
    }];
    let imp = common::send_req(
        &mut gui_ws,
        2,
        MessageBody::ImportSiteRulesJson {
            json: serde_json::to_string(&updated_rules).unwrap(),
        },
    )
    .await;
    assert!(matches!(imp.body, MessageBody::SiteRulesList { .. }));

    let pushed_rules = timeout(Duration::from_secs(5), async {
        while let Some(Ok(Message::Text(txt))) = ext_ws.next().await {
            let env: Envelope = serde_json::from_str(&txt).unwrap();
            if let MessageBody::ConfigUpdated { site_rules, .. } = env.body {
                return site_rules;
            }
        }
        panic!("closed before ConfigUpdated");
    })
    .await
    .unwrap();
    assert_eq!(pushed_rules, updated_rules);

    let ack = common::send_req(
        &mut ext_ws,
        3,
        MessageBody::SubtitlesDetected(SubtitlesDetectedPayload {
            tab_id: 7,
            page_url: "https://www.youtube.com/watch?v=abc".into(),
            page_title: Some("Demo".into()),
            tracks: vec![SubtitleTrackDto {
                id: "yt_en".into(),
                url: "https://www.youtube.com/api/timedtext?v=abc&lang=en".into(),
                language: "en".into(),
                label: "English".into(),
                source_kind: SubtitleSourceKind::Manual,
                protocol: SubtitleProtocolKind::YoutubeTimedtext,
                ..Default::default()
            }],
        }),
    )
    .await;
    assert!(matches!(ack.body, MessageBody::Ack { ok: true, .. }));
}
