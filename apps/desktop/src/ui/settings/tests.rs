use adm_desktop_core::state::{DesktopState, SettingsTab};
use adm_ipc::{
    MessageBody, PluginCapability, PluginNetworkPermissionDto, PluginPermissionsDto,
    PluginRuntimeKind, PluginSourceKind, PluginStatus, PluginSummaryDto,
};
use ironside_core::geometry::Size;
use ironside_widget::UiTestHarness;
use serde_json::json;

use crate::context::AppCtx;
use crate::ipc::IpcHandle;
use crate::ui::kit::click_text;
use crate::ui::settings::SettingsCenter;

#[test]
fn settings_center_switches_all_12_tabs_and_saves_dirty_changes() {
    let mut st = DesktopState::default();
    st.plugins.plugins.push(PluginSummaryDto {
        id: "builtin-douyin".into(),
        name: "Douyin Helper".into(),
        version: "1.0.0".into(),
        description: "Author + caption naming".into(),
        author: "ADM".into(),
        homepage: None,
        source: PluginSourceKind::Builtin,
        runtime: PluginRuntimeKind::Js,
        status: PluginStatus::PendingApproval,
        enabled: false,
        priority: 100,
        host_patterns: vec!["*.douyin.com".into()],
        capabilities: vec![PluginCapability::Capture],
        permissions: PluginPermissionsDto {
            network: Some(PluginNetworkPermissionDto {
                domains: vec!["www.douyin.com".into()],
            }),
            ..PluginPermissionsDto::default()
        },
        approved_permissions: None,
        needs_permission_approval: true,
        has_capture_rule: true,
        settings_schema: Some(json!({
            "type": "object",
            "properties": {
                "strip_hashtags": {
                    "type": "boolean",
                    "title": "Strip Hashtags",
                    "default": true
                }
            }
        })),
        settings: json!({ "strip_hashtags": true }),
        last_diagnostic: None,
        license: None,
        wit_version: None,
        trust_tier: adm_ipc::PluginTrustTier::Builtin,
    });

    let (ipc, log) = IpcHandle::recorded();
    let ctx = AppCtx::for_test(st, ipc);
    let mut h = UiTestHarness::mount(SettingsCenter::new(ctx.clone()), Size::new(1160.0, 820.0));

    // Verify all 12 tabs render without panicking.
    for &tab in SettingsTab::ALL {
        ctx.update_state(|s| s.ui.active_settings_tab = tab);
        h.update();
        assert!(!h.rendered_texts().is_empty(), "empty render on {tab:?}");
    }

    // Plugins tab: approve sensitive permission & save Draft 2020-12 schema form.
    ctx.update_state(|s| s.ui.active_settings_tab = SettingsTab::Plugins);
    h.update();
    assert!(
        h.rendered_texts()
            .iter()
            .any(|t| t.contains("Strip Hashtags"))
    );
    click_text(&mut h, ctx.strings().plugins.btn_approve_enable);
    click_text(&mut h, ctx.strings().plugins.btn_save_settings);

    // Save main settings bar emits UpdateSettings.
    click_text(&mut h, ctx.strings().settings.btn_save);
    let sent = log.lock().unwrap();
    assert!(
        sent.iter()
            .any(|m| matches!(m, MessageBody::ApprovePluginPermissions(_)))
    );
    assert!(
        sent.iter()
            .any(|m| matches!(m, MessageBody::UpdatePluginSettings(_)))
    );
    assert!(
        sent.iter()
            .any(|m| matches!(m, MessageBody::UpdateSettings { .. }))
    );
}
