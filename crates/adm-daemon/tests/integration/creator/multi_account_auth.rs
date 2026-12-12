use crate::common;
use adm_ipc::{
    AuthStatus, CreatePublishAccountRequest, ExternalToolKindDto, ListDouyinVideosRequest,
    MessageBody, PublishAdapterKind, PublishPlatform, RefreshPublishAccountRequest,
    SetExternalToolPathRequest, StartPublishAccountLoginRequest, UpdatePublishAccountRequest,
};
use adm_platform::tools::{FakeExternalToolRunner, FakeToolResponse};
use std::path::PathBuf;
use std::sync::Arc;

#[tokio::test]
async fn manages_multiple_isolated_accounts_per_platform_with_qr_auth_and_cleanup() {
    let dir = common::temp_test_dir("creator_t06_accounts");
    let portable_data = dir.join("portable_data");
    std::fs::create_dir_all(&portable_data).unwrap();
    let (ws_addr, mgr, _store) = common::spawn_test_daemon(dir.clone(), "tok-t06").await;

    let fake_biliup = dir.join("biliup");
    let fake_bili = dir.join("bili");
    let fake_douyin = dir.join("douyin-open-cli");
    for p in [&fake_biliup, &fake_bili, &fake_douyin] {
        std::fs::write(p, b"bin").unwrap();
    }

    let runner = Arc::new(FakeExternalToolRunner::new());
    runner.add_handler(|inv| {
        let stem = inv.program.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if stem == "biliup" {
            if let Some(pos) = inv.args.iter().position(|a| a == "-u") {
                if let Some(cookie_path) = inv.args.get(pos + 1) {
                    if inv.args.iter().any(|a| a == "login") {
                        let p = PathBuf::from(cookie_path);
                        let _ = std::fs::create_dir_all(p.parent().unwrap());
                        let _ = std::fs::write(&p, r#"{"cookie_info":{"cookies":[]}}"#);
                        return Some(FakeToolResponse::ok("login ok"));
                    }
                    if inv.args.iter().any(|a| a == "renew") {
                        return Some(FakeToolResponse::ok("renewed"));
                    }
                }
            }
            return Some(FakeToolResponse::ok("biliup 1.3.8"));
        }
        if stem == "bili" {
            let home = inv.env.get("HOME").cloned().unwrap_or_default();
            if inv.args.first().map(String::as_str) == Some("login") {
                let cred = PathBuf::from(&home).join(".bilibili-cli").join("credential.json");
                let _ = std::fs::create_dir_all(cred.parent().unwrap());
                let _ = std::fs::write(&cred, r#"{"sessdata":"s"}"#);
                return Some(FakeToolResponse::ok("qr login ok"));
            }
            if inv.args.first().map(String::as_str) == Some("whoami") {
                let is_second = home.contains("acc_");
                let name = if is_second { "B站创作者" } else { "Unknown" };
                return Some(FakeToolResponse::ok(format!(
                    r#"{{"ok":true,"data":{{"uid":123456,"name":"{name}","face":"https://i0.hdslb.com/a.jpg"}}}}"#
                )));
            }
            return Some(FakeToolResponse::ok(r#"{"ok":true,"data":{"logged_in":true}}"#));
        }
        if stem == "douyin-open-cli" {
            if inv.args.contains(&"--begin".to_string()) {
                return Some(FakeToolResponse::ok(
                    r#"{"qr_image_path":"/tmp/dy_qr.png","expires_at":1893456000}"#,
                ));
            }
            if inv.args.contains(&"--complete".to_string()) {
                return Some(FakeToolResponse::ok(
                    r#"{"authenticated":true,"open_id":"dy_open_888"}"#,
                ));
            }
            if inv.args.starts_with(&["auth".into(), "status".into()]) {
                return Some(FakeToolResponse::ok(
                    r#"{"authenticated":true,"open_id":"dy_open_888","nickname":"抖音创作者","expires_at":1893456000}"#,
                ));
            }
            if inv.args.starts_with(&["video".into(), "list".into()]) {
                return Some(FakeToolResponse::ok(
                    r#"{"data":{"list":[{"item_id":"7001","title":"第一条作品"}]}}"#,
                ));
            }
            return Some(FakeToolResponse::ok("douyin-open-cli 1.0.12"));
        }
        Some(FakeToolResponse::ok("ok"))
    });
    mgr.set_tool_runner(runner.clone());
    mgr.set_data_dir(portable_data.clone());
    mgr.set_platform_target_override(Some(("macos".into(), "aarch64".into())));

    let mut ws = common::connect_ws(ws_addr, "tok-t06").await;
    for (seq, tool, path) in [
        (1, ExternalToolKindDto::Biliup, &fake_biliup),
        (2, ExternalToolKindDto::BilibiliCli, &fake_bili),
        (3, ExternalToolKindDto::DouyinOpenCli, &fake_douyin),
    ] {
        let _ = common::send_req(
            &mut ws,
            seq,
            MessageBody::SetExternalToolPath(SetExternalToolPathRequest {
                tool,
                custom_path: path.display().to_string(),
            }),
        )
        .await;
    }

    // 1. Create two Bilibili accounts & two Douyin accounts.
    let c1 = common::send_req(
        &mut ws,
        10,
        MessageBody::CreatePublishAccount(CreatePublishAccountRequest {
            platform: PublishPlatform::Bilibili,
            alias: "B站主号".into(),
            set_default: true,
        }),
    )
    .await;
    let MessageBody::PublishAccountsList { accounts: list1 } = c1.body else {
        panic!("expected PublishAccountsList, got {:?}", c1.body);
    };
    let bili_a = list1[0].clone();
    assert!(bili_a.is_default);

    let c2 = common::send_req(
        &mut ws,
        11,
        MessageBody::CreatePublishAccount(CreatePublishAccountRequest {
            platform: PublishPlatform::Bilibili,
            alias: "B站科技矩阵号".into(),
            set_default: true,
        }),
    )
    .await;
    let MessageBody::PublishAccountsList { accounts: list2 } = c2.body else {
        panic!("expected PublishAccountsList");
    };
    assert_eq!(list2.len(), 2);
    let bili_b = list2.iter().find(|a| a.alias == "B站科技矩阵号").unwrap().clone();
    assert!(bili_b.is_default);
    assert!(!list2.iter().find(|a| a.id == bili_a.id).unwrap().is_default);

    let c3 = common::send_req(
        &mut ws,
        12,
        MessageBody::CreatePublishAccount(CreatePublishAccountRequest {
            platform: PublishPlatform::Douyin,
            alias: "抖音主号".into(),
            set_default: true,
        }),
    )
    .await;
    let MessageBody::PublishAccountsList { accounts: list3 } = c3.body else {
        panic!("expected PublishAccountsList");
    };
    let dy_a = list3.iter().find(|a| a.alias == "抖音主号").unwrap().clone();

    let c4 = common::send_req(
        &mut ws,
        13,
        MessageBody::CreatePublishAccount(CreatePublishAccountRequest {
            platform: PublishPlatform::Douyin,
            alias: "抖音二号".into(),
            set_default: false,
        }),
    )
    .await;
    let MessageBody::PublishAccountsList { accounts: list4 } = c4.body else {
        panic!("expected PublishAccountsList");
    };
    let dy_b = list4.iter().find(|a| a.alias == "抖音二号").unwrap().clone();

    // 2. Authenticate both Bilibili accounts (biliup + bilibili-cli) and both Douyin accounts.
    for (seq, acc_id, adapter) in [
        (20, &bili_a.id, PublishAdapterKind::Biliup),
        (21, &bili_b.id, PublishAdapterKind::Biliup),
        (22, &bili_a.id, PublishAdapterKind::BilibiliCli),
        (23, &bili_b.id, PublishAdapterKind::BilibiliCli),
        (24, &dy_a.id, PublishAdapterKind::DouyinOpenCli),
        (25, &dy_b.id, PublishAdapterKind::DouyinOpenCli),
    ] {
        let ev = common::send_req(
            &mut ws,
            seq,
            MessageBody::StartPublishAccountLogin(StartPublishAccountLoginRequest {
                account_id: acc_id.clone(),
                adapter,
            }),
        )
        .await;
        let MessageBody::PublishAccountAuthUpdate(upd) = ev.body else {
            panic!("expected PublishAccountAuthUpdate, got {:?}", ev.body);
        };
        assert_eq!(upd.state, "authenticated", "adapter={adapter:?}, msg={}", upd.message);
    }

    // Verify strict per-account credential isolation in recorded invocations.
    let invs = runner.recorded_invocations();
    let biliup_paths: Vec<String> = invs
        .iter()
        .filter(|i| i.program.file_stem().and_then(|s| s.to_str()) == Some("biliup"))
        .filter_map(|i| {
            i.args
                .iter()
                .position(|a| a == "-u")
                .and_then(|idx| i.args.get(idx + 1).cloned())
        })
        .collect();
    assert!(biliup_paths.iter().any(|p| p.contains(&bili_a.credential_dir_key)));
    assert!(biliup_paths.iter().any(|p| p.contains(&bili_b.credential_dir_key)));

    let bili_homes: Vec<String> = invs
        .iter()
        .filter(|i| i.program.file_stem().and_then(|s| s.to_str()) == Some("bili"))
        .filter_map(|i| i.env.get("HOME").cloned())
        .collect();
    assert!(bili_homes.iter().any(|h| h.contains(&bili_a.credential_dir_key)));
    assert!(bili_homes.iter().any(|h| h.contains(&bili_b.credential_dir_key)));

    let douyin_dirs: Vec<String> = invs
        .iter()
        .filter(|i| i.program.file_stem().and_then(|s| s.to_str()) == Some("douyin-open-cli"))
        .filter_map(|i| i.env.get("DOUYIN_OPEN_CLI_AUTH_DIR").cloned())
        .collect();
    assert!(douyin_dirs.iter().any(|d| d.contains(&dy_a.credential_dir_key)));
    assert!(douyin_dirs.iter().any(|d| d.contains(&dy_b.credential_dir_key)));

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let acc_dir = portable_data
            .join("publish")
            .join("accounts")
            .join(&bili_a.credential_dir_key);
        let mode = std::fs::metadata(&acc_dir).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700, "credential dir must be owner-only 0700");
    }

    // 3. Refresh status, update alias, and list Douyin published videos.
    let ref_res = common::send_req(
        &mut ws,
        30,
        MessageBody::RefreshPublishAccountStatus(RefreshPublishAccountRequest {
            account_id: dy_a.id.clone(),
        }),
    )
    .await;
    let MessageBody::PublishAccountsList { accounts: after_ref } = ref_res.body else {
        panic!("expected PublishAccountsList");
    };
    let dy_ref = after_ref.iter().find(|a| a.id == dy_a.id).unwrap();
    assert_eq!(dy_ref.douyin_cli_auth_status, AuthStatus::Authenticated);
    assert_eq!(dy_ref.remote_uid.as_deref(), Some("dy_open_888"));

    let vids = common::send_req(
        &mut ws,
        31,
        MessageBody::ListDouyinPublishedVideos(ListDouyinVideosRequest {
            account_id: dy_a.id.clone(),
            count: Some(10),
        }),
    )
    .await;
    let MessageBody::DouyinPublishedVideosResult(vlist) = vids.body else {
        panic!("expected DouyinPublishedVideosResult, got {:?}", vids.body);
    };
    assert_eq!(vlist.items.len(), 1);

    let _ = common::send_req(
        &mut ws,
        32,
        MessageBody::UpdatePublishAccount(UpdatePublishAccountRequest {
            account_id: bili_a.id.clone(),
            alias: Some("B站主号-重命名".into()),
            is_default: Some(true),
        }),
    )
    .await;

    // 4. Delete account cleans up isolated credential directory.
    let bili_b_dir = portable_data
        .join("publish")
        .join("accounts")
        .join(&bili_b.credential_dir_key);
    assert!(bili_b_dir.exists());
    let del = common::send_req(
        &mut ws,
        33,
        MessageBody::DeletePublishAccount {
            account_id: bili_b.id.clone(),
        },
    )
    .await;
    let MessageBody::PublishAccountsList { accounts: after_del } = del.body else {
        panic!("expected PublishAccountsList");
    };
    assert!(after_del.iter().all(|a| a.id != bili_b.id));
    assert!(!bili_b_dir.exists());

    // 5. Linux arm64 reports Unsupported on Douyin login cleanly.
    mgr.set_platform_target_override(Some(("linux".into(), "aarch64".into())));
    let unsup = common::send_req(
        &mut ws,
        34,
        MessageBody::StartPublishAccountLogin(StartPublishAccountLoginRequest {
            account_id: dy_a.id.clone(),
            adapter: PublishAdapterKind::DouyinOpenCli,
        }),
    )
    .await;
    let MessageBody::PublishAccountAuthUpdate(u_ev) = unsup.body else {
        panic!("expected PublishAccountAuthUpdate");
    };
    assert_eq!(u_ev.state, "unsupported");
}
