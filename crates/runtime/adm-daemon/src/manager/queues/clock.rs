use adm_ipc::QueueScheduleDto;
use adm_platform::{
    civil_from_days, days_from_civil, local_wall_clock, utc_wall_clock_from_unix_secs,
};
pub use adm_platform::LocalWallClock as ClockTime;
use std::sync::Mutex;

pub trait Clock: Send + Sync {
    fn now(&self) -> ClockTime;
    fn unix_secs(&self) -> i64 {
        self.now().minute_epoch * 60
    }
}

#[derive(Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> ClockTime {
        local_wall_clock()
    }

    fn unix_secs(&self) -> i64 {
        adm_store::unix_now()
    }
}

/// Deterministic controllable clock for automated scheduler and quota tests.
#[derive(Debug)]
pub struct FakeClock {
    current: Mutex<(ClockTime, i64)>,
}

impl FakeClock {
    pub fn new(weekday: u8, hour: u8, minute: u8, minute_epoch: i64) -> Self {
        Self::with_date(2026, 1, 1, weekday, hour, minute, minute_epoch)
    }

    pub fn with_date(
        year: i32,
        month: u8,
        day: u8,
        weekday: u8,
        hour: u8,
        minute: u8,
        minute_epoch: i64,
    ) -> Self {
        let ct = ClockTime {
            year,
            month: month.clamp(1, 12),
            day: day.clamp(1, 31),
            weekday: weekday % 7,
            hour: hour % 24,
            minute: minute % 60,
            minute_epoch,
        };
        Self {
            current: Mutex::new((ct, minute_epoch * 60)),
        }
    }

    pub fn set(&self, weekday: u8, hour: u8, minute: u8, minute_epoch: i64) {
        let mut g = self.current.lock().unwrap();
        g.0.weekday = weekday % 7;
        g.0.hour = hour % 24;
        g.0.minute = minute % 60;
        g.0.minute_epoch = minute_epoch;
        g.1 = minute_epoch * 60;
    }

    pub fn set_date(
        &self,
        year: i32,
        month: u8,
        day: u8,
        weekday: u8,
        hour: u8,
        minute: u8,
        minute_epoch: i64,
    ) {
        *self.current.lock().unwrap() = (
            ClockTime {
                year,
                month: month.clamp(1, 12),
                day: day.clamp(1, 31),
                weekday: weekday % 7,
                hour: hour % 24,
                minute: minute % 60,
                minute_epoch,
            },
            minute_epoch * 60,
        );
    }

    pub fn set_from_unix_secs(&self, epoch_secs: i64) {
        *self.current.lock().unwrap() = (utc_wall_clock_from_unix_secs(epoch_secs), epoch_secs);
    }

    pub fn advance_secs(&self, delta_secs: i64) {
        let mut g = self.current.lock().unwrap();
        let next = g.1.saturating_add(delta_secs);
        *g = (utc_wall_clock_from_unix_secs(next), next);
    }
}

impl Clock for FakeClock {
    fn now(&self) -> ClockTime {
        self.current.lock().unwrap().0
    }

    fn unix_secs(&self) -> i64 {
        self.current.lock().unwrap().1
    }
}

pub fn clock_time_from_unix_secs(epoch_secs: i64) -> ClockTime {
    utc_wall_clock_from_unix_secs(epoch_secs)
}

pub fn parse_hhmm(raw: &str) -> Option<(u8, u8)> {
    let (h, m) = raw.trim().split_once(':')?;
    let hh = h.trim().parse::<u8>().ok()?;
    let mm = m.trim().parse::<u8>().ok()?;
    (hh < 24 && mm < 60).then_some((hh, mm))
}

/// Strictly parse an ISO date (`YYYY-MM-DD`) validating calendar existence (including leap years).
pub fn parse_iso_date(raw: &str) -> Option<(i32, u8, u8)> {
    let mut parts = raw.trim().split('-');
    let y = parts.next()?.parse::<i32>().ok()?;
    let m = parts.next()?.parse::<u8>().ok()?;
    let d = parts.next()?.parse::<u8>().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let days = days_from_civil(y, m, d);
    (civil_from_days(days) == (y, m, d)).then_some((y, m, d))
}

pub(crate) fn schedule_matches_edge(
    schedule: &QueueScheduleDto,
    time_str: &str,
    now: ClockTime,
) -> bool {
    let Some((hh, mm)) = parse_hhmm(time_str) else {
        return false;
    };
    if now.hour != hh || now.minute != mm {
        return false;
    }
    if !schedule.recurring {
        if let Some(date_str) = schedule
            .one_time_date
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let Some((y, m, d)) = parse_iso_date(date_str) else {
                return false;
            };
            return now.year == y && now.month == m && now.day == d;
        }
    }
    let day_bit = 1u8 << (now.weekday % 7);
    (schedule.days_mask & day_bit) != 0
}

/// Compute the next upcoming Unix timestamp (seconds) when a scheduled queue with
/// `wake_from_sleep == true` and `start_enabled == true` should wake the system.
pub fn compute_next_wake_unix_secs(schedule: &QueueScheduleDto, now: ClockTime) -> Option<i64> {
    if !schedule.wake_from_sleep || !schedule.start_enabled {
        return None;
    }
    let (target_h, target_m) = parse_hhmm(&schedule.start_time)?;
    let now_tod = now.hour as i64 * 60 + now.minute as i64;
    let target_tod = target_h as i64 * 60 + target_m as i64;

    if !schedule.recurring {
        if let Some(date_str) = schedule
            .one_time_date
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let (y, m, d) = parse_iso_date(date_str)?;
            let delta_days =
                days_from_civil(y, m, d) - days_from_civil(now.year, now.month, now.day);
            let delta_mins = delta_days * 1440 + target_tod - now_tod;
            return (delta_mins > 0).then_some((now.minute_epoch + delta_mins) * 60);
        }
    }

    if schedule.days_mask == 0 {
        return None;
    }
    for day_offset in 0..=7i64 {
        let wd = ((now.weekday as i64 + day_offset) % 7) as u8;
        if (schedule.days_mask & (1u8 << wd)) == 0 {
            continue;
        }
        let delta_mins = day_offset * 1440 + target_tod - now_tod;
        if delta_mins > 0 {
            return Some((now.minute_epoch + delta_mins) * 60);
        }
    }
    None
}
