#![allow(dead_code)]

pub mod ftp;
pub mod proxy;
pub mod zip;

use adm_core::auth::crypto::sha256_hex;
use reqwest::Certificate;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::ServerConfig;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

/// Test CA cert (valid 2020-2049) signing `TEST_ORIGIN_LEAF_DER`.
pub const TEST_CA_CERT_DER: &[u8] = &[
    48, 130, 1, 60, 48, 129, 228, 160, 3, 2, 1, 2, 2, 1, 1, 48, 10, 6, 8, 42, 134, 72, 206, 61, 4,
    3, 2, 48, 22, 49, 20, 48, 18, 6, 3, 85, 4, 3, 12, 11, 65, 68, 77, 32, 84, 101, 115, 116, 32,
    67, 65, 48, 30, 23, 13, 50, 48, 48, 49, 48, 49, 48, 48, 48, 48, 48, 48, 90, 23, 13, 52, 57, 49,
    50, 51, 49, 50, 51, 53, 57, 53, 57, 90, 48, 22, 49, 20, 48, 18, 6, 3, 85, 4, 3, 12, 11, 65, 68,
    77, 32, 84, 101, 115, 116, 32, 67, 65, 48, 89, 48, 19, 6, 7, 42, 134, 72, 206, 61, 2, 1, 6, 8,
    42, 134, 72, 206, 61, 3, 1, 7, 3, 66, 0, 4, 156, 206, 139, 94, 103, 182, 122, 101, 100, 213,
    33, 69, 174, 84, 250, 19, 229, 147, 51, 203, 153, 95, 155, 147, 71, 98, 112, 179, 32, 23, 103,
    74, 134, 153, 113, 56, 52, 187, 117, 128, 123, 51, 196, 5, 185, 20, 136, 172, 135, 234, 121,
    34, 195, 125, 113, 105, 24, 133, 50, 221, 70, 204, 92, 63, 163, 35, 48, 33, 48, 15, 6, 3, 85,
    29, 19, 1, 1, 255, 4, 5, 48, 3, 1, 1, 255, 48, 14, 6, 3, 85, 29, 15, 1, 1, 255, 4, 4, 3, 2, 1,
    6, 48, 10, 6, 8, 42, 134, 72, 206, 61, 4, 3, 2, 3, 71, 0, 48, 68, 2, 32, 111, 225, 102, 90, 91,
    33, 204, 118, 213, 23, 48, 209, 119, 47, 95, 38, 116, 60, 59, 220, 10, 13, 152, 32, 36, 16, 19,
    71, 142, 14, 113, 228, 2, 32, 111, 191, 246, 27, 215, 207, 96, 95, 98, 77, 176, 221, 227, 70,
    41, 32, 41, 161, 232, 145, 246, 59, 180, 218, 84, 106, 154, 239, 105, 16, 19, 82,
];

/// End-entity leaf ECDSA X.509 cert (valid 2020-2049, SAN `DNS:origin.test, DNS:https.test, IP:127.0.0.1`).
pub const TEST_ORIGIN_CERT_DER: &[u8] = &[
    48, 130, 1, 122, 48, 130, 1, 32, 160, 3, 2, 1, 2, 2, 1, 2, 48, 10, 6, 8, 42, 134, 72, 206, 61,
    4, 3, 2, 48, 22, 49, 20, 48, 18, 6, 3, 85, 4, 3, 12, 11, 65, 68, 77, 32, 84, 101, 115, 116, 32,
    67, 65, 48, 30, 23, 13, 50, 48, 48, 49, 48, 49, 48, 48, 48, 48, 48, 48, 90, 23, 13, 52, 57, 49,
    50, 51, 49, 50, 51, 53, 57, 53, 57, 90, 48, 22, 49, 20, 48, 18, 6, 3, 85, 4, 3, 12, 11, 111,
    114, 105, 103, 105, 110, 46, 116, 101, 115, 116, 48, 89, 48, 19, 6, 7, 42, 134, 72, 206, 61, 2,
    1, 6, 8, 42, 134, 72, 206, 61, 3, 1, 7, 3, 66, 0, 4, 159, 105, 4, 106, 113, 181, 49, 120, 252,
    95, 38, 67, 131, 101, 46, 107, 119, 238, 72, 247, 124, 138, 64, 246, 231, 178, 245, 27, 141,
    66, 54, 62, 36, 63, 105, 83, 178, 20, 152, 40, 210, 12, 113, 169, 130, 11, 24, 156, 9, 250, 1,
    240, 219, 230, 227, 52, 49, 84, 8, 60, 164, 0, 120, 166, 163, 95, 48, 93, 48, 40, 6, 3, 85, 29,
    17, 4, 33, 48, 31, 130, 11, 111, 114, 105, 103, 105, 110, 46, 116, 101, 115, 116, 130, 10, 104,
    116, 116, 112, 115, 46, 116, 101, 115, 116, 135, 4, 127, 0, 0, 1, 48, 12, 6, 3, 85, 29, 19, 1,
    1, 255, 4, 2, 48, 0, 48, 14, 6, 3, 85, 29, 15, 1, 1, 255, 4, 4, 3, 2, 7, 128, 48, 19, 6, 3, 85,
    29, 37, 4, 12, 48, 10, 6, 8, 43, 6, 1, 5, 5, 7, 3, 1, 48, 10, 6, 8, 42, 134, 72, 206, 61, 4, 3,
    2, 3, 72, 0, 48, 69, 2, 32, 16, 0, 54, 13, 95, 249, 234, 245, 24, 113, 87, 108, 124, 198, 241,
    215, 8, 164, 77, 96, 159, 11, 249, 35, 218, 159, 79, 215, 32, 219, 92, 52, 2, 33, 0, 181, 166,
    189, 103, 137, 14, 105, 26, 166, 251, 199, 206, 48, 93, 197, 189, 218, 124, 79, 212, 243, 226,
    77, 151, 30, 190, 38, 88, 3, 149, 117, 210,
];

pub const TEST_ORIGIN_KEY_DER: &[u8] = &[
    48, 129, 135, 2, 1, 0, 48, 19, 6, 7, 42, 134, 72, 206, 61, 2, 1, 6, 8, 42, 134, 72, 206, 61, 3,
    1, 7, 4, 109, 48, 107, 2, 1, 1, 4, 32, 187, 224, 82, 97, 239, 59, 51, 183, 169, 255, 148, 119,
    255, 85, 250, 42, 121, 43, 185, 225, 196, 226, 35, 59, 55, 7, 152, 77, 214, 25, 20, 92, 161,
    68, 3, 66, 0, 4, 159, 105, 4, 106, 113, 181, 49, 120, 252, 95, 38, 67, 131, 101, 46, 107, 119,
    238, 72, 247, 124, 138, 64, 246, 231, 178, 245, 27, 141, 66, 54, 62, 36, 63, 105, 83, 178, 20,
    152, 40, 210, 12, 113, 169, 130, 11, 24, 156, 9, 250, 1, 240, 219, 230, 227, 52, 49, 84, 8, 60,
    164, 0, 120, 166,
];

pub fn test_root_certificate() -> Certificate {
    Certificate::from_der(TEST_CA_CERT_DER).unwrap()
}

pub fn make_payload(seed: u8, len: usize) -> Vec<u8> {
    (0..len)
        .map(|i| ((i.wrapping_mul(31) + seed as usize) % 251) as u8)
        .collect()
}

pub fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("adm_t2_05_{tag}_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub async fn reserve_dead_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    listener.local_addr().unwrap().port()
}

pub async fn read_http_head<S: AsyncRead + Unpin>(
    stream: &mut S,
) -> Option<(String, HashMap<String, String>)> {
    let mut raw = Vec::with_capacity(1024);
    let mut b = [0u8; 1];
    while raw.len() < 32 * 1024 {
        let n = stream.read(&mut b).await.ok()?;
        if n == 0 {
            return None;
        }
        raw.push(b[0]);
        if raw.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    if !raw.ends_with(b"\r\n\r\n") {
        return None;
    }
    let head = String::from_utf8_lossy(&raw[..raw.len() - 4]);
    let mut lines = head.split("\r\n");
    let req_line = lines.next()?.to_string();
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    Some((req_line, headers))
}

pub fn parse_range(headers: &HashMap<String, String>, total: u64) -> Option<(u64, u64)> {
    let raw = headers.get("range")?.strip_prefix("bytes=")?;
    let (s, e) = raw.split_once('-')?;
    let start = s.parse::<u64>().ok()?;
    let end = if e.is_empty() {
        total - 1
    } else {
        e.parse::<u64>().ok()?.min(total - 1)
    };
    Some((start, end))
}

pub async fn write_range_response<S: AsyncWrite + Unpin>(
    sock: &mut S,
    headers: &HashMap<String, String>,
    data: &[u8],
    keep_alive: bool,
) {
    let total = data.len() as u64;
    let conn = if keep_alive { "keep-alive" } else { "close" };
    if let Some((start, end)) = parse_range(headers, total) {
        let slice = &data[start as usize..=end as usize];
        let hdr = format!(
            "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\nConnection: {conn}\r\n\r\n",
            slice.len()
        );
        let _ = sock.write_all(hdr.as_bytes()).await;
        let _ = sock.write_all(slice).await;
    } else {
        let hdr = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nAccept-Ranges: bytes\r\nConnection: {conn}\r\n\r\n"
        );
        let _ = sock.write_all(hdr.as_bytes()).await;
        let _ = sock.write_all(data).await;
    }
}

pub async fn spawn_range_http_server(payload: Vec<u8>) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let payload = Arc::new(payload);
    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let data = payload.clone();
            tokio::spawn(async move {
                if let Some((_, headers)) = read_http_head(&mut sock).await {
                    write_range_response(&mut sock, &headers, &data, false).await;
                }
            });
        }
    });
    addr
}

pub async fn spawn_range_https_server(payload: Vec<u8>) -> SocketAddr {
    let cert = CertificateDer::from(TEST_ORIGIN_CERT_DER.to_vec());
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(TEST_ORIGIN_KEY_DER.to_vec()));
    let srv_cfg = Arc::new(
        ServerConfig::builder_with_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![cert], key)
            .unwrap(),
    );
    let acceptor = TlsAcceptor::from(srv_cfg);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let payload = Arc::new(payload);

    tokio::spawn(async move {
        while let Ok((sock, _)) = listener.accept().await {
            let acceptor = acceptor.clone();
            let data = payload.clone();
            tokio::spawn(async move {
                let Ok(mut tls) = acceptor.accept(sock).await else {
                    return;
                };
                if let Some((_, headers)) = read_http_head(&mut tls).await {
                    write_range_response(&mut tls, &headers, &data, false).await;
                    let _ = tls.shutdown().await;
                }
            });
        }
    });
    addr
}

/// Spawn an HTTP origin server enforcing RFC 7616 SHA-256 Digest with UTF-8 `username*=UTF-8''...`.
pub async fn spawn_utf8_digest_server(
    payload: Vec<u8>,
    expected_user: &str,
    expected_pass: &str,
    expected_encoded_user: &str,
) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let payload = Arc::new(payload);
    let user = expected_user.to_string();
    let pass = expected_pass.to_string();
    let encoded_user = expected_encoded_user.to_string();
    let realm = "utf8-realm";
    let nonce = "utf8nonce99887766";

    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let data = payload.clone();
            let user = user.clone();
            let pass = pass.clone();
            let encoded_user = encoded_user.clone();
            tokio::spawn(async move {
                let Some((req_line, headers)) = read_http_head(&mut sock).await else {
                    return;
                };
                let method = req_line.split_whitespace().next().unwrap_or("GET");
                let uri = req_line.split_whitespace().nth(1).unwrap_or("/");
                let ok = headers
                    .get("authorization")
                    .and_then(|h| h.strip_prefix("Digest "))
                    .map(|p| {
                        let kv = proxy::parse_kv_params(p);
                        let ha1 = sha256_hex(format!("{user}:{realm}:{pass}").as_bytes());
                        let ha2 = sha256_hex(format!("{method}:{uri}").as_bytes());
                        let nc = kv.get("nc").map(String::as_str).unwrap_or("");
                        let cnonce = kv.get("cnonce").map(String::as_str).unwrap_or("");
                        let expected = sha256_hex(
                            format!("{ha1}:{nonce}:{nc}:{cnonce}:auth:{ha2}").as_bytes(),
                        );
                        kv.get("username*").map(String::as_str) == Some(encoded_user.as_str())
                            && !kv.contains_key("username")
                            && kv.get("response").map(String::as_str) == Some(expected.as_str())
                    })
                    .unwrap_or(false);

                if !ok {
                    let resp = format!(
                        "HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Digest realm=\"{realm}\", qop=\"auth\", algorithm=SHA-256, nonce=\"{nonce}\", charset=UTF-8\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                    return;
                }
                write_range_response(&mut sock, &headers, &data, false).await;
            });
        }
    });
    addr
}
