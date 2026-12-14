//! Minimal authentic ZIP archive builder & mock servers for Ticket 04 integration tests.

use super::{parse_range, read_http_head, write_range_response};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;
use tokio::time::{sleep, Duration};

pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

pub struct BuiltZip {
    pub bytes: Vec<u8>,
    pub payload_ranges: Vec<(String, u64, u64)>,
}

/// Build a valid uncompressed (Store) multi-entry ZIP archive with exact CRC32, CD, and EOCD.
pub fn build_test_zip(entries: &[(&str, &[u8])]) -> BuiltZip {
    let mut out = Vec::new();
    let mut cd = Vec::new();
    let mut payload_ranges = Vec::new();

    for &(name, data) in entries {
        let local_offset = out.len() as u32;
        let name_bytes = name.as_bytes();
        let checksum = crc32(data);
        let size = data.len() as u32;

        out.extend_from_slice(&[0x50, 0x4b, 0x03, 0x04]);
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0x0800u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&checksum.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name_bytes);

        let payload_start = out.len() as u64;
        out.extend_from_slice(data);
        let payload_end = out.len() as u64;
        if !data.is_empty() {
            payload_ranges.push((name.to_string(), payload_start, payload_end));
        }

        let ext_attr: u32 = if name.ends_with('/') { 0x10 } else { 0 };
        cd.extend_from_slice(&[0x50, 0x4b, 0x01, 0x02]);
        cd.extend_from_slice(&20u16.to_le_bytes());
        cd.extend_from_slice(&20u16.to_le_bytes());
        cd.extend_from_slice(&0x0800u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&checksum.to_le_bytes());
        cd.extend_from_slice(&size.to_le_bytes());
        cd.extend_from_slice(&size.to_le_bytes());
        cd.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&ext_attr.to_le_bytes());
        cd.extend_from_slice(&local_offset.to_le_bytes());
        cd.extend_from_slice(name_bytes);
    }

    let cd_offset = out.len() as u32;
    let cd_size = cd.len() as u32;
    out.extend_from_slice(&cd);

    let count = entries.len() as u16;
    out.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06]);
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());

    BuiltZip {
        bytes: out,
        payload_ranges,
    }
}

/// Spawn a Range server exposing `/bundle.zip`, `/large-cd.zip`, `/not-a-zip.txt`, and `/no-range.zip`,
/// recording every `(path, start, end)` Range request for assertions.
pub async fn spawn_zip_preview_server(
    bundle: Arc<Vec<u8>>,
    large_cd: Arc<Vec<u8>>,
) -> (SocketAddr, Arc<Mutex<Vec<(String, u64, u64)>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let recorded: Arc<Mutex<Vec<(String, u64, u64)>>> = Arc::new(Mutex::new(Vec::new()));
    let sr = recorded.clone();

    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let (b, l, rec) = (bundle.clone(), large_cd.clone(), sr.clone());
            tokio::spawn(async move {
                let Some((req_line, headers)) = read_http_head(&mut sock).await else {
                    return;
                };
                let path = req_line.split_whitespace().nth(1).unwrap_or("/");
                match path {
                    "/bundle.zip" => {
                        let total = b.len() as u64;
                        let (s, e) = parse_range(&headers, total).unwrap_or((0, total - 1));
                        rec.lock().unwrap().push((path.to_string(), s, e));
                        write_range_response(&mut sock, &headers, &b, false).await;
                    }
                    "/large-cd.zip" => {
                        let total = l.len() as u64;
                        let (s, e) = parse_range(&headers, total).unwrap_or((0, total - 1));
                        rec.lock().unwrap().push((path.to_string(), s, e));
                        write_range_response(&mut sock, &headers, &l, false).await;
                    }
                    "/not-a-zip.txt" => {
                        let body = b"plain text file without any zip EOCD structure at all";
                        write_range_response(&mut sock, &headers, body, false).await;
                    }
                    "/no-range.zip" => {
                        let hdr = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            b.len()
                        );
                        let _ = sock.write_all(hdr.as_bytes()).await;
                    }
                    _ => {
                        let _ = sock
                            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                            .await;
                    }
                }
                let _ = sock.shutdown().await;
            });
        }
    });

    (addr, recorded)
}

/// Spawn a Range server with mutable `Last-Modified` and RFC 9110 `If-Range` verification.
pub async fn spawn_mutable_mtime_server(
    data: Arc<Vec<u8>>,
    server_lm: Arc<Mutex<String>>,
) -> (SocketAddr, Arc<Mutex<Vec<(u64, u64, Option<String>)>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let recorded: Arc<Mutex<Vec<(u64, u64, Option<String>)>>> = Arc::new(Mutex::new(Vec::new()));
    let sr = recorded.clone();

    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let (data, lm, ranges) = (data.clone(), server_lm.clone(), sr.clone());
            tokio::spawn(async move {
                let Some((_, headers)) = read_http_head(&mut sock).await else {
                    return;
                };
                let total = data.len() as u64;
                let (start, end) = parse_range(&headers, total).unwrap_or((0, total - 1));
                let if_range = headers.get("if-range").cloned();
                let cur_lm = lm.lock().unwrap().clone();
                let is_probe = start == 0 && end == 0;
                if !is_probe {
                    ranges.lock().unwrap().push((start, end, if_range.clone()));
                }

                if if_range.as_deref().is_some_and(|v| v != cur_lm) {
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nLast-Modified: {cur_lm}\r\nConnection: close\r\n\r\n"
                    );
                    let _ = sock.write_all(hdr.as_bytes()).await;
                    let _ = sock.write_all(&data).await;
                    let _ = sock.shutdown().await;
                    return;
                }

                let slice = &data[start as usize..=end as usize];
                let hdr = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\nLast-Modified: {cur_lm}\r\nConnection: close\r\n\r\n",
                    slice.len()
                );
                if sock.write_all(hdr.as_bytes()).await.is_ok() {
                    for chunk in slice.chunks(16 * 1024) {
                        if !is_probe {
                            sleep(Duration::from_millis(25)).await;
                        }
                        if sock.write_all(chunk).await.is_err() {
                            break;
                        }
                    }
                }
                let _ = sock.shutdown().await;
            });
        }
    });

    (addr, recorded)
}
