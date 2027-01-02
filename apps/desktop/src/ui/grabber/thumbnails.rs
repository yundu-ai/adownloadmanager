//! Grabber Thumbnail Grid rendering real decoded PNG/JPEG thumbnails through Ironside's
//! `BitmapTextureRegistry` + `WidgetNode::image_with_alt`, with SVG icon fallback when loading,
//! failed, or non-image.

use std::collections::HashSet;

use adm_desktop_core::format::format_bytes;
use adm_desktop_core::helpers::grabber::is_image_resource;
use adm_ipc::GrabberResourceDto;
use ironside_core::component::WidgetNode;
use ironside_core::style::{FlexAlign, Style};
use ironside_reactivity::Signal;
use ironside_widget::{Checkbox, current_theme_tokens};

use crate::context::{AppCtx, BitmapLoadState};
use crate::icons::{IconId, icon_node};
use crate::ui::kit::{body_text, card, hstack, muted_text, vstack};

pub fn thumbnail_grid_node(
    ctx: &AppCtx,
    resources: &[GrabberResourceDto],
    selected_urls: &Signal<HashSet<String>>,
) -> WidgetNode {
    let tokens = current_theme_tokens();
    let selected = selected_urls.get();
    let mut cards = Vec::new();

    for res in resources.iter().take(60) {
        let visual = if is_image_resource(res) {
            match ctx.request_remote_bitmap(&res.url) {
                BitmapLoadState::Ready(image_id) => {
                    WidgetNode::image_with_alt(image_id, res.filename.clone()).with_style(Style {
                        width: Some(152.0),
                        height: Some(96.0),
                        ..Style::default()
                    })
                }
                BitmapLoadState::Loading | BitmapLoadState::Failed => {
                    fallback_tile(res, tokens.text_muted)
                }
            }
        } else {
            fallback_tile(res, tokens.text_muted)
        };

        let checked = Signal::new(selected.contains(&res.url));
        let sel_sig = selected_urls.clone();
        let url_key = res.url.clone();
        let size_str = res
            .size_bytes
            .map(format_bytes)
            .unwrap_or_else(|| "—".into());

        cards.push(
            card(
                vec![
                    visual,
                    WidgetNode::component(Checkbox::new(res.filename.clone(), checked).on_change(
                        move |is_checked| {
                            let mut next = sel_sig.get();
                            if is_checked {
                                next.insert(url_key.clone());
                            } else {
                                next.remove(&url_key);
                            }
                            sel_sig.set(next);
                        },
                    )),
                    hstack(
                        vec![muted_text(res.resource_kind.clone()), muted_text(size_str)],
                        6.0,
                        FlexAlign::SpaceBetween,
                    ),
                ],
                5.0,
            )
            .with_style(Style {
                width: Some(180.0),
                ..Style::default()
            }),
        );
    }

    let mut rows = Vec::new();
    while !cards.is_empty() {
        let take = cards.len().min(4);
        let row: Vec<WidgetNode> = cards.drain(..take).collect();
        rows.push(hstack(row, 10.0, FlexAlign::Start));
    }
    if rows.is_empty() {
        rows.push(body_text("—"));
    }
    vstack(rows, 10.0)
}

fn fallback_tile(res: &GrabberResourceDto, muted: ironside_core::style::Color) -> WidgetNode {
    vstack(
        vec![
            icon_node(IconId::Image, 24.0, muted),
            muted_text(res.resource_kind.clone()),
        ],
        4.0,
    )
    .with_style(Style {
        width: Some(152.0),
        height: Some(96.0),
        ..Style::default()
    })
}
