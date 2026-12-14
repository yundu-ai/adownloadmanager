//! Cross-platform OS wake-from-sleep timer and shutdown option helpers (ADR-0002).

use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

/// Result of attempting to schedule an OS wake-from-sleep timer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WakeTimerStatus {
    /// OS wake timer armed natively (e.g. Windows Waitable Timer with `fResume = TRUE`).
    Scheduled { wake_at_unix_secs: i64 },
    /// Platform requires elevated privileges (`pmset schedule wake` / `rtcwake`);
    /// returned non-fatally so ADM never triggers unsolicited privilege dialogs or crashes.
    RequiresPrivilege { note: String },
    /// Timestamp is in the past or hardware/OS wake timers are unavailable.
    Unavailable { note: String },
}

/// Windows `shutdown.exe` arguments for normal vs forced shutdown.
pub fn windows_shutdown_args(force: bool) -> &'static [&'static str] {
    if force {
        &["/s", "/f", "/t", "0"]
    } else {
        &["/s", "/t", "0"]
    }
}

/// Convert Unix epoch seconds to Windows absolute UTC FILETIME (100-ns intervals since 1601-01-01).
pub fn unix_secs_to_win32_filetime(unix_secs: i64) -> Option<i64> {
    const WINDOWS_TO_UNIX_EPOCH_SECS: i64 = 11_644_473_600;
    const TICKS_PER_SEC: i64 = 10_000_000;
    unix_secs
        .checked_add(WINDOWS_TO_UNIX_EPOCH_SECS)?
        .checked_mul(TICKS_PER_SEC)
}

/// Human-readable capability note describing wake-from-sleep support on the current OS.
pub fn platform_wake_timer_capability_note() -> String {
    #[cfg(target_os = "windows")]
    {
        "Windows native Waitable Timer (CreateWaitableTimerW/SetWaitableTimer with fResume=TRUE) is available to wake the computer for scheduled queues.".into()
    }
    #[cfg(target_os = "macos")]
    {
        "macOS wake-from-sleep timers (`pmset schedule wake`) require elevated administrator privileges and are only executed when explicitly authorized; ADM will not prompt or fail in the background.".into()
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        "Linux wake-from-sleep timers (`rtcwake` / RTC wakealarm) require elevated privileges and are only executed when explicitly authorized; ADM will not prompt or fail in the background.".into()
    }
}

fn current_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

pub(crate) fn schedule_wake_timer_real(wake_at_unix_secs: i64) -> Result<WakeTimerStatus, String> {
    if wake_at_unix_secs <= current_unix_secs() {
        return Ok(WakeTimerStatus::Unavailable {
            note: "requested wake timestamp is already in the past".into(),
        });
    }

    #[cfg(target_os = "windows")]
    {
        win32::schedule(wake_at_unix_secs)
    }
    #[cfg(not(target_os = "windows"))]
    {
        Ok(WakeTimerStatus::RequiresPrivilege {
            note: platform_wake_timer_capability_note(),
        })
    }
}

pub(crate) fn cancel_wake_timer_real() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        win32::cancel()
    }
    #[cfg(not(target_os = "windows"))]
    {
        Ok(())
    }
}

#[cfg(target_os = "windows")]
mod win32 {
    use super::{unix_secs_to_win32_filetime, WakeTimerStatus};
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, OnceLock};

    type Handle = *mut c_void;
    type Bool = i32;
    const WAIT_OBJECT_0: u32 = 0;
    const ERROR_NOT_SUPPORTED: u32 = 50;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateWaitableTimerW(
            lp_timer_attributes: *mut c_void,
            b_manual_reset: Bool,
            lp_timer_name: *const u16,
        ) -> Handle;
        fn SetWaitableTimer(
            h_timer: Handle,
            lp_due_time: *const i64,
            l_period: i32,
            pfn_completion_routine: *const c_void,
            lp_arg_to_completion_routine: *mut c_void,
            f_resume: Bool,
        ) -> Bool;
        fn CancelWaitableTimer(h_timer: Handle) -> Bool;
        fn WaitForSingleObject(h_handle: Handle, dw_milliseconds: u32) -> u32;
        fn CloseHandle(h_object: Handle) -> Bool;
        fn GetLastError() -> u32;
    }

    struct ActiveWakeTimer {
        handle_raw: usize,
        cancelled: Arc<AtomicBool>,
    }

    fn slot() -> &'static Mutex<Option<ActiveWakeTimer>> {
        static ACTIVE: OnceLock<Mutex<Option<ActiveWakeTimer>>> = OnceLock::new();
        ACTIVE.get_or_init(|| Mutex::new(None))
    }

    fn cancel_locked(active: &mut Option<ActiveWakeTimer>) {
        if let Some(prev) = active.take() {
            prev.cancelled.store(true, Ordering::SeqCst);
            // SAFETY: handle remains valid until the background waiter thread sees `cancelled`
            // and calls `CloseHandle` after its poll cycle exits.
            unsafe {
                let _ = CancelWaitableTimer(prev.handle_raw as Handle);
            }
        }
    }

    pub(super) fn cancel() -> Result<(), String> {
        let mut guard = slot().lock().map_err(|_| "wake timer lock poisoned".to_string())?;
        cancel_locked(&mut guard);
        Ok(())
    }

    pub(super) fn schedule(wake_at_unix_secs: i64) -> Result<WakeTimerStatus, String> {
        let due_filetime = unix_secs_to_win32_filetime(wake_at_unix_secs)
            .ok_or_else(|| "wake timestamp out of Win32 FILETIME range".to_string())?;

        let mut guard = slot().lock().map_err(|_| "wake timer lock poisoned".to_string())?;
        cancel_locked(&mut guard);

        // SAFETY: Win32 CreateWaitableTimerW with null attributes/name creates an unnamed timer.
        let handle = unsafe { CreateWaitableTimerW(ptr::null_mut(), 1, ptr::null()) };
        if handle.is_null() {
            let code = unsafe { GetLastError() };
            return Err(format!("CreateWaitableTimerW failed (Win32 error {code})"));
        }

        // SAFETY: `handle` is valid and `due_filetime` points to a valid positive UTC FILETIME;
        // `f_resume = 1` (TRUE) requests the OS to resume the system from sleep/hibernation.
        let ok = unsafe {
            SetWaitableTimer(handle, &due_filetime, 0, ptr::null(), ptr::null_mut(), 1)
        };
        if ok == 0 {
            let code = unsafe { GetLastError() };
            unsafe {
                let _ = CloseHandle(handle);
            }
            if code == ERROR_NOT_SUPPORTED {
                return Ok(WakeTimerStatus::Unavailable {
                    note: "Windows hardware/power policy does not support wake timers (ERROR_NOT_SUPPORTED)".into(),
                });
            }
            return Err(format!("SetWaitableTimer failed (Win32 error {code})"));
        }

        let cancelled = Arc::new(AtomicBool::new(false));
        let handle_raw = handle as usize;
        let waiter_cancel = cancelled.clone();

        std::thread::Builder::new()
            .name("adm-win-wake-timer".into())
            .spawn(move || {
                let h = handle_raw as Handle;
                while !waiter_cancel.load(Ordering::SeqCst) {
                    // SAFETY: this thread owns closing `h`; short timeout allows prompt cancel cleanup.
                    let res = unsafe { WaitForSingleObject(h, 500) };
                    if res == WAIT_OBJECT_0 {
                        break;
                    }
                }
                unsafe {
                    let _ = CloseHandle(h);
                }
            })
            .map_err(|e| {
                unsafe {
                    let _ = CancelWaitableTimer(handle);
                    let _ = CloseHandle(handle);
                }
                format!("failed to spawn Windows wake timer thread: {e}")
            })?;

        *guard = Some(ActiveWakeTimer {
            handle_raw,
            cancelled,
        });
        Ok(WakeTimerStatus::Scheduled { wake_at_unix_secs })
    }
}
