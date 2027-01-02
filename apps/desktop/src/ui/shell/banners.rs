//! Update available banner and dismissible transient notice banner.

use adm_desktop_core::state::ActiveDialog;
use adm_desktop_core::updater::UpdateCheckStatus;
use ironside_core::component::WidgetNode;
use ironside_core::geometry::Insets;
use ironside_core::style::{
    Border, BorderStyle, FlexAlign, FlexDirection, FlexLayout, LayoutMode, Style,
};
use ironside_widget::current_theme_tokens;

use crate::context::AppCtx;
use crate::icons::{IconId, icon_node};
use crate::ui::kit::{body_text, hstack, primary_button, subtle_button};

pub fn update_banner_node(ctx: &AppCtx) -> Option<WidgetNode> {
    let st = ctx.state.get();
    if st.update_banner_dismissed {
        return None;
    }
    let UpdateCheckStatus::Available(info) = &st.update_status else {
        return None;
    };
    let s = ctx.strings();
    let tokens = current_theme_tokens();
    let version = info.latest_version.clone();
    let ctx_open = ctx.clone();
    let ctx_dismiss = ctx.clone();

    Some(
        hstack(
            vec![
                hstack(
                    vec![
                        icon_node(IconId::CheckCircle, 14.0, tokens.accent_primary),
                        body_text(format!(
                            "{}: v{version}",
                            s.settings.update_available_banner
                        )),
                    ],
                    6.0,
                    FlexAlign::Start,
                ),
                hstack(
                    vec![
                        primary_button(s.settings.btn_view_update, move || {
                            ctx_open.update_state(|st| {
                                st.open_dialog(ActiveDialog::UpdateAvailable);
                            });
                        }),
                        subtle_button("×", move || {
                            ctx_dismiss.update_state(|st| {
                                st.update_banner_dismissed = true;
                            });
                        }),
                    ],
                    6.0,
                    FlexAlign::End,
                ),
            ],
            10.0,
            FlexAlign::SpaceBetween,
        )
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::SpaceBetween,
                cross_align: FlexAlign::Center,
                gap: 10.0,
            })),
            padding: Some(Insets::new(6.0, 14.0, 6.0, 14.0)),
            background_color: Some(tokens.surface_control),
            border: Some(Border {
                width: 1.0,
                color: tokens.accent_primary,
                style: BorderStyle::Solid,
            }),
            ..Style::default()
        }),
    )
}

pub fn transient_notice_node(ctx: &AppCtx) -> Option<WidgetNode> {
    let notice = ctx.state.get().ui.transient_notice.clone()?;
    let tokens = current_theme_tokens();
    let ctx_close = ctx.clone();

    Some(
        hstack(
            vec![
                hstack(
                    vec![
                        icon_node(IconId::AlertTriangle, 14.0, tokens.status_warning),
                        body_text(notice),
                    ],
                    6.0,
                    FlexAlign::Start,
                ),
                subtle_button("×", move || {
                    ctx_close.update_state(|st| {
                        st.ui.transient_notice = None;
                    });
                }),
            ],
            10.0,
            FlexAlign::SpaceBetween,
        )
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::SpaceBetween,
                cross_align: FlexAlign::Center,
                gap: 10.0,
            })),
            padding: Some(Insets::new(6.0, 14.0, 6.0, 14.0)),
            background_color: Some(tokens.surface_panel),
            border: Some(Border {
                width: 1.0,
                color: tokens.status_warning,
                style: BorderStyle::Solid,
            }),
            ..Style::default()
        }),
    )
}
