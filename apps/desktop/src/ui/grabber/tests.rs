use adm_desktop_core::state::{DesktopState, GrabberMode, GrabberResultView};
use adm_ipc::{GrabberProjectConfigDto, GrabberProjectStatusDto, GrabberResourceDto, MessageBody};
use ironside_core::geometry::Size;
use ironside_widget::UiTestHarness;

use crate::context::AppCtx;
use crate::ipc::IpcHandle;
use crate::ui::grabber::GrabberWorkbench;
use crate::ui::kit::click_text;

const RED_PNG_2X2: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 2, 8, 6, 0,
    0, 0, 114, 182, 13, 36, 0, 0, 0, 17, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 240, 31, 132,
    25, 96, 12, 0, 71, 202, 7, 249, 103, 89, 110, 183, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96,
    130,
];

#[test]
fn grabber_wizard_and_three_result_views_including_decoded_bitmap_thumbnails_work() {
    let mut st = DesktopState::default();
    let cfg = GrabberProjectConfigDto {
        project_id: "proj-1".into(),
        name: "Docs Mirror".into(),
        start_url: "https://docs.example.com".into(),
        rewrite_links_for_offline: true,
        ..GrabberProjectConfigDto::default()
    };
    st.grabber_projects.push(GrabberProjectStatusDto {
        config: cfg,
        state: "completed".into(),
        pages_crawled: 4,
        resources: vec![
            GrabberResourceDto {
                url: "https://docs.example.com/img/hero.png".into(),
                relative_path: "img/hero.png".into(),
                filename: "hero.png".into(),
                resource_kind: "image".into(),
                mime: Some("image/png".into()),
                size_bytes: Some(2048),
                depth: 1,
            },
            GrabberResourceDto {
                url: "https://docs.example.com/guide.pdf".into(),
                relative_path: "guide.pdf".into(),
                filename: "guide.pdf".into(),
                resource_kind: "document".into(),
                mime: Some("application/pdf".into()),
                size_bytes: Some(8192),
                depth: 1,
            },
        ],
    });
    st.ui.grabber_project_id = Some("proj-1".into());
    st.ui.grabber_mode = GrabberMode::Wizard;

    let (ipc, log) = IpcHandle::recorded();
    let ctx = AppCtx::for_test(st, ipc);
    let mut h = UiTestHarness::mount(GrabberWorkbench::new(ctx.clone()), Size::new(1160.0, 800.0));

    // Step through all 4 wizard steps.
    for expected_step in 1..=4u8 {
        ctx.update_state(|s| s.ui.grabber_step = expected_step);
        h.update();
        assert!(!h.rendered_texts().is_empty());
    }

    // Switch to Results mode and test Tree -> Flat -> Thumbnails with decoded bitmap.
    ctx.update_state(|s| {
        s.ui.grabber_mode = GrabberMode::Results;
        s.ui.grabber_result_view = GrabberResultView::Tree;
    });
    h.update();
    assert!(h.rendered_texts().iter().any(|t| t.contains("hero.png")));

    ctx.update_state(|s| s.ui.grabber_result_view = GrabberResultView::Flat);
    h.update();
    assert!(h.rendered_texts().iter().any(|t| t.contains("guide.pdf")));

    // Provide real PNG bytes for hero.png and assert WidgetNode::image_with_alt renders it!
    ctx.finish_remote_bitmap(
        "https://docs.example.com/img/hero.png".into(),
        Some(RED_PNG_2X2.to_vec()),
    );
    ctx.update_state(|s| s.ui.grabber_result_view = GrabberResultView::Thumbnails);
    h.update();
    let imgs = h.rendered_images();
    assert!(
        imgs.iter()
            .any(|(_, alt)| alt.as_deref() == Some("hero.png")),
        "expected decoded thumbnail image draw call, got {imgs:?}"
    );

    // Select all & enqueue emits EnqueueGrabberResources.
    click_text(&mut h, ctx.strings().grabber.select_all_btn);
    click_text(
        &mut h,
        &format!("{} (2)", ctx.strings().batch_io.enqueue_batch_btn),
    );
    assert!(log.lock().unwrap().iter().any(|m| matches!(
        m,
        MessageBody::EnqueueGrabberResources { project_id, resource_urls, .. }
        if project_id == "proj-1" && resource_urls.len() == 2
    )));
}
