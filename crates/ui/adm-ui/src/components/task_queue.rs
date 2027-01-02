//! Left compact TASK / RATE queue column built with `ironside::rsx!`.

use std::rc::Rc;

use adm_ipc::TaskStatusDto;
use ironside::prelude::*;

use crate::format::{derive_protocol_summary, derive_rate_badge, derive_task_badge, display_host};

pub struct TaskQueueColumn {
    pub tasks: Vec<TaskStatusDto>,
    pub selected_id: Option<String>,
    pub zh_cn: bool,
    pub on_select: Rc<dyn Fn(String)>,
}

impl TaskQueueColumn {
    pub fn new(
        tasks: Vec<TaskStatusDto>,
        selected_id: Option<String>,
        zh_cn: bool,
        on_select: impl Fn(String) + 'static,
    ) -> Self {
        Self {
            tasks,
            selected_id,
            zh_cn,
            on_select: Rc::new(on_select),
        }
    }
}

impl Component for TaskQueueColumn {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        task_queue_node(
            &self.tasks,
            self.selected_id.as_deref(),
            self.zh_cn,
            Rc::clone(&self.on_select),
        )
    }
}

pub fn task_queue_node(
    tasks: &[TaskStatusDto],
    selected_id: Option<&str>,
    zh_cn: bool,
    on_select: Rc<dyn Fn(String)>,
) -> WidgetNode {
    let col_task = if zh_cn { "任务" } else { "TASK" };
    let col_rate = if zh_cn { "速率" } else { "RATE" };

    let items: Vec<WidgetNode> = tasks
        .iter()
        .map(|task| {
            let tid = task.task_id.clone();
            let is_active = selected_id == Some(tid.as_str());
            let (tag, _tone) = derive_task_badge(task);
            let host = display_host(&task.url);
            let proto = derive_protocol_summary(task);
            let (rate_txt, rate_muted) = derive_rate_badge(task, zh_cn);
            let cb = Rc::clone(&on_select);
            let subline = format!("{host} · {proto}");

            let rate_node = if rate_muted {
                rsx! { <Text muted>{rate_txt}</Text> }
            } else {
                rsx! { <Text text-color={current_theme_tokens().accent_primary}>{rate_txt}</Text> }
            };

            let item_row = if is_active {
                rsx! {
                    <Row panel rounded={8} p={10} gap={10} items-center>
                        <Badge>{tag}</Badge>
                        <Col gap={2}>
                            <Text>{task.filename.clone()}</Text>
                            <Text muted>{subline}</Text>
                        </Col>
                        <Spacer />
                        {rate_node}
                    </Row>
                }
            } else {
                rsx! {
                    <Row rounded={8} p={10} gap={10} items-center>
                        <Badge>{tag}</Badge>
                        <Col gap={2}>
                            <Text>{task.filename.clone()}</Text>
                            <Text muted>{subline}</Text>
                        </Col>
                        <Spacer />
                        {rate_node}
                    </Row>
                }
            };

            on_click(item_row, move || cb(tid.clone()))
        })
        .collect();

    rsx! {
        <Col surface w={300} p={8} gap={6}>
            <Row p={6} items-center>
                <Text muted>{col_task}</Text>
                <Spacer />
                <Text muted>{col_rate}</Text>
            </Row>
            <Col gap={4}>
                {items}
            </Col>
        </Col>
    }
}
