//! Right-hand Task Inspector Drawer displaying live `Segment` bar, worker connections, checksum
//! verification, and remote ZIP archive preview for the active selected task.

pub mod checksum_panel;
pub mod connection_table;
pub mod segment_bar;
pub mod zip_preview_panel;

#[cfg(test)]
mod tests;

use adm_desktop_core::format::{format_bytes, format_eta, format_percent, format_speed};
use adm_desktop_core::i18n::localize_status;
use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Insets;
use ironside_core::style::{
    Border, BorderStyle, FlexAlign, FlexDirection, FlexLayout, LayoutMode, Overflow, Style,
};
use ironside_widget::current_theme_tokens;

use crate::context::AppCtx;
use crate::ui::kit::{
    body_text, card, divider, hstack, muted_text, status_badge, subtle_button, title_text, vstack,
};
use checksum_panel::{ChecksumState, checksum_panel_node};
use connection_table::connection_table_node;
use segment_bar::segment_bar_node;
use zip_preview_panel::{ZipPreviewState, zip_preview_panel_node};

#[derive(Clone)]
pub struct InspectorDrawer {
    pub ctx: AppCtx,
    checksum: ChecksumState,
    zip: ZipPreviewState,
}

impl InspectorDrawer {
    pub fn new(ctx: AppCtx) -> Self {
        Self {
            ctx,
            checksum: ChecksumState::new(),
            zip: ZipPreviewState::new(),
        }
    }

    /// Exposes the ZIP preview state for tests injecting preview results.
    #[cfg(test)]
    pub(crate) fn zip_state(&self) -> ZipPreviewState {
        self.zip.clone()
    }

    /// Renders the non-overlapping detail cards (path summary, live worker connections,
    /// checksum verification, and ZIP preview) for embedding directly inside the Workbench pane.
    pub(crate) fn render_embedded_column(&self, task: &adm_ipc::TaskStatusDto) -> WidgetNode {
        let st = self.ctx.state.get();
        let s = self.ctx.strings();
        let eta = task
            .total_bytes
            .map(|t| t.saturating_sub(task.downloaded_bytes))
            .map(|rem| format_eta(rem, task.speed_bps))
            .unwrap_or_else(|| "—".into());

        let path_card = card(
            vec![
                muted_text(format!(
                    "{} / {} · {} · ETA {}",
                    format_bytes(task.downloaded_bytes),
                    task.total_bytes
                        .map(format_bytes)
                        .unwrap_or_else(|| "?".into()),
                    format_speed(task.speed_bps),
                    eta,
                )),
                muted_text(task.output_path.clone()),
            ],
            4.0,
        );

        let mut items = vec![
            path_card,
            connection_table_node(task, s),
            checksum_panel_node(&self.ctx, task, &self.checksum),
        ];
        if task.filename.to_ascii_lowercase().ends_with(".zip")
            || task.url.to_ascii_lowercase().contains(".zip")
            || self.zip.entries.get().is_some()
        {
            items.push(zip_preview_panel_node(&self.ctx, task, &self.zip));
        }

        let _ = st;
        vstack(items, 8.0).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 8.0,
            })),
            width: Some(340.0),
            overflow_x: Some(Overflow::Clip),
            overflow_y: Some(Overflow::Auto),
            ..Style::default()
        })
    }
}

impl Component for InspectorDrawer {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let st = self.ctx.state.get();
        let Some(ref task_id) = st.active_inspector_id else {
            return WidgetNode::empty();
        };
        let Some(task) = st.tasks.get(task_id).cloned() else {
            return WidgetNode::empty();
        };

        let s = self.ctx.strings();
        let tokens = current_theme_tokens();
        let pct_label = format_percent(task.downloaded_bytes, task.total_bytes, &task.status);
        let eta = task
            .total_bytes
            .map(|t| t.saturating_sub(task.downloaded_bytes))
            .map(|rem| format_eta(rem, task.speed_bps))
            .unwrap_or_else(|| "—".into());

        let ctx_close = self.ctx.clone();
        let header = hstack(
            vec![
                title_text(task.filename.clone(), 14.0),
                subtle_button("×", move || {
                    ctx_close.update_state(|st| st.active_inspector_id = None);
                }),
            ],
            6.0,
            FlexAlign::SpaceBetween,
        );

        let summary = card(
            vec![
                hstack(
                    vec![
                        status_badge(
                            localize_status(st.ui.language, &task.status),
                            tokens.accent_primary,
                        ),
                        body_text(pct_label),
                    ],
                    8.0,
                    FlexAlign::SpaceBetween,
                ),
                muted_text(format!(
                    "{} / {} · {} · ETA {}",
                    format_bytes(task.downloaded_bytes),
                    task.total_bytes
                        .map(format_bytes)
                        .unwrap_or_else(|| "?".into()),
                    format_speed(task.speed_bps),
                    eta,
                )),
                muted_text(task.output_path.clone()),
            ],
            4.0,
        );

        let left_col = vstack(
            vec![summary, segment_bar_node(&task, st.ui.preset, s, 280.0)],
            8.0,
        )
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 8.0,
            })),
            flex_grow: Some(1.0),
            ..Style::default()
        });

        let mid_col = vstack(vec![connection_table_node(&task, s)], 8.0).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 8.0,
            })),
            flex_grow: Some(1.0),
            ..Style::default()
        });

        let right_col =
            vstack(vec![checksum_panel_node(&self.ctx, &task, &self.checksum)], 8.0).with_style(
                Style {
                    layout: Some(LayoutMode::Flex(FlexLayout {
                        direction: FlexDirection::Column,
                        main_align: FlexAlign::Start,
                        cross_align: FlexAlign::Stretch,
                        gap: 8.0,
                    })),
                    flex_grow: Some(1.0),
                    ..Style::default()
                },
            );

        let mut cols = vec![left_col, mid_col, right_col];
        if task.filename.to_ascii_lowercase().ends_with(".zip")
            || task.url.to_ascii_lowercase().contains(".zip")
            || self.zip.entries.get().is_some()
        {
            cols.push(
                vstack(
                    vec![zip_preview_panel_node(&self.ctx, &task, &self.zip)],
                    8.0,
                )
                .with_style(Style {
                    layout: Some(LayoutMode::Flex(FlexLayout {
                        direction: FlexDirection::Column,
                        main_align: FlexAlign::Start,
                        cross_align: FlexAlign::Stretch,
                        gap: 8.0,
                    })),
                    flex_grow: Some(1.0),
                    ..Style::default()
                }),
            );
        }

        let body_row = WidgetNode::container(cols).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Start,
                gap: 10.0,
            })),
            ..Style::default()
        });

        vstack(vec![header, divider(), body_row], 8.0).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 8.0,
            })),
            height: Some(260.0),
            padding: Some(Insets::all(12.0)),
            overflow_x: Some(Overflow::Clip),
            overflow_y: Some(Overflow::Auto),
            background_color: Some(tokens.surface_panel),
            border: Some(Border {
                width: 1.0,
                color: tokens.border_normal,
                style: BorderStyle::Solid,
            }),
            ..Style::default()
        })
    }
}
