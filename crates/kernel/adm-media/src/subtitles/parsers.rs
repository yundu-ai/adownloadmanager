use serde_json::Value;

use super::xml_ass::{
    clean_cue_text, parse_ass_dialogue, parse_timing_line, parse_ttml, strip_inline_markup,
};
use super::{SubtitleCue, SubtitleError, SubtitleInputFormat};

pub fn detect_subtitle_format(raw: &str, hint: Option<&str>) -> SubtitleInputFormat {
    let h = hint
        .unwrap_or("")
        .trim()
        .trim_start_matches('.')
        .to_ascii_lowercase();
    match h.as_str() {
        "bcc" => return SubtitleInputFormat::BilibiliBcc,
        "json3" | "srv3" => return SubtitleInputFormat::YoutubeJson3,
        "vtt" | "webvtt" | "text/vtt" => return SubtitleInputFormat::WebVtt,
        "srt" | "application/x-subrip" => return SubtitleInputFormat::Srt,
        "ttml" | "dfxp" | "xml" | "application/ttml+xml" => {
            if raw.contains("<tt") || raw.contains("<p ") {
                return SubtitleInputFormat::Ttml;
            }
        }
        "ass" => return SubtitleInputFormat::Ass,
        "ssa" => return SubtitleInputFormat::Ssa,
        _ => {}
    }

    let head = raw.trim_start_matches('\u{feff}').trim_start();
    if head.starts_with("WEBVTT") {
        return SubtitleInputFormat::WebVtt;
    }
    if head.starts_with("[Script Info]")
        || head.contains("\nDialogue:")
        || head.starts_with("Dialogue:")
    {
        return if h == "ssa" {
            SubtitleInputFormat::Ssa
        } else {
            SubtitleInputFormat::Ass
        };
    }
    if head.starts_with('{') {
        if let Ok(val) = serde_json::from_str::<Value>(head) {
            if val.get("body").and_then(Value::as_array).is_some() {
                return SubtitleInputFormat::BilibiliBcc;
            }
            if val.get("events").and_then(Value::as_array).is_some() {
                return SubtitleInputFormat::YoutubeJson3;
            }
        }
    }
    if head.starts_with("<?xml") || head.starts_with("<tt") || head.contains("<tt ") {
        return SubtitleInputFormat::Ttml;
    }
    if head.contains("-->") {
        if head.lines().any(|l| l.contains("-->") && l.contains(',')) {
            return SubtitleInputFormat::Srt;
        }
        return SubtitleInputFormat::WebVtt;
    }
    SubtitleInputFormat::Unknown
}

pub fn parse_subtitle_cues(
    raw: &str,
    format: SubtitleInputFormat,
) -> Result<Vec<SubtitleCue>, SubtitleError> {
    let effective = if format == SubtitleInputFormat::Unknown {
        detect_subtitle_format(raw, None)
    } else {
        format
    };
    match effective {
        SubtitleInputFormat::BilibiliBcc => parse_bilibili_bcc(raw),
        SubtitleInputFormat::YoutubeJson3 => parse_youtube_json3(raw),
        SubtitleInputFormat::WebVtt => parse_vtt_or_srt(raw, true),
        SubtitleInputFormat::Srt => parse_vtt_or_srt(raw, false),
        SubtitleInputFormat::Ttml => parse_ttml(raw),
        SubtitleInputFormat::Ass | SubtitleInputFormat::Ssa => parse_ass_dialogue(raw),
        SubtitleInputFormat::Unknown => Err(SubtitleError::Parse {
            format: "unknown".into(),
            detail: "unable to detect subtitle format".into(),
        }),
    }
}

fn parse_bilibili_bcc(raw: &str) -> Result<Vec<SubtitleCue>, SubtitleError> {
    let val: Value = serde_json::from_str(raw).map_err(|e| SubtitleError::Parse {
        format: "bcc".into(),
        detail: e.to_string(),
    })?;
    let body = val
        .get("body")
        .and_then(Value::as_array)
        .ok_or_else(|| SubtitleError::Parse {
            format: "bcc".into(),
            detail: "missing 'body' array".into(),
        })?;
    let mut cues = Vec::with_capacity(body.len());
    for item in body {
        let from = value_to_f64(item.get("from")).unwrap_or(0.0);
        let to = value_to_f64(item.get("to")).unwrap_or(from + 1.0);
        let content = item
            .get("content")
            .and_then(Value::as_str)
            .map(clean_cue_text)
            .unwrap_or_default();
        if content.is_empty() {
            continue;
        }
        let start_ms = (from.max(0.0) * 1000.0).round() as u64;
        let end_ms = ((to.max(from) * 1000.0).round() as u64).max(start_ms + 1);
        cues.push(SubtitleCue {
            start_ms,
            end_ms,
            text: content,
        });
    }
    Ok(cues)
}

fn parse_youtube_json3(raw: &str) -> Result<Vec<SubtitleCue>, SubtitleError> {
    let val: Value = serde_json::from_str(raw).map_err(|e| SubtitleError::Parse {
        format: "json3".into(),
        detail: e.to_string(),
    })?;
    let events = val
        .get("events")
        .and_then(Value::as_array)
        .ok_or_else(|| SubtitleError::Parse {
            format: "json3".into(),
            detail: "missing 'events' array".into(),
        })?;

    let mut raw_events: Vec<(u64, Option<u64>, String)> = Vec::new();
    for ev in events {
        let Some(start_ms) = ev.get("tStartMs").and_then(Value::as_u64) else {
            continue;
        };
        let dur_ms = ev.get("dDurationMs").and_then(Value::as_u64);
        let Some(segs) = ev.get("segs").and_then(Value::as_array) else {
            continue;
        };
        let mut combined = String::new();
        for seg in segs {
            if let Some(t) = seg.get("utf8").and_then(Value::as_str) {
                combined.push_str(t);
            }
        }
        let text = clean_cue_text(&combined);
        if text.is_empty() {
            continue;
        }
        raw_events.push((start_ms, dur_ms, text));
    }

    let mut cues = Vec::with_capacity(raw_events.len());
    for i in 0..raw_events.len() {
        let (start_ms, dur_ms, ref text) = raw_events[i];
        let end_ms = match dur_ms {
            Some(d) if d > 0 => start_ms.saturating_add(d),
            _ => raw_events
                .get(i + 1)
                .map(|(next_start, _, _)| (*next_start).max(start_ms + 500))
                .unwrap_or(start_ms + 2000),
        };
        cues.push(SubtitleCue {
            start_ms,
            end_ms: end_ms.max(start_ms + 1),
            text: text.clone(),
        });
    }
    Ok(cues)
}

fn parse_vtt_or_srt(raw: &str, is_vtt: bool) -> Result<Vec<SubtitleCue>, SubtitleError> {
    let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
    let mut cues = Vec::new();
    let lines: Vec<&str> = normalized.lines().collect();
    let mut i = 0;

    while i < lines.len() {
        let line = lines[i].trim();
        if line.is_empty()
            || (is_vtt
                && (line.starts_with("WEBVTT")
                    || line.starts_with("Kind:")
                    || line.starts_with("Language:")))
        {
            i += 1;
            continue;
        }
        if is_vtt
            && (line.starts_with("NOTE")
                || line.starts_with("STYLE")
                || line.starts_with("REGION"))
        {
            i += 1;
            while i < lines.len() && !lines[i].trim().is_empty() {
                i += 1;
            }
            continue;
        }

        let timing_line = if line.contains("-->") {
            line
        } else if i + 1 < lines.len() && lines[i + 1].contains("-->") {
            i += 1;
            lines[i].trim()
        } else {
            i += 1;
            continue;
        };

        let Some((start_ms, end_ms)) = parse_timing_line(timing_line) else {
            i += 1;
            continue;
        };
        i += 1;
        let mut text_lines = Vec::new();
        while i < lines.len() && !lines[i].trim().is_empty() {
            let cleaned = strip_inline_markup(lines[i]);
            let trimmed = cleaned.trim();
            if !trimmed.is_empty() {
                text_lines.push(trimmed.to_string());
            }
            i += 1;
        }
        let text = text_lines.join("\n");
        if !text.is_empty() {
            cues.push(SubtitleCue {
                start_ms,
                end_ms: end_ms.max(start_ms + 1),
                text,
            });
        }
    }
    Ok(cues)
}

/// Remove YouTube ASR rolling/flash overlap lines and normalize adjacent cue timestamps.
pub fn deduplicate_rolling_cues(mut cues: Vec<SubtitleCue>) -> Vec<SubtitleCue> {
    cues.sort_by_key(|c| (c.start_ms, c.end_ms));
    let mut out: Vec<SubtitleCue> = Vec::with_capacity(cues.len());

    'cues: for mut cue in cues {
        cue.text = clean_cue_text(&cue.text);
        if cue.text.is_empty() {
            continue;
        }
        if let Some(prev) = out.last_mut() {
            let near = cue.start_ms <= prev.end_ms.saturating_add(250);
            if near {
                loop {
                    if cue.text == prev.text {
                        prev.end_ms = prev.end_ms.max(cue.end_ms);
                        continue 'cues;
                    }
                    let prev_lines: Vec<&str> = prev.text.lines().collect();
                    let cur_lines: Vec<&str> = cue.text.lines().collect();
                    let overlap = find_line_overlap(&prev_lines, &cur_lines);
                    if overlap > 0 {
                        let remaining = &cur_lines[overlap..];
                        if remaining.is_empty() {
                            prev.end_ms = prev.end_ms.max(cue.end_ms);
                            continue 'cues;
                        }
                        cue.text = remaining.join("\n");
                        continue;
                    }
                    if cur_lines.len() == 1
                        && prev_lines.len() == 1
                        && cue.text.starts_with(&prev.text)
                    {
                        let suffix = cue.text[prev.text.len()..].trim();
                        if suffix.is_empty() {
                            prev.end_ms = prev.end_ms.max(cue.end_ms);
                            continue 'cues;
                        }
                        if prev.end_ms.saturating_sub(prev.start_ms) <= 400 {
                            prev.text = cue.text;
                            prev.end_ms = prev.end_ms.max(cue.end_ms);
                            continue 'cues;
                        }
                        cue.text = suffix.to_string();
                        continue;
                    }
                    break;
                }
            }
            for earlier in out.iter_mut().rev() {
                if earlier.start_ms < cue.start_ms && earlier.end_ms > cue.start_ms {
                    earlier.end_ms = cue.start_ms;
                } else if earlier.end_ms <= cue.start_ms {
                    break;
                }
            }
        }
        out.push(cue);
    }
    out
}

fn find_line_overlap(prev: &[&str], cur: &[&str]) -> usize {
    let max_k = prev.len().min(cur.len());
    for k in (1..=max_k).rev() {
        if prev[prev.len() - k..] == cur[..k] {
            return k;
        }
    }
    0
}

fn value_to_f64(v: Option<&Value>) -> Option<f64> {
    let v = v?;
    v.as_f64()
        .or_else(|| v.as_str().and_then(|s| s.parse::<f64>().ok()))
}
