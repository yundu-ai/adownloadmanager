//! ISO/IEC 14496-12 §8.16.3 Segment Index (`sidx`) box parser for DASH `SegmentBase`.

/// Parse inclusive `"start-end"` HTTP byte-range string into `(offset, length)`.
pub fn parse_byte_range_attr(raw: &str) -> Option<(u64, u64)> {
    let (s, e) = raw.trim().split_once('-')?;
    let start = s.trim().parse::<u64>().ok()?;
    let end = e.trim().parse::<u64>().ok()?;
    if end < start {
        return None;
    }
    Some((start, end - start + 1))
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
    let mut pos = 0usize;

    while pos + 8 <= sidx_bytes.len() {
        let box_size = u32::from_be_bytes([
            sidx_bytes[pos],
            sidx_bytes[pos + 1],
            sidx_bytes[pos + 2],
            sidx_bytes[pos + 3],
        ]) as usize;
        if box_size < 8 || pos + box_size > sidx_bytes.len() {
            break;
        }
        let box_type = &sidx_bytes[pos + 4..pos + 8];
        if box_type == b"sidx" {
            let body = &sidx_bytes[pos + 8..pos + box_size];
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
                    pos += box_size;
                    continue;
                };
                if cursor + 4 <= body.len() {
                    let ref_count = u16::from_be_bytes([body[cursor + 2], body[cursor + 3]]) as usize;
                    cursor += 4;
                    let mut byte_offset = sidx_range_end_inclusive
                        .saturating_add(1)
                        .saturating_add(first_offset);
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
        pos += box_size;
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
}
