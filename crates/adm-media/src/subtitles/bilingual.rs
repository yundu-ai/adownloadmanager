use super::SubtitleCue;

/// Align two subtitle timelines into a single bilingual cue list (`primary\nsecondary`),
/// attaching each secondary cue to its strongest overlapping primary cue and keeping
/// unmatched secondary cues in chronological order.
pub fn merge_bilingual_cues(primary: &[SubtitleCue], secondary: &[SubtitleCue]) -> Vec<SubtitleCue> {
    if primary.is_empty() {
        return secondary.to_vec();
    }
    if secondary.is_empty() {
        return primary.to_vec();
    }

    let mut attached: Vec<Vec<usize>> = vec![Vec::new(); primary.len()];
    let mut unmatched: Vec<SubtitleCue> = Vec::new();

    for (sec_idx, sec) in secondary.iter().enumerate() {
        let mut best_primary = None;
        let mut best_overlap = 0u64;
        for (pri_idx, pri) in primary.iter().enumerate() {
            let ov = overlap_ms(pri.start_ms, pri.end_ms, sec.start_ms, sec.end_ms);
            if ov > best_overlap {
                best_overlap = ov;
                best_primary = Some(pri_idx);
            }
        }
        if let Some(idx) = best_primary {
            attached[idx].push(sec_idx);
        } else {
            unmatched.push(sec.clone());
        }
    }

    let mut merged = Vec::with_capacity(primary.len() + unmatched.len());
    for (idx, pri) in primary.iter().enumerate() {
        let mut text = pri.text.clone();
        let mut end_ms = pri.end_ms;
        if !attached[idx].is_empty() {
            let sec_text: Vec<&str> = attached[idx]
                .iter()
                .map(|&si| secondary[si].text.as_str())
                .collect();
            for &si in &attached[idx] {
                end_ms = end_ms.max(secondary[si].end_ms);
            }
            text.push('\n');
            text.push_str(&sec_text.join("\n"));
        }
        merged.push(SubtitleCue {
            start_ms: pri.start_ms,
            end_ms,
            text,
        });
    }

    merged.extend(unmatched);
    merged.sort_by_key(|c| (c.start_ms, c.end_ms));
    merged
}

fn overlap_ms(a_start: u64, a_end: u64, b_start: u64, b_end: u64) -> u64 {
    let start = a_start.max(b_start);
    let end = a_end.min(b_end);
    end.saturating_sub(start)
}
