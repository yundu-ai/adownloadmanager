//! ISO/IEC 14496-12 §8.16.3 Segment Index (`sidx`) box parser for DASH `SegmentBase`.

/// Parse inclusive `"start-end"` HTTP byte-range string into `(offset, length)`.
pub fn parse_byte_range_attr(raw: &str) -> Option<(u64, u64)> {
    let (s, e) = raw.trim().split_once('-')?;
    let start = s.trim().parse::<u64>().ok()?;
    let end = e.trim().parse::<u64>().ok()?;
    let len = end.checked_sub(start)?.checked_add(1)?;
    Some((start, len))
}

/// Parse one or more `sidx` boxes and return `(offset, length)` byte ranges for each media subsegment.
///
/// `sidx_range_end_inclusive` is the inclusive byte index of the last byte of the `sidx` range
/// (i.e., `index_offset + index_len - 1`).
pub fn parse_sidx_subsegment_ranges(
    sidx_bytes: &[u8],
    sidx_range_end_inclusive: u64,
) -> Vec<(u64, u64)> {
    let mut ranges = Vec::new();
    if sidx_bytes.is_empty() {
        return ranges;
    }
    let Some(sidx_range_start) =
        sidx_range_end_inclusive.checked_sub((sidx_bytes.len() - 1) as u64)
    else {
        return ranges;
    };
    let mut pos = 0usize;

    while pos + 8 <= sidx_bytes.len() {
        let box_size = u32::from_be_bytes([
            sidx_bytes[pos],
            sidx_bytes[pos + 1],
            sidx_bytes[pos + 2],
            sidx_bytes[pos + 3],
        ]) as usize;
        let Some(box_end) = pos.checked_add(box_size) else {
            break;
        };
        if box_size < 8 || box_end > sidx_bytes.len() {
            break;
        }
        let box_type = &sidx_bytes[pos + 4..pos + 8];
        if box_type == b"sidx" {
            let body = &sidx_bytes[pos + 8..box_end];
            if body.len() >= 24 {
                let version = body[0];
                let (first_offset, mut cursor) = if version == 0 {
                    let fo = u32::from_be_bytes([body[16], body[17], body[18], body[19]]) as u64;
                    (fo, 20usize)
                } else if body.len() >= 32 {
                    let fo = u64::from_be_bytes([
                        body[20], body[21], body[22], body[23], body[24], body[25], body[26],
                        body[27],
                    ]);
                    (fo, 28usize)
                } else {
                    pos = box_end;
                    continue;
                };
                if cursor + 4 <= body.len() {
                    let ref_count = u16::from_be_bytes([body[cursor + 2], body[cursor + 3]]) as usize;
                    cursor += 4;
                    // Per ISO/IEC 14496-12 §8.16.3.3, `first_offset` is relative to the first
                    // byte immediately following this `sidx` box.
                    let Some(anchor) = sidx_range_start.checked_add(box_end as u64) else {
                        break;
                    };
                    let mut byte_offset = anchor.saturating_add(first_offset);
                    for _ in 0..ref_count {
                        if cursor + 12 > body.len() {
                            break;
                        }
                        let w0 = u32::from_be_bytes([
                            body[cursor],
                            body[cursor + 1],
                            body[cursor + 2],
                            body[cursor + 3],
                        ]);
                        let ref_type = (w0 >> 31) & 1;
                        let ref_size = (w0 & 0x7fff_ffff) as u64;
                        if ref_type == 0 && ref_size > 0 {
                            ranges.push((byte_offset, ref_size));
                        }
                        byte_offset = byte_offset.saturating_add(ref_size);
                        cursor += 12;
                    }
                }
            }
        }
        pos = box_end;
    }

    ranges
}

/// Helper to build a valid version-0 `sidx` box (useful in tests and tooling).
pub fn build_sidx_v0_box(track_id: u32, timescale: u32, subsegment_sizes: &[u32]) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(&[0u8; 4]); // version=0, flags=0
    body.extend_from_slice(&track_id.to_be_bytes());
    body.extend_from_slice(&timescale.to_be_bytes());
    body.extend_from_slice(&0u32.to_be_bytes()); // earliest_presentation_time
    body.extend_from_slice(&0u32.to_be_bytes()); // first_offset
    body.extend_from_slice(&0u16.to_be_bytes()); // reserved
    body.extend_from_slice(&(subsegment_sizes.len() as u16).to_be_bytes());
    for &sz in subsegment_sizes {
        body.extend_from_slice(&(sz & 0x7fff_ffff).to_be_bytes());
        body.extend_from_slice(&timescale.to_be_bytes()); // duration = 1s
        body.extend_from_slice(&0x9000_0000u32.to_be_bytes()); // starts_with_SAP
    }
    let total_size = (8 + body.len()) as u32;
    let mut out = Vec::with_capacity(total_size as usize);
    out.extend_from_slice(&total_size.to_be_bytes());
    out.extend_from_slice(b"sidx");
    out.extend_from_slice(&body);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sidx_v0_and_byte_range_attr() {
        assert_eq!(parse_byte_range_attr("0-739"), Some((0, 740)));
        assert_eq!(parse_byte_range_attr("740-900"), Some((740, 161)));
        assert_eq!(parse_byte_range_attr("900-100"), None);

        let sidx = build_sidx_v0_box(1, 1000, &[1024, 2048, 512]);
        let end_incl = 500 + sidx.len() as u64 - 1;
        let ranges = parse_sidx_subsegment_ranges(&sidx, end_incl);
        assert_eq!(
            ranges,
            vec![
                (end_incl + 1, 1024),
                (end_incl + 1 + 1024, 2048),
                (end_incl + 1 + 3072, 512),
            ]
        );
    }

    #[test]
    fn byte_range_overflow_returns_none_and_multibox_sidx_anchors_each_box() {
        assert_eq!(parse_byte_range_attr("0-18446744073709551615"), None);

        // sidx followed by a 16-byte `free` box: first_offset=0 must anchor at byte right after `sidx`.
        let sidx = build_sidx_v0_box(1, 1000, &[500, 600]);
        let sidx_len = sidx.len() as u64;
        let mut combined = sidx.clone();
        combined.extend_from_slice(&16u32.to_be_bytes());
        combined.extend_from_slice(b"free");
        combined.extend_from_slice(&[0u8; 8]);
        let start = 100u64;
        let end_incl = start + combined.len() as u64 - 1;
        let ranges = parse_sidx_subsegment_ranges(&combined, end_incl);
        assert_eq!(
            ranges,
            vec![(start + sidx_len, 500), (start + sidx_len + 500, 600)]
        );

        // Two back-to-back `sidx` boxes: each anchors at its own box end.
        let sidx2 = build_sidx_v0_box(1, 1000, &[300]);
        let mut two = sidx.clone();
        two.extend_from_slice(&sidx2);
        let end_incl2 = start + two.len() as u64 - 1;
        let ranges2 = parse_sidx_subsegment_ranges(&two, end_incl2);
        assert_eq!(
            ranges2,
            vec![
                (start + sidx_len, 500),
                (start + sidx_len + 500, 600),
                (start + two.len() as u64, 300),
            ]
        );
    }
}
