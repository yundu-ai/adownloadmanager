use quick_xml::events::Event;
use quick_xml::Reader;

use super::{SubtitleCue, SubtitleError};

pub(crate) fn parse_ttml(raw: &str) -> Result<Vec<SubtitleCue>, SubtitleError> {
    let mut reader = Reader::from_str(raw);
    reader.config_mut().trim_text(false);
    let mut buf = Vec::new();
    let mut tick_rate: u64 = 10_000_000;
    let mut cues = Vec::new();
    let mut active_p: Option<(u64, u64, String)> = None;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let name = local_tag_name(e.name().as_ref());
                if name == "tt" {
                    for attr in e.attributes().flatten() {
                        if local_tag_name(attr.key.as_ref()) == "tickRate" {
                            if let Ok(v) = attr.normalized_value(quick_xml::XmlVersion::Implicit1_0) {
                                if let Ok(rate) = v.parse::<u64>() {
                                    if rate > 0 {
                                        tick_rate = rate;
                                    }
                                }
                            }
                        }
                    }
                } else if name == "p" {
                    let mut begin = None;
                    let mut end = None;
                    let mut dur = None;
                    for attr in e.attributes().flatten() {
                        let key = local_tag_name(attr.key.as_ref());
                        let Ok(val) = attr.normalized_value(quick_xml::XmlVersion::Implicit1_0) else {
                            continue;
                        };
                        match key.as_str() {
                            "begin" => begin = parse_ttml_time(&val, tick_rate),
                            "end" => end = parse_ttml_time(&val, tick_rate),
                            "dur" => dur = parse_ttml_time(&val, tick_rate),
                            _ => {}
                        }
                    }
                    if let Some(start_ms) = begin {
                        let end_ms = end
                            .or_else(|| dur.map(|d| start_ms.saturating_add(d)))
                            .unwrap_or(start_ms + 2000)
                            .max(start_ms + 1);
                        active_p = Some((start_ms, end_ms, String::new()));
                    }
                } else if name == "br" {
                    if let Some((_, _, ref mut text)) = active_p {
                        text.push('\n');
                    }
                }
            }
            Ok(Event::Empty(ref e)) => {
                if local_tag_name(e.name().as_ref()) == "br" {
                    if let Some((_, _, ref mut text)) = active_p {
                        text.push('\n');
                    }
                }
            }
            Ok(Event::Text(e)) => {
                if let Some((_, _, ref mut text)) = active_p {
                    text.push_str(&e.xml10_content());
                }
            }
            Ok(Event::GeneralRef(e)) => {
                if let Some((_, _, ref mut text)) = active_p {
                    if let Ok(Some(ch)) = e.resolve_char_ref() {
                        text.push(ch);
                    } else if let Some(s) = quick_xml::escape::resolve_xml_entity(e.as_ref()) {
                        text.push_str(s);
                    }
                }
            }
            Ok(Event::CData(e)) => {
                if let Some((_, _, ref mut text)) = active_p {
                    text.push_str(e.as_ref());
                }
            }
            Ok(Event::End(ref e)) => {
                if local_tag_name(e.name().as_ref()) == "p" {
                    if let Some((start_ms, end_ms, text)) = active_p.take() {
                        let cleaned = clean_cue_text(&text);
                        if !cleaned.is_empty() {
                            cues.push(SubtitleCue {
                                start_ms,
                                end_ms,
                                text: cleaned,
                            });
                        }
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(SubtitleError::Parse {
                    format: "ttml".into(),
                    detail: e.to_string(),
                });
            }
            _ => {}
        }
        buf.clear();
    }
    Ok(cues)
}

pub(crate) fn parse_ass_dialogue(raw: &str) -> Result<Vec<SubtitleCue>, SubtitleError> {
    let mut cues = Vec::new();
    for line in raw.lines() {
        let Some(rest) = line.trim_start().strip_prefix("Dialogue:") else {
            continue;
        };
        let parts: Vec<&str> = rest.splitn(10, ',').collect();
        if parts.len() < 10 {
            continue;
        }
        let Some(start_ms) = parse_timestamp_ms(parts[1].trim()) else {
            continue;
        };
        let Some(end_ms) = parse_timestamp_ms(parts[2].trim()) else {
            continue;
        };
        let text = strip_ass_overrides(parts[9])
            .replace("\\N", "\n")
            .replace("\\n", "\n");
        let cleaned = clean_cue_text(&text);
        if !cleaned.is_empty() {
            cues.push(SubtitleCue {
                start_ms,
                end_ms: end_ms.max(start_ms + 1),
                text: cleaned,
            });
        }
    }
    Ok(cues)
}

pub(crate) fn parse_timing_line(line: &str) -> Option<(u64, u64)> {
    let (lhs, rhs) = line.split_once("-->")?;
    let start = parse_timestamp_ms(lhs.trim())?;
    let end_token = rhs.split_whitespace().next()?;
    let end = parse_timestamp_ms(end_token)?;
    Some((start, end))
}

pub(crate) fn parse_timestamp_ms(raw: &str) -> Option<u64> {
    let s = raw.trim().replace(',', ".");
    let parts: Vec<&str> = s.split(':').collect();
    let (h, m, sec_part) = match parts.len() {
        3 => (
            parts[0].parse::<u64>().ok()?,
            parts[1].parse::<u64>().ok()?,
            parts[2],
        ),
        2 => (0, parts[0].parse::<u64>().ok()?, parts[1]),
        _ => return None,
    };
    let (sec, ms) = if let Some((whole, frac)) = sec_part.split_once('.') {
        let s_val = whole.parse::<u64>().ok()?;
        let frac_ms = match frac.len() {
            0 => 0,
            1 => frac.parse::<u64>().ok()? * 100,
            2 => frac.parse::<u64>().ok()? * 10,
            _ => frac[..3].parse::<u64>().ok()?,
        };
        (s_val, frac_ms)
    } else {
        (sec_part.parse::<u64>().ok()?, 0)
    };
    Some(((h * 3600 + m * 60 + sec) * 1000) + ms)
}

fn parse_ttml_time(raw: &str, tick_rate: u64) -> Option<u64> {
    let s = raw.trim();
    if let Some(ms_str) = s.strip_suffix("ms") {
        return ms_str.parse::<f64>().ok().map(|v| v.max(0.0).round() as u64);
    }
    if let Some(sec_str) = s.strip_suffix('s') {
        return sec_str
            .parse::<f64>()
            .ok()
            .map(|v| (v.max(0.0) * 1000.0).round() as u64);
    }
    if let Some(tick_str) = s.strip_suffix('t') {
        let ticks = tick_str.parse::<u64>().ok()?;
        return Some((ticks.saturating_mul(1000)) / tick_rate.max(1));
    }
    parse_timestamp_ms(s)
}

pub(crate) fn strip_inline_markup(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
}

fn strip_ass_overrides(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_brace = false;
    for ch in input.chars() {
        match ch {
            '{' => in_brace = true,
            '}' => in_brace = false,
            _ if !in_brace => out.push(ch),
            _ => {}
        }
    }
    out
}

pub(crate) fn clean_cue_text(raw: &str) -> String {
    raw.replace("\r\n", "\n")
        .replace('\r', "\n")
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn local_tag_name(raw: &str) -> String {
    raw.rsplit(':').next().unwrap_or(raw).to_string()
}
