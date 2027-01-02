//! 36px Dynamic Work-Stealing Segment Strip & Worker Metric Cards built with `ironside::rsx!`.

use adm_ipc::TaskStatusDto;
use ironside::prelude::*;
use ironside_core::style::{Border, BorderStyle, FlexAlign, FlexDirection, FlexLayout, LayoutMode};

use crate::segments::{SegmentTone, derive_bisect_summary, derive_workbench_segments};

pub struct SegmentStripPanel {
    pub task: TaskStatusDto,
    pub zh_cn: bool,
}

impl SegmentStripPanel {
    pub fn new(task: TaskStatusDto, zh_cn: bool) -> Self {
        Self { task, zh_cn }
    }
}

impl Component for SegmentStripPanel {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        segment_strip_node(&self.task, self.zh_cn)
    }
}

pub fn segment_strip_node(task: &TaskStatusDto, zh_cn: bool) -> WidgetNode {
    let tokens = current_theme_tokens();
    let slices = derive_workbench_segments(task);
    let (bisect_left, bisect_right) = derive_bisect_summary(task, &slices, zh_cn);
    let card_slices: Vec<_> = slices.iter().take(4).cloned().collect();

    let strip_cells: Vec<WidgetNode> = slices
        .into_iter()
        .map(|seg| {
            let tone_color = match seg.tone {
                SegmentTone::Ok => tokens.status_success,
                SegmentTone::Warn => tokens.status_warning,
                SegmentTone::Steal => tokens.accent_primary,
            };
            let bg = if seg.filled_ratio_pct >= 55.0 {
                tone_color
            } else {
                tokens.surface_panel
            };
            let fg = if seg.filled_ratio_pct >= 55.0 {
                Color::rgba(0x0b, 0x16, 0x10, 0xff)
            } else {
                tokens.text_primary
            };
            let label = text(seg.short_label).with_style(Style {
                font_size: Some(11.0),
                color: Some(fg),
                ..Style::empty()
            });
            WidgetNode::container(vec![label]).with_style(Style {
                background_color: Some(bg),
                height: Some(34.0),
                flex_grow: Some((seg.width_pct as f32).max(1.0)),
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Row,
                    main_align: FlexAlign::Center,
                    cross_align: FlexAlign::Center,
                    gap: 0.0,
                })),
                border: Some(Border {
                    width: 1.0,
                    color: tokens.border_normal,
                    style: BorderStyle::Solid,
                }),
                ..Style::default()
            })
        })
        .collect();

    let cards: Vec<WidgetNode> = card_slices
        .into_iter()
        .map(|seg| {
            let range_txt = format!("{:.1}%–{:.1}%", seg.start_pct, seg.end_pct);
            rsx! {
                <Col panel rounded={8} p={10} gap={3}>
                    <Text>{seg.card_title}</Text>
                    <Text text-color={tokens.accent_primary}>{seg.speed_label}</Text>
                    <Text muted>{range_txt}</Text>
                </Col>
            }
        })
        .collect();

    rsx! {
        <Col gap={10}>
            <Row panel rounded={8} gap={0}>
                {strip_cells}
            </Row>
            <Row items-center gap={8}>
                <Text>{bisect_left}</Text>
                <Spacer />
                <Text muted>{bisect_right}</Text>
            </Row>
            <Row gap={10}>
                {cards}
            </Row>
        </Col>
    }
}
