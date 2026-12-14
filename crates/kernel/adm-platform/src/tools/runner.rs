use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::{ExternalToolRunner, ToolInvocation, ToolLineCallback, ToolOutput};
use crate::os::PlatformError;

#[derive(Debug, Default, Clone)]
pub struct RealExternalToolRunner;

impl ExternalToolRunner for RealExternalToolRunner {
    fn run(
        &self,
        invocation: &ToolInvocation,
        cancel: Option<&Arc<AtomicBool>>,
        on_line: Option<ToolLineCallback<'_>>,
    ) -> Result<ToolOutput, PlatformError> {
        let mut cmd = Command::new(&invocation.program);
        cmd.args(&invocation.args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(dir) = &invocation.working_dir {
            cmd.current_dir(dir);
        }
        for (k, v) in &invocation.env {
            cmd.env(k, v);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }

        let mut child = cmd.spawn().map_err(|e| {
            PlatformError::Command(format!(
                "failed to spawn {}: {e}",
                invocation.program.display()
            ))
        })?;

        let stdout_pipe = child.stdout.take();
        let stderr_pipe = child.stderr.take();
        let stdout_buf = Arc::new(Mutex::new(String::new()));
        let stderr_buf = Arc::new(Mutex::new(String::new()));

        let mut timed_out = false;
        let mut cancelled = false;
        let exit_code = std::thread::scope(|scope| {
            let out_acc = stdout_buf.clone();
            let out_handle = stdout_pipe.map(|pipe| {
                scope.spawn(move || {
                    let reader = BufReader::new(pipe);
                    for line in reader.lines().map_while(Result::ok) {
                        if let Some(cb) = on_line {
                            cb(&line);
                        }
                        let mut guard = out_acc.lock().unwrap();
                        guard.push_str(&line);
                        guard.push('\n');
                    }
                })
            });

            let err_acc = stderr_buf.clone();
            let err_handle = stderr_pipe.map(|pipe| {
                scope.spawn(move || {
                    let reader = BufReader::new(pipe);
                    for line in reader.lines().map_while(Result::ok) {
                        if let Some(cb) = on_line {
                            cb(&line);
                        }
                        let mut guard = err_acc.lock().unwrap();
                        guard.push_str(&line);
                        guard.push('\n');
                    }
                })
            });

            let deadline = (invocation.timeout_ms > 0)
                .then(|| Instant::now() + Duration::from_millis(invocation.timeout_ms));

            let code = loop {
                if let Some(flag) = cancel {
                    if flag.load(Ordering::SeqCst) {
                        cancelled = true;
                        let _ = child.kill();
                        let _ = child.wait();
                        break -1;
                    }
                }
                if let Some(dl) = deadline {
                    if Instant::now() >= dl {
                        timed_out = true;
                        let _ = child.kill();
                        let _ = child.wait();
                        break -1;
                    }
                }
                match child.try_wait() {
                    Ok(Some(status)) => break status.code().unwrap_or(-1),
                    Ok(None) => std::thread::sleep(Duration::from_millis(15)),
                    Err(_) => break -1,
                }
            };

            if let Some(h) = out_handle {
                let _ = h.join();
            }
            if let Some(h) = err_handle {
                let _ = h.join();
            }
            code
        });

        let stdout = stdout_buf.lock().unwrap().clone();
        let stderr = stderr_buf.lock().unwrap().clone();
        Ok(ToolOutput {
            exit_code,
            stdout,
            stderr,
            timed_out,
            cancelled,
        })
    }
}
