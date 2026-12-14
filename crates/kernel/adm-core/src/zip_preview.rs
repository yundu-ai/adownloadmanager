//! Remote ZIP archive directory preview via targeted tail HTTP `Range` requests.
//!
//! Reads ONLY the archive tail (up to 65,557 bytes) to locate End of Central Directory (EOCD),
//! optionally resolves ZIP64 EOCD Locator + ZIP64 EOCD, and fetches the Central Directory
//! (performing at most one extra Range request if the CD extends before the initial tail window).
//! Compressed file payloads are NEVER downloaded.

use reqwest::header::{HeaderMap, HeaderValue, ACCEPT_ENCODING, RANGE};
use reqwest::{Client, Method, StatusCode};
use serde::{Deserialize, Serialize};
use tokio::time::Duration;

use crate::auth::HttpAuth;
use crate::cookie_jar::TaskCookieJar;
use crate::error::{AdmError, Result};
use crate::probe::{probe_request_with_options, send_with_redirects_and_cookies, ProbeInfo};
use crate::proxy::session::HttpTransport;

const EOCD_SIG: [u8; 4] = [0x50, 0x4b, 0x05, 0x06];
const ZIP64_LOCATOR_SIG: [u8; 4] = [0x50, 0x4b, 0x06, 0x07];
const ZIP64_EOCD_SIG: [u8; 4] = [0x50, 0x4b, 0x06, 0x06];
const CD_FILE_HEADER_SIG: [u8; 4] = [0x50, 0x4b, 0x01, 0x02];

const MIN_EOCD_LEN: usize = 22;
const ZIP64_LOCATOR_LEN: usize = 20;
const ZIP64_EOCD_MIN_LEN: usize = 56;
const CD_HEADER_FIXED_LEN: usize = 46;

/// 22-byte minimum EOCD + 65,535-byte maximum ZIP archive comment.
pub const TAIL_FETCH_WINDOW: u64 = 65_557;
/// Defensive upper bound on Central Directory allocation (64 MiB).
pub const MAX_CENTRAL_DIR_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZipEntryInfo {
    pub path: String,
    pub compressed_size: u64,
    pub uncompressed_size: u64,
    pub is_dir: bool,
    pub crc32: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteZipPreview {
    pub final_url: String,
    pub total_archive_bytes: u64,
    pub entries: Vec<ZipEntryInfo>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct EocdLocation {
    total_entries: u64,
    cd_size: u64,
    cd_offset: u64,
    zip64_eocd_offset: Option<u64>,
    needs_zip64: bool,
}

struct RangeCtx<'a> {
    client: &'a Client,
    url: &'a str,
    headers: &'a HeaderMap,
    auth: Option<&'a HttpAuth>,
    proxy_auth: Option<&'a HttpAuth>,
    proxy_url_no_auth: Option<&'a str>,
    timeout: Option<Duration>,
    cookie_jar: &'a TaskCookieJar,
}

impl<'a> RangeCtx<'a> {
    async fn fetch_exact(&self, start: u64, end: u64) -> Result<Vec<u8>> {
        let mut headers = self.headers.clone();
        headers.insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));
        let range_str = format!("bytes={start}-{end}");
        headers.insert(
            RANGE,
            HeaderValue::from_str(&range_str).map_err(|e| AdmError::Protocol(e.to_string()))?,
        );

        let (resolved_url, resp) = send_with_redirects_and_cookies(
            self.client,
            &Method::GET,
            self.url,
            &headers,
            None,
            self.auth,
            self.proxy_auth,
            self.proxy_url_no_auth,
            self.timeout,
            Some(self.cookie_jar),
        )
        .await?;

        if resp.status() != StatusCode::PARTIAL_CONTENT {
            return Err(AdmError::Protocol(format!(
                "expected HTTP 206 Partial Content for ZIP preview range {range_str}, got {} from {}",
                resp.status().as_u16(),
                resolved_url
            )));
        }

        let expected_len = (end - start + 1) as usize;
        let bytes = resp.bytes().await?;
        if bytes.len() < expected_len {
            return Err(AdmError::Protocol(format!(
                "truncated ZIP preview range response: expected {expected_len} bytes, got {}",
                bytes.len()
            )));
        }
        Ok(bytes[..expected_len].to_vec())
    }
}

/// Preview entries of a remote ZIP archive using only HTTP Range tail requests.
pub async fn preview_remote_zip(
    client: &Client,
    url: &str,
    extra_headers: &HeaderMap,
    auth: Option<&HttpAuth>,
    timeout: Option<Duration>,
) -> Result<RemoteZipPreview> {
    let cookie_jar = TaskCookieJar::new();
    let outcome = probe_request_with_options(
        client,
        url,
        &Method::GET,
        None,
        extra_headers,
        auth,
        None,
        None,
        timeout,
        Some(&cookie_jar),
        None,
        None,
    )
    .await?;
    drop(outcome.single_stream_response);
    let ctx = RangeCtx {
        client,
        url: &outcome.info.final_url,
        headers: extra_headers,
        auth,
        proxy_auth: None,
        proxy_url_no_auth: None,
        timeout,
        cookie_jar: &cookie_jar,
    };
    preview_with_ctx(&ctx, &outcome.info).await
}

pub(crate) async fn preview_remote_zip_on_transport(
    transport: &HttpTransport,
    probe: ProbeInfo,
    extra_headers: &HeaderMap,
    auth: Option<&HttpAuth>,
    timeout: Option<Duration>,
    cookie_jar: &TaskCookieJar,
) -> Result<RemoteZipPreview> {
    let ctx = RangeCtx {
        client: &transport.client,
        url: &probe.final_url,
        headers: extra_headers,
        auth,
        proxy_auth: transport.proxy_auth.as_ref(),
        proxy_url_no_auth: transport.proxy_url_no_auth.as_deref(),
        timeout,
        cookie_jar,
    };
    preview_with_ctx(&ctx, &probe).await
}

async fn preview_with_ctx(ctx: &RangeCtx<'_>, probe: &ProbeInfo) -> Result<RemoteZipPreview> {
    if !probe.supports_range {
        return Err(AdmError::Protocol(
            "remote server does not support HTTP Range requests required for ZIP preview".into(),
        ));
    }
    let total_size = probe.total_size.ok_or_else(|| {
        AdmError::Protocol("remote server did not report total archive size for ZIP preview".into())
    })?;
    if total_size < MIN_EOCD_LEN as u64 {
        return Err(AdmError::Protocol(
            "remote file is too small to be a valid ZIP archive".into(),
        ));
    }

    let tail_len = total_size.min(TAIL_FETCH_WINDOW);
    let tail_start = total_size - tail_len;
    let tail_bytes = ctx.fetch_exact(tail_start, total_size - 1).await?;
    let mut loc = locate_eocd(&tail_bytes)?;

    if let Some(z64_offset) = loc.zip64_eocd_offset {
        let z64_end = z64_offset
            .checked_add(ZIP64_EOCD_MIN_LEN as u64)
            .ok_or_else(|| AdmError::Protocol("ZIP64 EOCD offset overflow".into()))?;
        if z64_end <= total_size {
            let z64_bytes =
                if z64_offset >= tail_start && z64_end <= tail_start + tail_bytes.len() as u64 {
                    let s = (z64_offset - tail_start) as usize;
                    tail_bytes[s..s + ZIP64_EOCD_MIN_LEN].to_vec()
                } else {
                    ctx.fetch_exact(z64_offset, z64_end - 1).await?
                };
            let (entries, cd_size, cd_offset) = parse_zip64_eocd(&z64_bytes)?;
            loc.total_entries = entries;
            loc.cd_size = cd_size;
            loc.cd_offset = cd_offset;
        } else if loc.needs_zip64 {
            return Err(AdmError::Protocol(
                "invalid ZIP64 EOCD offset beyond archive size".into(),
            ));
        }
    } else if loc.needs_zip64 {
        return Err(AdmError::Protocol(
            "ZIP64 archive is missing ZIP64 End of Central Directory locator".into(),
        ));
    }

    if loc.cd_size > MAX_CENTRAL_DIR_BYTES {
        return Err(AdmError::Protocol(format!(
            "ZIP Central Directory size ({} bytes) exceeds safety limit",
            loc.cd_size
        )));
    }
    let cd_end = loc
        .cd_offset
        .checked_add(loc.cd_size)
        .ok_or_else(|| AdmError::Protocol("ZIP Central Directory range overflow".into()))?;
    if cd_end > total_size {
        return Err(AdmError::Protocol(
            "invalid ZIP Central Directory bounds beyond archive size".into(),
        ));
    }

    let entries = if loc.cd_size == 0 {
        Vec::new()
    } else if loc.cd_offset >= tail_start && cd_end <= tail_start + tail_bytes.len() as u64 {
        let s = (loc.cd_offset - tail_start) as usize;
        let e = (cd_end - tail_start) as usize;
        parse_central_directory(&tail_bytes[s..e], Some(loc.total_entries))?
    } else {
        let cd_bytes = ctx.fetch_exact(loc.cd_offset, cd_end - 1).await?;
        parse_central_directory(&cd_bytes, Some(loc.total_entries))?
    };

    Ok(RemoteZipPreview {
        final_url: probe.final_url.clone(),
        total_archive_bytes: total_size,
        entries,
    })
}

fn locate_eocd(tail: &[u8]) -> Result<EocdLocation> {
    if tail.len() < MIN_EOCD_LEN {
        return Err(AdmError::Protocol(
            "remote file is not a valid ZIP archive (tail shorter than EOCD)".into(),
        ));
    }

    let mut pos = tail.len() - MIN_EOCD_LEN;
    loop {
        if tail[pos..pos + 4] == EOCD_SIG {
            let comment_len = read_u16(tail, pos + 20) as usize;
            if pos + MIN_EOCD_LEN + comment_len == tail.len() {
                let entries_16 = read_u16(tail, pos + 10);
                let cd_size_32 = read_u32(tail, pos + 12);
                let cd_offset_32 = read_u32(tail, pos + 16);
                let needs_zip64 = entries_16 == 0xFFFF
                    || cd_size_32 == 0xFFFF_FFFF
                    || cd_offset_32 == 0xFFFF_FFFF;

                let zip64_eocd_offset = if pos >= ZIP64_LOCATOR_LEN
                    && tail[pos - ZIP64_LOCATOR_LEN..pos - ZIP64_LOCATOR_LEN + 4]
                        == ZIP64_LOCATOR_SIG
                {
                    Some(read_u64(tail, pos - ZIP64_LOCATOR_LEN + 8))
                } else {
                    None
                };

                return Ok(EocdLocation {
                    total_entries: entries_16 as u64,
                    cd_size: cd_size_32 as u64,
                    cd_offset: cd_offset_32 as u64,
                    zip64_eocd_offset,
                    needs_zip64,
                });
            }
        }
        if pos == 0 {
            break;
        }
        pos -= 1;
    }

    Err(AdmError::Protocol(
        "remote file is not a valid ZIP archive (End of Central Directory signature not found)"
            .into(),
    ))
}

fn parse_zip64_eocd(buf: &[u8]) -> Result<(u64, u64, u64)> {
    if buf.len() < ZIP64_EOCD_MIN_LEN || buf[0..4] != ZIP64_EOCD_SIG {
        return Err(AdmError::Protocol(
            "invalid ZIP64 End of Central Directory record".into(),
        ));
    }
    Ok((read_u64(buf, 32), read_u64(buf, 40), read_u64(buf, 48)))
}

/// Parse all Central Directory File Headers (`0x02014b50`) from raw Central Directory bytes.
pub fn parse_central_directory(
    cd: &[u8],
    expected_entries: Option<u64>,
) -> Result<Vec<ZipEntryInfo>> {
    let cap = expected_entries.unwrap_or(0).min(10_000) as usize;
    let mut entries = Vec::with_capacity(cap);
    let mut cursor = 0usize;

    while cursor < cd.len() {
        if expected_entries.is_some_and(|limit| entries.len() as u64 >= limit) {
            break;
        }
        if cursor + CD_HEADER_FIXED_LEN > cd.len() {
            return Err(AdmError::Protocol(
                "truncated ZIP Central Directory file header".into(),
            ));
        }
        if cd[cursor..cursor + 4] != CD_FILE_HEADER_SIG {
            return Err(AdmError::Protocol(
                "invalid ZIP Central Directory file header signature".into(),
            ));
        }

        let crc32 = read_u32(cd, cursor + 16);
        let comp_32 = read_u32(cd, cursor + 20);
        let uncomp_32 = read_u32(cd, cursor + 24);
        let name_len = read_u16(cd, cursor + 28) as usize;
        let extra_len = read_u16(cd, cursor + 30) as usize;
        let comment_len = read_u16(cd, cursor + 32) as usize;
        let ext_attr = read_u32(cd, cursor + 38);

        let name_start = cursor + CD_HEADER_FIXED_LEN;
        let extra_start = name_start + name_len;
        let next_cursor = extra_start + extra_len + comment_len;
        if next_cursor > cd.len() {
            return Err(AdmError::Protocol(
                "ZIP Central Directory entry extends past directory bounds".into(),
            ));
        }

        let path = String::from_utf8_lossy(&cd[name_start..extra_start]).into_owned();
        let extra = &cd[extra_start..extra_start + extra_len];

        let mut compressed_size = comp_32 as u64;
        let mut uncompressed_size = uncomp_32 as u64;
        if comp_32 == 0xFFFF_FFFF || uncomp_32 == 0xFFFF_FFFF {
            apply_zip64_extra(
                extra,
                uncomp_32 == 0xFFFF_FFFF,
                comp_32 == 0xFFFF_FFFF,
                &mut uncompressed_size,
                &mut compressed_size,
            );
        }

        let is_dir = path.ends_with('/')
            || ((ext_attr & 0x10) != 0 && uncompressed_size == 0 && compressed_size == 0);

        entries.push(ZipEntryInfo {
            path,
            compressed_size,
            uncompressed_size,
            is_dir,
            crc32,
        });
        cursor = next_cursor;
    }

    Ok(entries)
}

fn apply_zip64_extra(
    extra: &[u8],
    need_uncomp: bool,
    need_comp: bool,
    uncompressed_size: &mut u64,
    compressed_size: &mut u64,
) {
    let mut pos = 0usize;
    while pos + 4 <= extra.len() {
        let header_id = read_u16(extra, pos);
        let data_size = read_u16(extra, pos + 2) as usize;
        let data_start = pos + 4;
        let data_end = data_start + data_size;
        if data_end > extra.len() {
            break;
        }
        if header_id == 0x0001 {
            let mut cur = data_start;
            if need_uncomp && cur + 8 <= data_end {
                *uncompressed_size = read_u64(extra, cur);
                cur += 8;
            }
            if need_comp && cur + 8 <= data_end {
                *compressed_size = read_u64(extra, cur);
            }
            break;
        }
        pos = data_end;
    }
}

fn read_u16(buf: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([buf[off], buf[off + 1]])
}

fn read_u32(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

fn read_u64(buf: &[u8], off: usize) -> u64 {
    u64::from_le_bytes([
        buf[off],
        buf[off + 1],
        buf[off + 2],
        buf[off + 3],
        buf[off + 4],
        buf[off + 5],
        buf[off + 6],
        buf[off + 7],
    ])
}

#[cfg(test)]
#[path = "zip_preview_tests.rs"]
mod tests;
