use serde_json::Value;
use std::io::{BufRead, Write};

use crate::{PluginError, Result};

/// Maximum JSON-RPC payload size accepted or emitted over stdio framing (4 MiB).
pub const MAX_FRAME_BYTES: usize = 4 * 1024 * 1024;
const MAX_HEADER_LINES: usize = 32;
const MAX_HEADER_LINE_BYTES: usize = 8 * 1024;

/// Write a single LSP-style framed JSON-RPC message (`Content-Length: <n>\r\n\r\n<json>`).
pub fn write_frame<W: Write>(writer: &mut W, payload: &Value) -> Result<()> {
    let body = serde_json::to_vec(payload)?;
    if body.len() > MAX_FRAME_BYTES {
        return Err(PluginError::Runtime(format!(
            "sidecar outbound frame size {} exceeds maximum limit of {} bytes",
            body.len(),
            MAX_FRAME_BYTES
        )));
    }
    write!(writer, "Content-Length: {}\r\n\r\n", body.len())?;
    writer.write_all(&body)?;
    writer.flush()?;
    Ok(())
}

/// Read a single LSP-style framed JSON-RPC message. Returns `Ok(None)` on clean EOF before headers.
pub fn read_frame<R: BufRead>(reader: &mut R) -> Result<Option<Value>> {
    let mut content_length: Option<usize> = None;
    let mut saw_any_header = false;
    let mut line_count = 0usize;

    loop {
        let mut line = String::new();
        let n = read_bounded_line(reader, &mut line, MAX_HEADER_LINE_BYTES)?;
        if n == 0 {
            if !saw_any_header {
                return Ok(None);
            }
            return Err(PluginError::Runtime(
                "unexpected EOF while reading sidecar frame headers".to_string(),
            ));
        }

        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            if !saw_any_header {
                return Err(PluginError::Runtime(
                    "malformed sidecar frame: empty header block".to_string(),
                ));
            }
            break;
        }

        saw_any_header = true;
        line_count += 1;
        if line_count > MAX_HEADER_LINES {
            return Err(PluginError::Runtime(format!(
                "sidecar frame exceeded maximum header count ({MAX_HEADER_LINES})"
            )));
        }

        let (name, value) = trimmed.split_once(':').ok_or_else(|| {
            PluginError::Runtime(format!(
                "malformed sidecar frame header (missing ':'): '{trimmed}'"
            ))
        })?;

        if name.trim().eq_ignore_ascii_case("content-length") {
            let parsed = value.trim().parse::<usize>().map_err(|_| {
                PluginError::Runtime(format!(
                    "invalid Content-Length header value: '{}'",
                    value.trim()
                ))
            })?;
            if let Some(prev) = content_length {
                if prev != parsed {
                    return Err(PluginError::Runtime(
                        "conflicting duplicate Content-Length headers in sidecar frame".to_string(),
                    ));
                }
            }
            content_length = Some(parsed);
        }
    }

    let length = content_length.ok_or_else(|| {
        PluginError::Runtime("missing Content-Length header in sidecar frame".to_string())
    })?;
    if length == 0 {
        return Err(PluginError::Runtime(
            "sidecar frame Content-Length must be greater than zero".to_string(),
        ));
    }
    if length > MAX_FRAME_BYTES {
        return Err(PluginError::Runtime(format!(
            "sidecar inbound frame size {length} exceeds maximum limit of {MAX_FRAME_BYTES} bytes"
        )));
    }

    let mut body = vec![0u8; length];
    reader.read_exact(&mut body).map_err(|err| {
        PluginError::Runtime(format!(
            "failed to read sidecar frame body ({length} bytes): {err}"
        ))
    })?;
    let value: Value = serde_json::from_slice(&body)?;
    Ok(Some(value))
}

fn read_bounded_line<R: BufRead>(
    reader: &mut R,
    out: &mut String,
    max_bytes: usize,
) -> Result<usize> {
    let mut total = 0usize;
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            return Ok(total);
        }
        let newline_pos = available.iter().position(|&b| b == b'\n');
        let take = newline_pos.map_or(available.len(), |pos| pos + 1);
        if total + take > max_bytes {
            return Err(PluginError::Runtime(format!(
                "sidecar frame header line exceeded maximum length ({max_bytes} bytes)"
            )));
        }
        let chunk = std::str::from_utf8(&available[..take]).map_err(|err| {
            PluginError::Runtime(format!("non-UTF-8 bytes in sidecar frame header: {err}"))
        })?;
        out.push_str(chunk);
        reader.consume(take);
        total += take;
        if newline_pos.is_some() {
            return Ok(total);
        }
    }
}
