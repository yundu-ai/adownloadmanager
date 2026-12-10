//! Cross-platform OS wall-clock and system PAC proxy queries (ADR-0002).

use std::time::{SystemTime, UNIX_EPOCH};

/// Local OS wall-clock time components used by the Queue scheduler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalWallClock {
    /// Day of week: 0 = Monday .. 6 = Sunday.
    pub weekday: u8,
    pub hour: u8,
    pub minute: u8,
    /// Monotonic local-minute bucket (`unix_secs / 60`) for once-per-minute firing dedup.
    pub minute_epoch: i64,
}

/// Read the current local OS wall-clock time (Windows / macOS / Linux).
pub fn local_wall_clock() -> LocalWallClock {
    let epoch_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let minute_epoch = epoch_secs.div_euclid(60);

    #[cfg(unix)]
    {
        let t = epoch_secs as libc::time_t;
        let mut tm = std::mem::MaybeUninit::<libc::tm>::zeroed();
        // SAFETY: `localtime_r` writes a valid `libc::tm` into `tm` when returning non-null.
        let ptr = unsafe { libc::localtime_r(&t, tm.as_mut_ptr()) };
        if !ptr.is_null() {
            let tm = unsafe { tm.assume_init() };
            // POSIX `tm_wday`: 0 = Sunday .. 6 = Saturday -> convert to 0 = Monday .. 6 = Sunday.
            let weekday = ((tm.tm_wday + 6) % 7) as u8;
            return LocalWallClock {
                weekday,
                hour: tm.tm_hour.clamp(0, 23) as u8,
                minute: tm.tm_min.clamp(0, 59) as u8,
                minute_epoch,
            };
        }
    }

    #[cfg(windows)]
    {
        #[repr(C)]
        struct SystemTimeWin {
            w_year: u16,
            w_month: u16,
            w_day_of_week: u16,
            w_day: u16,
            w_hour: u16,
            w_minute: u16,
            w_second: u16,
            w_milliseconds: u16,
        }
        unsafe extern "system" {
            fn GetLocalTime(lp_system_time: *mut SystemTimeWin);
        }
        let mut st = SystemTimeWin {
            w_year: 0,
            w_month: 0,
            w_day_of_week: 0,
            w_day: 0,
            w_hour: 0,
            w_minute: 0,
            w_second: 0,
            w_milliseconds: 0,
        };
        // SAFETY: `GetLocalTime` writes into the valid `SystemTimeWin` pointer.
        unsafe { GetLocalTime(&mut st) };
        let weekday = ((st.w_day_of_week + 6) % 7) as u8;
        return LocalWallClock {
            weekday,
            hour: st.w_hour.min(23) as u8,
            minute: st.w_minute.min(59) as u8,
            minute_epoch,
        };
    }

    #[allow(unreachable_code)]
    utc_wall_clock_from_unix_secs(epoch_secs)
}

pub fn utc_wall_clock_from_unix_secs(epoch_secs: i64) -> LocalWallClock {
    let days = epoch_secs.div_euclid(86_400);
    let weekday = (days + 3).rem_euclid(7) as u8;
    let secs_of_day = epoch_secs.rem_euclid(86_400);
    LocalWallClock {
        weekday,
        hour: (secs_of_day / 3600) as u8,
        minute: ((secs_of_day % 3600) / 60) as u8,
        minute_epoch: epoch_secs.div_euclid(60),
    }
}

/// Detect the OS-configured PAC (`AutoConfigURL`) script URL on Windows, macOS, and Linux.
pub fn detect_system_pac_url() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let out = std::process::Command::new("reg")
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings",
                "/v",
                "AutoConfigURL",
            ])
            .creation_flags(0x0800_0000)
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        for line in text.lines() {
            if line.contains("AutoConfigURL") && line.contains("REG_SZ") {
                if let Some(val) = line.split("REG_SZ").nth(1) {
                    let trimmed = val.trim();
                    if !trimmed.is_empty() {
                        return Some(trimmed.to_string());
                    }
                }
            }
        }
        None
    }

    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("scutil")
            .arg("--proxy")
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let mut enabled = false;
        let mut url = None;
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("ProxyAutoConfigEnable") && trimmed.ends_with('1') {
                enabled = true;
            } else if let Some(rest) = trimmed.strip_prefix("ProxyAutoConfigURLString") {
                if let Some((_, val)) = rest.split_once(':') {
                    let v = val.trim();
                    if !v.is_empty() {
                        url = Some(v.to_string());
                    }
                }
            }
        }
        if enabled {
            url
        } else {
            None
        }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        // 1. GNOME / GTK desktop proxy settings via `gsettings`.
        if let Ok(mode_out) = std::process::Command::new("gsettings")
            .args(["get", "org.gnome.system.proxy", "mode"])
            .output()
        {
            if mode_out.status.success()
                && String::from_utf8_lossy(&mode_out.stdout)
                    .trim()
                    .trim_matches('\'')
                    == "auto"
            {
                if let Ok(url_out) = std::process::Command::new("gsettings")
                    .args(["get", "org.gnome.system.proxy", "autoconfig-url"])
                    .output()
                {
                    if url_out.status.success() {
                        let u = String::from_utf8_lossy(&url_out.stdout)
                            .trim()
                            .trim_matches(['\'', '"'])
                            .to_string();
                        if !u.is_empty() {
                            return Some(u);
                        }
                    }
                }
            }
        }
        // 2. KDE Plasma (`~/.config/kioslaverc` with `ProxyType=2` and `Proxy Config Script=...`).
        if let Ok(home) = std::env::var("HOME") {
            let kio = std::path::PathBuf::from(home).join(".config/kioslaverc");
            if let Ok(text) = std::fs::read_to_string(kio) {
                let mut auto_mode = false;
                let mut script_url = None;
                for line in text.lines() {
                    let t = line.trim();
                    if t == "ProxyType=2" {
                        auto_mode = true;
                    } else if let Some(val) = t.strip_prefix("Proxy Config Script=") {
                        let v = val.trim();
                        if !v.is_empty() {
                            script_url = Some(v.to_string());
                        }
                    }
                }
                if auto_mode {
                    if let Some(u) = script_url {
                        return Some(u);
                    }
                }
            }
        }
        None
    }
}
