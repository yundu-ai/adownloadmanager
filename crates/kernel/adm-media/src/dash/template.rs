use url::Url;

use super::DashError;

const MAX_DASH_SEGMENTS: usize = 200_000;
const MAX_DASH_FORMAT_WIDTH: usize = 64;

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
        for entry in &tmpl.timeline {
            if let Some(t) = entry.t {
                current_time = t;
            }
            let repeats: u64 = if entry.r < 0 {
                1
            } else {
                (entry.r as u64).checked_add(1).ok_or_else(|| {
                    DashError::Invalid("SegmentTimeline repeat count overflow".into())
                })?
            };
            if repeats > (MAX_DASH_SEGMENTS - segs.len()) as u64 {
                return Err(DashError::Invalid(format!(
                    "DASH segment count exceeds limit ({MAX_DASH_SEGMENTS})"
                )));
            }
            let seg_dur = entry.d as f64 / timescale;
            for _ in 0..repeats {
                let num = tmpl
                    .start_number
                    .checked_add(segs.len() as u64)
                    .ok_or_else(|| DashError::Invalid("DASH segment number overflow".into()))?;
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
            }
        }
    } else if let (Some(dur), Some(total_secs)) = (tmpl.duration, total_duration_secs) {
        let seg_secs = dur as f64 / timescale;
        let count: usize = if seg_secs > 0.0 && total_secs.is_finite() && total_secs >= 0.0 {
            let raw = (total_secs / seg_secs).ceil();
            if !raw.is_finite() || raw > MAX_DASH_SEGMENTS as f64 {
                return Err(DashError::Invalid(format!(
                    "DASH segment count exceeds limit ({MAX_DASH_SEGMENTS})"
                )));
            }
            raw as usize
        } else {
            0
        };
        for i in 0..count as u64 {
            let num = tmpl
                .start_number
                .checked_add(i)
                .ok_or_else(|| DashError::Invalid("DASH segment number overflow".into()))?;
            let time = i
                .checked_mul(dur)
                .ok_or_else(|| DashError::Invalid("DASH segment time overflow".into()))?;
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
                let width = width.min(MAX_DASH_FORMAT_WIDTH);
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
    if !total.is_finite() {
        return None;
    }
    Some(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dash_format_width_is_capped_and_never_ooms() {
        let huge_u64 = substitute_dash_vars(
            "seg_$Number%09999999999999999999d$.m4s",
            "v1",
            1000,
            Some(7),
            None,
        );
        assert!(huge_u64.len() < 128);

        let huge_usize = substitute_dash_vars(
            "seg_$Number%01000000000d$.m4s",
            "v1",
            1000,
            Some(7),
            None,
        );
        assert_eq!(
            huge_usize,
            format!("seg_{:0width$}.m4s", 7, width = MAX_DASH_FORMAT_WIDTH)
        );
    }

    #[test]
    fn parse_iso8601_duration_rejects_non_finite() {
        assert_eq!(parse_iso8601_duration("PT12.5S"), Some(12.5));
        assert_eq!(parse_iso8601_duration("PT1e309S"), None);
    }

    #[test]
    fn expand_segment_template_rejects_adversarial_counts_and_overflows() {
        let base = Url::parse("https://cdn.example.com/dash/stream.mpd").unwrap();

        let huge_r = SegmentTemplateRaw {
            initialization: None,
            media: Some("seg_$Number$.m4s".into()),
            timescale: 1000,
            duration: None,
            start_number: 1,
            timeline: vec![TimelineEntry {
                t: Some(0),
                d: 1000,
                r: i64::MAX,
            }],
        };
        assert!(expand_segment_template(&huge_r, "v1", 1000, None, &base).is_err());

        let num_overflow = SegmentTemplateRaw {
            initialization: None,
            media: Some("seg_$Number$.m4s".into()),
            timescale: 1000,
            duration: None,
            start_number: u64::MAX,
            timeline: vec![TimelineEntry {
                t: Some(0),
                d: 1000,
                r: 1,
            }],
        };
        assert!(expand_segment_template(&num_overflow, "v1", 1000, None, &base).is_err());

        let time_overflow = SegmentTemplateRaw {
            initialization: None,
            media: Some("seg_$Time$.m4s".into()),
            timescale: u64::MAX,
            duration: Some(u64::MAX),
            start_number: 0,
            timeline: Vec::new(),
        };
        assert!(expand_segment_template(&time_overflow, "v1", 1000, Some(3.0), &base).is_err());
    }
}
