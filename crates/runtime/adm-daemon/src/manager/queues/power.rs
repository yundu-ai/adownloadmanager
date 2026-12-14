use adm_ipc::{Envelope, MessageBody, QueueCompletionAction};
use adm_platform::PowerAction;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::process::Command;
use tracing::{info, warn};
use uuid::Uuid;

use crate::manager::post_process::expand_queue_completion_command;
use crate::manager::DownloadManager;

pub(crate) struct PendingPowerAction {
    pub(crate) source: String,
    pub(crate) queue_id: Option<String>,
    pub(crate) cancel_flag: Arc<AtomicBool>,
}

pub(crate) fn to_platform_power_action(action: QueueCompletionAction) -> Option<PowerAction> {
    match action {
        QueueCompletionAction::None => None,
        QueueCompletionAction::ExitApp => Some(PowerAction::ExitApp),
        QueueCompletionAction::Sleep => Some(PowerAction::Sleep),
        QueueCompletionAction::Shutdown => Some(PowerAction::Shutdown),
    }
}

/// Returns true only for terminal success states that permit a queue's post-completion power action.
fn is_terminal_success_status(status: &str) -> bool {
    status.starts_with("completed") || status == "skipped"
}

impl DownloadManager {
    pub fn set_power_countdown_secs(&self, secs: u64) {
        self.power_countdown_secs.store(secs, Ordering::SeqCst);
    }

    /// Check if all tasks in `queue_id` reached a terminal success state (no failed, queued,
    /// active/downloading/probing/remuxing/recording, paused, quota_paused, or conflict tasks)
    /// and at least one task completed; if so, run any configured `completion_command` first
    /// and then trigger its configured post-completion power action.
    pub(crate) async fn check_queue_completion_action(&self, queue_id: &str) {
        let (action, q_name, completion_command, force_shutdown) = {
            let guard = self.queues.read().await;
            let Some(q) = guard.get(queue_id) else {
                return;
            };
            let cmd = q
                .completion_command
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            if q.completion_action == QueueCompletionAction::None && cmd.is_none() {
                return;
            }
            (q.completion_action, q.name.clone(), cmd, q.force_shutdown)
        };

        let all_done = {
            let tasks = self.tasks.read().await;
            let mut completed_any = false;
            let mut unfinished_or_failed = false;
            for entry in tasks.values() {
                if entry.status.queue_id != queue_id {
                    continue;
                }
                let st = entry.status.status.as_str();
                if !is_terminal_success_status(st) {
                    unfinished_or_failed = true;
                    break;
                }
                if st.starts_with("completed") {
                    completed_any = true;
                }
            }
            completed_any && !unfinished_or_failed
        };

        if all_done {
            if let Some(cmd_template) = completion_command {
                self.run_queue_completion_command(queue_id, &q_name, &cmd_template)
                    .await;
            }
            if action != QueueCompletionAction::None {
                self.trigger_power_action_countdown_with_queue(
                    format!("queue:{q_name}"),
                    Some(queue_id.to_string()),
                    action,
                    force_shutdown,
                )
                .await;
            }
        }
    }

    async fn run_queue_completion_command(&self, queue_id: &str, queue_name: &str, template: &str) {
        match expand_queue_completion_command(template, queue_id, queue_name) {
            Ok((program, args)) => {
                info!(queue_id, %program, argc = args.len(), "running queue completion command");
                let mut cmd = Command::new(&program);
                cmd.args(&args);
                #[cfg(windows)]
                {
                    cmd.creation_flags(0x0800_0000);
                }
                match cmd.output().await {
                    Ok(out) if out.status.success() => {
                        info!(queue_id, %program, "queue completion command succeeded");
                    }
                    Ok(out) => {
                        let code = out.status.code().unwrap_or(-1);
                        warn!(queue_id, %program, code, "queue completion command exited non-zero");
                    }
                    Err(e) => {
                        warn!(queue_id, %program, error = %e, "failed to spawn queue completion command");
                    }
                }
            }
            Err(e) => {
                warn!(queue_id, error = %e, "invalid queue completion command template");
            }
        }
    }

    pub(crate) async fn trigger_power_action_countdown(
        &self,
        source: String,
        action: QueueCompletionAction,
    ) {
        self.trigger_power_action_countdown_with_queue(source, None, action, false)
            .await;
    }

    pub(crate) async fn trigger_power_action_countdown_with_queue(
        &self,
        source: String,
        queue_id: Option<String>,
        action: QueueCompletionAction,
        force_shutdown: bool,
    ) {
        let Some(platform_action) = to_platform_power_action(action) else {
            return;
        };
        let countdown_id = Uuid::new_v4().to_string();
        let secs = self.power_countdown_secs.load(Ordering::SeqCst);

        let cancel_flag = Arc::new(AtomicBool::new(false));
        {
            let mut pending = self.pending_power_actions.lock().unwrap();
            if !pending.is_empty() {
                return;
            }
            pending.insert(
                countdown_id.clone(),
                PendingPowerAction {
                    source: source.clone(),
                    queue_id,
                    cancel_flag: cancel_flag.clone(),
                },
            );
        }

        let _ = self.events_tx.send(Envelope::request(
            self.next_seq(),
            MessageBody::PowerActionCountdown {
                countdown_id: countdown_id.clone(),
                source: source.clone(),
                action,
                remaining_secs: secs,
            },
        ));

        let mgr = self.clone();
        tokio::spawn(async move {
            let mut remaining = secs;
            while remaining > 0 {
                tokio::time::sleep(Duration::from_secs(1)).await;
                if cancel_flag.load(Ordering::SeqCst) {
                    return;
                }
                remaining = remaining.saturating_sub(1);
                if remaining > 0 {
                    let _ = mgr.events_tx.send(Envelope::request(
                        mgr.next_seq(),
                        MessageBody::PowerActionCountdown {
                            countdown_id: countdown_id.clone(),
                            source: source.clone(),
                            action,
                            remaining_secs: remaining,
                        },
                    ));
                }
            }

            let removed = mgr
                .pending_power_actions
                .lock()
                .unwrap()
                .remove(&countdown_id);
            if removed.is_none() || cancel_flag.load(Ordering::SeqCst) {
                return;
            }
            // Clear GUI countdown modal (and notify GUI to exit when action == ExitApp).
            let _ = mgr.events_tx.send(Envelope::request(
                mgr.next_seq(),
                MessageBody::PowerActionCountdown {
                    countdown_id: countdown_id.clone(),
                    source: source.clone(),
                    action,
                    remaining_secs: 0,
                },
            ));
            info!(%source, ?platform_action, force_shutdown, "executing post-completion power action");
            if let Err(e) = mgr
                .platform
                .power_action_with_options(platform_action, force_shutdown)
            {
                warn!(error = %e, "power action failed");
            }
            if platform_action == PowerAction::ExitApp {
                mgr.shutdown_notify.notify_waiters();
            }
        });
    }

    pub fn cancel_power_action(&self, countdown_id: &str) -> bool {
        let removed = self
            .pending_power_actions
            .lock()
            .unwrap()
            .remove(countdown_id);
        let Some(entry) = removed else {
            return false;
        };
        entry.cancel_flag.store(true, Ordering::SeqCst);
        let _ = self.events_tx.send(Envelope::request(
            self.next_seq(),
            MessageBody::PowerActionCancelled {
                countdown_id: countdown_id.to_string(),
            },
        ));
        true
    }

    /// Cancel any active power action countdown triggered by `queue_id` (or matching queue source).
    pub(crate) fn cancel_power_actions_for_queue(
        &self,
        queue_id: &str,
        queue_name: Option<&str>,
    ) -> usize {
        let source_by_id = format!("queue:{queue_id}");
        let source_by_name = queue_name.map(|n| format!("queue:{n}"));
        let cancelled_ids: Vec<String> = {
            let mut pending = self.pending_power_actions.lock().unwrap();
            let matching: Vec<String> = pending
                .iter()
                .filter(|(_, p)| {
                    p.queue_id.as_deref() == Some(queue_id)
                        || p.source == source_by_id
                        || source_by_name.as_deref() == Some(p.source.as_str())
                })
                .map(|(id, _)| id.clone())
                .collect();
            for id in &matching {
                if let Some(entry) = pending.remove(id) {
                    entry.cancel_flag.store(true, Ordering::SeqCst);
                }
            }
            matching
        };
        for countdown_id in &cancelled_ids {
            let _ = self.events_tx.send(Envelope::request(
                self.next_seq(),
                MessageBody::PowerActionCancelled {
                    countdown_id: countdown_id.clone(),
                },
            ));
        }
        cancelled_ids.len()
    }
}
