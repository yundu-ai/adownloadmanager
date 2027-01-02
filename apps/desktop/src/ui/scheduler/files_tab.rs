//! Queue Files tab: ordered list of tasks inside the selected Download/Sync Queue with step
//! reordering (`ReorderQueueTasks`), cross-queue move (`MoveTask`), and sync metadata.

use adm_desktop_core::helpers::scheduler::{step_queue_id, tasks_in_queue_ordered};
use adm_desktop_core::i18n::localize_status;
use adm_desktop_core::state::can_move_task_to_queue;
use adm_ipc::{MessageBody, QueueDto};
use ironside_core::component::WidgetNode;
use ironside_core::style::FlexAlign;

use crate::context::AppCtx;
use crate::ui::kit::{body_text, card, hstack, muted_text, subtle_button, title_text, vstack};

pub fn files_tab_node(ctx: &AppCtx, queue: &QueueDto) -> WidgetNode {
    let st = ctx.state.get();
    let sc = ctx.strings().scheduler;
    let tasks = tasks_in_queue_ordered(&st, &queue.queue_id);
    let ordered_ids: Vec<String> = tasks.iter().map(|t| t.task_id.clone()).collect();

    let mut rows = vec![
        title_text(format!("{} ({})", sc.tab_files, tasks.len()), 13.5),
        muted_text(sc.files_reorder_hint),
    ];

    if tasks.is_empty() {
        rows.push(card(
            vec![
                title_text(sc.files_empty_title, 13.0),
                muted_text(sc.files_empty_desc),
            ],
            4.0,
        ));
        return vstack(rows, 8.0);
    }

    for (idx, task) in tasks.iter().enumerate() {
        let mut btns = Vec::new();
        if idx > 0 {
            let ipc_top = ctx.ipc.clone();
            let qid_t = queue.queue_id.clone();
            let ids_t = ordered_ids.clone();
            let tid_t = task.task_id.clone();
            btns.push(subtle_button("⤒", move || {
                let mut reordered = ids_t.clone();
                if let Some(pos) = reordered.iter().position(|x| x == &tid_t) {
                    let moved = reordered.remove(pos);
                    reordered.insert(0, moved);
                    ipc_top.send(MessageBody::ReorderQueueTasks {
                        queue_id: qid_t.clone(),
                        task_ids: reordered,
                    });
                    ipc_top.send(MessageBody::ListTasks);
                }
            }));
            let ipc_up = ctx.ipc.clone();
            let qid = queue.queue_id.clone();
            let ids = ordered_ids.clone();
            let tid = task.task_id.clone();
            btns.push(subtle_button(sc.files_move_up, move || {
                if let Some(reordered) = step_queue_id(&ids, &tid, -1) {
                    ipc_up.send(MessageBody::ReorderQueueTasks {
                        queue_id: qid.clone(),
                        task_ids: reordered,
                    });
                    ipc_up.send(MessageBody::ListTasks);
                }
            }));
        }
        if idx + 1 < tasks.len() {
            let ipc_dn = ctx.ipc.clone();
            let qid = queue.queue_id.clone();
            let ids = ordered_ids.clone();
            let tid = task.task_id.clone();
            btns.push(subtle_button(sc.files_move_down, move || {
                if let Some(reordered) = step_queue_id(&ids, &tid, 1) {
                    ipc_dn.send(MessageBody::ReorderQueueTasks {
                        queue_id: qid.clone(),
                        task_ids: reordered,
                    });
                    ipc_dn.send(MessageBody::ListTasks);
                }
            }));
            let ipc_bot = ctx.ipc.clone();
            let qid_b = queue.queue_id.clone();
            let ids_b = ordered_ids.clone();
            let tid_b = task.task_id.clone();
            btns.push(subtle_button("⤓", move || {
                let mut reordered = ids_b.clone();
                if let Some(pos) = reordered.iter().position(|x| x == &tid_b) {
                    let moved = reordered.remove(pos);
                    reordered.push(moved);
                    ipc_bot.send(MessageBody::ReorderQueueTasks {
                        queue_id: qid_b.clone(),
                        task_ids: reordered,
                    });
                    ipc_bot.send(MessageBody::ListTasks);
                }
            }));
        }

        // Cross-queue move buttons for other eligible queues.
        for other in &st.queues {
            if other.queue_id == queue.queue_id || !can_move_task_to_queue(task, other) {
                continue;
            }
            let ipc_mv = ctx.ipc.clone();
            let tid = task.task_id.clone();
            let target_qid = other.queue_id.clone();
            btns.push(subtle_button(format!("→ {}", other.name), move || {
                ipc_mv.send_and_refresh_tasks(MessageBody::MoveTask {
                    task_id: tid.clone(),
                    category: None,
                    queue_id: Some(target_qid.clone()),
                });
            }));
        }

        rows.push(card(
            vec![
                hstack(
                    vec![
                        body_text(format!("#{} · {}", idx + 1, task.filename)),
                        muted_text(localize_status(st.ui.language, &task.status)),
                    ],
                    8.0,
                    FlexAlign::SpaceBetween,
                ),
                hstack(btns, 6.0, FlexAlign::Start),
            ],
            5.0,
        ));
    }

    vstack(rows, 8.0)
}
