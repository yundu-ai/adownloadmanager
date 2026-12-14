use url::Url;

use super::DashError;

#[derive(Debug, Clone, Default)]
pub(crate) struct SegmentTemplateRaw {
    pub initialization: Option<String>,
    pub media: Option<String>,
    pub timescale: u64,
    pub duration: Option<u64>,
    pub start_number: u64,
    pub timeline: Vec<TimelineEntry>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct TimelineEntry {
    pub t: Option<u64>,
    pub d: u64,
    pub r: i64,
}

pub(crate) fn expand_segment_template(
    tmpl: &SegmentTemplateRaw,
    rep_id: &str,
    bandwidth: u64,
    total_duration_secs: Option<f64>,
    base: &Url,
) -> Result<(Option<String>, Vec<String>, Vec<f64>), DashError> {
    let init_url = match &tmpl.initialization {
        Some(init) => {
            let expanded = substitute_dash_vars(init, rep_id, bandwidth, None, None);
            Some(base.join(&expanded)?.to_string())
        }
        None => None,
    };

    let mut segs = Vec::new();
    let mut durs = Vec::new();
    let Some(media_pattern) = &tmpl.media else {
        return Ok((init_url, segs, durs));
    };
    let timescale = tmpl.timescale.max(1) as f64;

    if !tmpl.timeline.is_empty() {
        let mut current_time = 0u64;
        let mut num = tmpl.start_number;
        for entry in &tmpl.timeline {
            if let Some(t) = entry.t {
                current_time = t;
            }
            let repeats = if entry.r < 0 { 1 } else { (entry.r + 1) as u64 };
            let seg_dur = entry.d as f64 / timescale;
            for _ in 0..repeats {
                let rel = substitute_dash_vars(
                    media_pattern,
                    rep_id,
                    bandwidth,
                    Some(num),
                    Some(current_time),
                );
                segs.push(base.join(&rel)?.to_string());
                durs.push(seg_dur);
                current_time = current_time.saturating_add(entry.d);
                num += 1;
            }
        }
    } else if let (Some(dur), Some(total_secs)) = (tmpl.duration, total_duration_secs) {
        let seg_secs = dur as f64 / timescale;
        let count = if seg_secs > 0.0 {
            (total_secs / seg_secs).ceil() as u64
        } else {
            0
        };
        for i in 0..count {
            let num = tmpl.start_number + i;
            let time = i * dur;
            let rel = substitute_dash_vars(
                media_pattern,
                rep_id,
                bandwidth,
                Some(num),
                Some(time),
            );
            segs.push(base.join(&rel)?.to_string());
            durs.push(seg_secs);
        }
    }

    Ok((init_url, segs, durs))
}

fn substitute_dash_vars(
    pattern: &str,
    rep_id: &str,
    bandwidth: u64,
    number: Option<u64>,
    time: Option<u64>,
) -> String {
    let mut out = String::with_capacity(pattern.len() + 16);
    let chars: Vec<char> = pattern.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '$' {
            if let Some(end_rel) = chars[i + 1..].iter().position(|&c| c == '$') {
                let token: String = chars[i + 1..i + 1 + end_rel].iter().collect();
                if token.is_empty() {
                    out.push('$');
                } else if token == "RepresentationID" {
                    out.push_str(rep_id);
                } else if token == "Bandwidth" {
                    out.push_str(&bandwidth.to_string());
                } else if let Some(val) = format_dash_numeric(&token, "Number", number) {
                    out.push_str(&val);
                } else if let Some(val) = format_dash_numeric(&token, "Time", time) {
                    out.push_str(&val);
                } else {
                    out.push('$');
                    out.push_str(&token);
                    out.push('$');
                }
                i += end_rel + 2;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn format_dash_numeric(token: &str, name: &str, val: Option<u64>) -> Option<String> {
    let val = val?;
    if token == name {
        return Some(val.to_string());
    }
    if let Some(fmt) = token.strip_prefix(name) {
        if let Some(width_part) = fmt.strip_prefix("%0").and_then(|s| s.strip_suffix('d')) {
            if let Ok(width) = width_part.parse::<usize>() {
                return Some(format!("{val:0width$}"));
            }
        }
    }
    None
}

/// Parse ISO 8601 duration such as `PT1H2M3.5S`, `PT120S`, or `P0DT0H0M2S`.
pub fn parse_iso8601_duration(s: &str) -> Option<f64> {
    let trimmed = s.trim().strip_prefix('P')?;
    let (date_part, time_part) = match trimmed.split_once('T') {
        Some((d, t)) => (d, Some(t)),
        None => (trimmed, None),
    };
    let mut total = 0.0;
    if !date_part.is_empty() {
        let mut num = String::new();
        for ch in date_part.chars() {
            match ch {
                '0'..='9' | '.' => num.push(ch),
                'D' => {
                    total += num.parse::<f64>().ok()? * 86_400.0;
                    num.clear();
                }
                _ => return None,
            }
        }
    }
    if let Some(rest) = time_part {
        let mut num = String::new();
        for ch in rest.chars() {
            match ch {
                '0'..='9' | '.' => num.push(ch),
                'H' => {
                    total += num.parse::<f64>().ok()? * 3600.0;
                    num.clear();
                }
                'M' => {
                    total += num.parse::<f64>().ok()? * 60.0;
                    num.clear();
                }
                'S' => {
                    total += num.parse::<f64>().ok()?;
                    num.clear();
                }
                _ => return None,
            }
        }
    }
    Some(total)
}
