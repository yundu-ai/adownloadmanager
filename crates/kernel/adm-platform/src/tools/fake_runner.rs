use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use super::{ExternalToolRunner, ToolInvocation, ToolLineCallback, ToolOutput};
use crate::os::PlatformError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeToolResponse {
    pub exit_code: i32,
    pub stdout_lines: Vec<String>,
    pub stderr_lines: Vec<String>,
    pub timed_out: bool,
    pub cancelled: bool,
}

impl FakeToolResponse {
    pub fn ok(stdout: impl Into<String>) -> Self {
        let text = stdout.into();
        let lines = if text.is_empty() {
            Vec::new()
        } else {
            text.lines().map(String::from).collect()
        };
        Self {
            exit_code: 0,
            stdout_lines: lines,
            stderr_lines: Vec::new(),
            timed_out: false,
            cancelled: false,
        }
    }

    pub fn fail(exit_code: i32, stderr: impl Into<String>) -> Self {
        let text = stderr.into();
        let lines = if text.is_empty() {
            Vec::new()
        } else {
            text.lines().map(String::from).collect()
        };
        Self {
            exit_code,
            stdout_lines: Vec::new(),
            stderr_lines: lines,
            timed_out: false,
            cancelled: false,
        }
    }
}

type DynamicHandler =
    Arc<dyn Fn(&ToolInvocation) -> Option<FakeToolResponse> + Send + Sync>;

/// Deterministic in-memory Fake CLI runner for offline multi-account, subtitle fallback, and upload tests.
#[derive(Default)]
pub struct FakeExternalToolRunner {
    invocations: Mutex<Vec<ToolInvocation>>,
    queues: Mutex<HashMap<String, VecDeque<FakeToolResponse>>>,
    handlers: Mutex<Vec<DynamicHandler>>,
}

impl FakeExternalToolRunner {
    pub fn new() -> Self {
        Self::default()
    }

    /// Enqueue a response matched against the invoked binary filename stem (or `"*"` fallback).
    pub fn enqueue_response(&self, program_match: impl Into<String>, response: FakeToolResponse) {
        self.queues
            .lock()
            .unwrap()
            .entry(program_match.into())
            .or_default()
            .push_back(response);
    }

    /// Register a custom predicate responder (checked before FIFO queues).
    pub fn add_handler<F>(&self, handler: F)
    where
        F: Fn(&ToolInvocation) -> Option<FakeToolResponse> + Send + Sync + 'static,
    {
        self.handlers.lock().unwrap().push(Arc::new(handler));
    }

    pub fn recorded_invocations(&self) -> Vec<ToolInvocation> {
        self.invocations.lock().unwrap().clone()
    }

    pub fn clear_invocations(&self) {
        self.invocations.lock().unwrap().clear();
    }
}

impl ExternalToolRunner for FakeExternalToolRunner {
    fn run(
        &self,
        invocation: &ToolInvocation,
        cancel: Option<&Arc<AtomicBool>>,
        on_line: Option<ToolLineCallback<'_>>,
    ) -> Result<ToolOutput, PlatformError> {
        self.invocations.lock().unwrap().push(invocation.clone());

        if let Some(flag) = cancel {
            if flag.load(Ordering::SeqCst) {
                return Ok(ToolOutput {
                    exit_code: -1,
                    stdout: String::new(),
                    stderr: "cancelled".into(),
                    timed_out: false,
                    cancelled: true,
                });
            }
        }

        let handler_resp = {
            let handlers = self.handlers.lock().unwrap();
            handlers.iter().find_map(|h| h(invocation))
        };

        let resp = if let Some(r) = handler_resp {
            r
        } else {
            let prog_name = invocation
                .program
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            let prog_full = invocation.program.display().to_string();
            let mut q = self.queues.lock().unwrap();
            q.get_mut(&prog_full)
                .and_then(VecDeque::pop_front)
                .or_else(|| q.get_mut(&prog_name).and_then(VecDeque::pop_front))
                .or_else(|| q.get_mut("*").and_then(VecDeque::pop_front))
                .ok_or_else(|| {
                    PlatformError::Command(format!(
                        "fake external tool runner has no queued response for '{}' ({:?})",
                        prog_full, invocation.args
                    ))
                })?
        };

        for line in &resp.stdout_lines {
            if let Some(cb) = on_line {
                cb(line);
            }
        }
        for line in &resp.stderr_lines {
            if let Some(cb) = on_line {
                cb(line);
            }
        }

        let mut stdout = resp.stdout_lines.join("\n");
        if !stdout.is_empty() {
            stdout.push('\n');
        }
        let mut stderr = resp.stderr_lines.join("\n");
        if !stderr.is_empty() {
            stderr.push('\n');
        }

        Ok(ToolOutput {
            exit_code: resp.exit_code,
            stdout,
            stderr,
            timed_out: resp.timed_out,
            cancelled: resp.cancelled,
        })
    }
}
