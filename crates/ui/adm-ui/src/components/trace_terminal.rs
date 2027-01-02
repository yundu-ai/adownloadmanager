//! Live Probe command bar and `$` Daemon Trace terminal card built with `ironside::rsx!`.

use adm_ipc::TaskStatusDto;
use ironside::prelude::*;

use crate::segments::derive_terminal_lines;

pub struct ProbeCommandBar {
    pub task: TaskStatusDto,
}

impl ProbeCommandBar {
    pub fn new(task: TaskStatusDto) -> Self {
        Self { task }
    }
}

impl Component for ProbeCommandBar {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        probe_command_bar_node(&self.task)
    }
}

pub fn probe_command_bar_node(task: &TaskStatusDto) -> WidgetNode {
    let summary = task
        .probe_summary
        .clone()
        .unwrap_or_else(|| format!("{} ({})", task.status, task.filename));

    rsx! {
        <Row panel rounded={6} p={8} gap={8} items-center>
            <Text text-color={current_theme_tokens().accent_primary}>"$"</Text>
            <Text>"adm probe -> " {summary}</Text>
        </Row>
    }
}

pub struct TraceTerminalCard {
    pub task: TaskStatusDto,
    pub zh_cn: bool,
}

impl TraceTerminalCard {
    pub fn new(task: TaskStatusDto, zh_cn: bool) -> Self {
        Self { task, zh_cn }
    }
}

impl Component for TraceTerminalCard {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        trace_terminal_card_node(&self.task, self.zh_cn)
    }
}

pub fn trace_terminal_card_node(task: &TaskStatusDto, zh_cn: bool) -> WidgetNode {
    let lines = derive_terminal_lines(task, zh_cn);
    let count = lines.len();
    let title = if zh_cn { "运行日志" } else { "Activity log" };
    let count_lbl = if zh_cn {
        format!("共 {count} 条 · 全部显示")
    } else {
        format!("{count} entries · all shown")
    };

    let rows: Vec<WidgetNode> = lines
        .into_iter()
        .map(|line| {
            rsx! {
                <Row gap={8} items-center>
                    <Text text-color={current_theme_tokens().status_success}>"●"</Text>
                    <Text>{line}</Text>
                </Row>
            }
        })
        .collect();

    rsx! {
        <Col panel rounded={8} p={12} gap={6}>
            <Row items-center gap={8}>
                <Text muted>{title}</Text>
                <Spacer />
                <Text muted>{count_lbl}</Text>
            </Row>
            {rows}
        </Col>
    }
}
