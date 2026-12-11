//! Standard Netscape PAC host functions injected into the embedded Boa JS runtime.

use boa_engine::{js_string, Context, JsArgs, JsResult, JsValue, NativeFunction};
use std::net::Ipv4Addr;
use std::time::{SystemTime, UNIX_EPOCH};

use super::dns::{dns_resolve, my_ip_address};
use super::{
    dns_domain_is, dns_domain_levels, is_in_net, is_plain_host_name, local_host_or_domain_is,
    sh_exp_match,
};

pub(crate) fn register_pac_host_functions(ctx: &mut Context) -> JsResult<()> {
    let fns: [(&str, usize, fn(&JsValue, &[JsValue], &mut Context) -> JsResult<JsValue>); 12] = [
        ("isPlainHostName", 1, js_is_plain_host_name),
        ("dnsDomainIs", 2, js_dns_domain_is),
        ("localHostOrDomainIs", 2, js_local_host_or_domain_is),
        ("isResolvable", 1, js_is_resolvable),
        ("isInNet", 3, js_is_in_net),
        ("dnsResolve", 1, js_dns_resolve),
        ("myIpAddress", 0, js_my_ip_address),
        ("dnsDomainLevels", 1, js_dns_domain_levels),
        ("shExpMatch", 2, js_sh_exp_match),
        ("weekdayRange", 3, js_weekday_range),
        ("dateRange", 7, js_date_range),
        ("timeRange", 7, js_time_range),
    ];

    for (name, arity, ptr) in fns {
        ctx.register_global_builtin_callable(
            js_string!(name),
            arity,
            NativeFunction::from_fn_ptr(ptr),
        )?;
    }
    Ok(())
}

fn arg_to_string(args: &[JsValue], idx: usize, ctx: &mut Context) -> JsResult<String> {
    let val = args.get_or_undefined(idx);
    if val.is_undefined() || val.is_null() {
        return Ok(String::new());
    }
    Ok(val.to_string(ctx)?.to_std_string_escaped())
}

fn js_is_plain_host_name(
    _: &JsValue,
    args: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let host = arg_to_string(args, 0, ctx)?;
    Ok(JsValue::from(is_plain_host_name(&host)))
}

fn js_dns_domain_is(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let host = arg_to_string(args, 0, ctx)?;
    let domain = arg_to_string(args, 1, ctx)?;
    Ok(JsValue::from(dns_domain_is(&host, &domain)))
}

fn js_local_host_or_domain_is(
    _: &JsValue,
    args: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let host = arg_to_string(args, 0, ctx)?;
    let hostdom = arg_to_string(args, 1, ctx)?;
    Ok(JsValue::from(local_host_or_domain_is(&host, &hostdom)))
}

fn js_is_resolvable(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let host = arg_to_string(args, 0, ctx)?;
    Ok(JsValue::from(dns_resolve(&host).is_some()))
}

fn js_is_in_net(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let host_or_ip = arg_to_string(args, 0, ctx)?;
    let pattern = arg_to_string(args, 1, ctx)?;
    let mask = arg_to_string(args, 2, ctx)?;
    let ip = if host_or_ip.parse::<Ipv4Addr>().is_ok() {
        host_or_ip
    } else {
        match dns_resolve(&host_or_ip) {
            Some(resolved) => resolved,
            None => return Ok(JsValue::from(false)),
        }
    };
    Ok(JsValue::from(is_in_net(&ip, &pattern, &mask)))
}

fn js_dns_resolve(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let host = arg_to_string(args, 0, ctx)?;
    match dns_resolve(&host) {
        Some(ip) => Ok(JsValue::from(js_string!(ip))),
        None => Ok(JsValue::null()),
    }
}

fn js_my_ip_address(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::from(js_string!(my_ip_address())))
}

fn js_dns_domain_levels(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let host = arg_to_string(args, 0, ctx)?;
    Ok(JsValue::from(dns_domain_levels(&host) as i32))
}

fn js_sh_exp_match(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let text = arg_to_string(args, 0, ctx)?;
    let shexp = arg_to_string(args, 1, ctx)?;
    Ok(JsValue::from(sh_exp_match(&text, &shexp)))
}

#[derive(Clone, Copy)]
struct CalendarUtc {
    year: i32,
    month: u8,   // 1..=12
    day: u8,     // 1..=31
    weekday: u8, // 0=SUN .. 6=SAT
    hour: u8,    // 0..=23
    min: u8,     // 0..=59
    sec: u8,     // 0..=59
}

fn current_calendar_utc() -> CalendarUtc {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let days = secs.div_euclid(86_400);
    let sod = secs.rem_euclid(86_400) as u32;
    let hour = (sod / 3600) as u8;
    let min = ((sod % 3600) / 60) as u8;
    let sec = (sod % 60) as u8;
    // 1970-01-01 was Thursday (4).
    let weekday = (days + 4).rem_euclid(7) as u8;

    // Howard Hinnant civil-from-days algorithm.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    let year = (y + i64::from(month <= 2)) as i32;

    CalendarUtc {
        year,
        month,
        day,
        weekday,
        hour,
        min,
        sec,
    }
}

fn parse_weekday(s: &str) -> Option<u8> {
    match s.trim().to_ascii_uppercase().as_str() {
        "SUN" => Some(0),
        "MON" => Some(1),
        "TUE" => Some(2),
        "WED" => Some(3),
        "THU" => Some(4),
        "FRI" => Some(5),
        "SAT" => Some(6),
        _ => None,
    }
}

fn parse_month(s: &str) -> Option<u8> {
    match s.trim().to_ascii_uppercase().as_str() {
        "JAN" => Some(1),
        "FEB" => Some(2),
        "MAR" => Some(3),
        "APR" => Some(4),
        "MAY" => Some(5),
        "JUN" => Some(6),
        "JUL" => Some(7),
        "AUG" => Some(8),
        "SEP" => Some(9),
        "OCT" => Some(10),
        "NOV" => Some(11),
        "DEC" => Some(12),
        _ => None,
    }
}

fn in_cyclic_range(val: u32, start: u32, end: u32) -> bool {
    if start <= end {
        val >= start && val <= end
    } else {
        val >= start || val <= end
    }
}

fn strip_trailing_gmt<'a>(args: &'a [JsValue], ctx: &mut Context) -> JsResult<&'a [JsValue]> {
    if let Some(last) = args.last() {
        if let Some(s) = last.as_string() {
            if s.to_std_string_escaped().eq_ignore_ascii_case("GMT") {
                return Ok(&args[..args.len() - 1]);
            }
        }
        if !last.is_undefined() && !last.is_null() {
            let text = last.to_string(ctx)?.to_std_string_escaped();
            if text.eq_ignore_ascii_case("GMT") {
                return Ok(&args[..args.len() - 1]);
            }
        }
    }
    Ok(args)
}

fn js_weekday_range(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let trimmed = strip_trailing_gmt(args, ctx)?;
    if trimmed.is_empty() {
        return Ok(JsValue::from(false));
    }
    let now = current_calendar_utc();
    let Some(wd1) = parse_weekday(&arg_to_string(trimmed, 0, ctx)?) else {
        return Ok(JsValue::from(false));
    };
    let matched = if trimmed.len() >= 2 {
        let Some(wd2) = parse_weekday(&arg_to_string(trimmed, 1, ctx)?) else {
            return Ok(JsValue::from(false));
        };
        in_cyclic_range(u32::from(now.weekday), u32::from(wd1), u32::from(wd2))
    } else {
        now.weekday == wd1
    };
    Ok(JsValue::from(matched))
}

fn js_date_range(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let trimmed = strip_trailing_gmt(args, ctx)?;
    if trimmed.is_empty() {
        return Ok(JsValue::from(false));
    }
    let now = current_calendar_utc();

    let mut days = Vec::new();
    let mut months = Vec::new();
    let mut years = Vec::new();

    for arg in trimmed {
        if let Some(n) = arg.as_number() {
            let v = n as i32;
            if (1..=31).contains(&v) {
                days.push(v as u32);
            } else if v >= 1000 {
                years.push(v);
            }
        } else {
            let s = arg.to_string(ctx)?.to_std_string_escaped();
            if let Some(m) = parse_month(&s) {
                months.push(u32::from(m));
            } else if let Ok(v) = s.trim().parse::<i32>() {
                if (1..=31).contains(&v) {
                    days.push(v as u32);
                } else if v >= 1000 {
                    years.push(v);
                }
            }
        }
    }

    let day_ok = match days.as_slice() {
        [] => true,
        [d] => u32::from(now.day) == *d,
        [d1, d2, ..] => in_cyclic_range(u32::from(now.day), *d1, *d2),
    };
    let month_ok = match months.as_slice() {
        [] => true,
        [m] => u32::from(now.month) == *m,
        [m1, m2, ..] => in_cyclic_range(u32::from(now.month), *m1, *m2),
    };
    let year_ok = match years.as_slice() {
        [] => true,
        [y] => now.year == *y,
        [y1, y2, ..] => now.year >= *y1 && now.year <= *y2,
    };

    Ok(JsValue::from(day_ok && month_ok && year_ok))
}

fn js_time_range(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let trimmed = strip_trailing_gmt(args, ctx)?;
    let mut nums = Vec::with_capacity(trimmed.len());
    for arg in trimmed {
        let n = arg.to_number(ctx)?;
        if !n.is_finite() || n < 0.0 {
            return Ok(JsValue::from(false));
        }
        nums.push(n as u32);
    }

    let now = current_calendar_utc();
    let now_h = u32::from(now.hour);
    let now_hm = now_h * 60 + u32::from(now.min);
    let now_hms = now_hm * 60 + u32::from(now.sec);

    let matched = match nums.as_slice() {
        [h] => now_h == *h,
        [h1, h2] => in_cyclic_range(now_h, *h1, *h2),
        [h1, m1, h2, m2] => in_cyclic_range(now_hm, h1 * 60 + m1, h2 * 60 + m2),
        [h1, m1, s1, h2, m2, s2] => {
            in_cyclic_range(now_hms, h1 * 3600 + m1 * 60 + s1, h2 * 3600 + m2 * 60 + s2)
        }
        _ => false,
    };
    Ok(JsValue::from(matched))
}
