use adm_core::auth::crypto::{base64_decode, base64_encode, hmac_md5, md4, sha256_hex};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use super::{read_http_head, write_range_response};

#[derive(Clone)]
pub enum MockProxyAuth {
    None,
    DigestSha256 {
        realm: String,
        nonce: String,
        user: String,
        pass: String,
    },
    NtlmV2 {
        user: String,
        pass: String,
        domain: String,
    },
}

pub struct MockProxyStats {
    pub requests: AtomicUsize,
    pub challenges_407: AtomicUsize,
    pub authed_requests: AtomicUsize,
}

impl MockProxyStats {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            requests: AtomicUsize::new(0),
            challenges_407: AtomicUsize::new(0),
            authed_requests: AtomicUsize::new(0),
        })
    }
}

/// Spawn a mock HTTP/CONNECT proxy supporting no-auth, 407 SHA-256 Digest, and 407 NTLMv2.
///
/// - Plain HTTP requests serve `http_payload` directly (honoring `Range`).
/// - `CONNECT host:port` dials `connect_override.unwrap_or(host:port)` and tunnels bidirectionally.
pub async fn spawn_mock_http_proxy(
    auth: MockProxyAuth,
    http_payload: Option<Vec<u8>>,
    connect_override: Option<SocketAddr>,
) -> (SocketAddr, Arc<MockProxyStats>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let stats = MockProxyStats::new();
    let payload = http_payload.map(Arc::new);

    let srv_stats = stats.clone();
    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let auth = auth.clone();
            let stats = srv_stats.clone();
            let payload = payload.clone();
            tokio::spawn(async move {
                let mut ntlm_stage: u8 = 0; // 0=init, 1=sent_type2, 2=authed
                let server_chal: [u8; 8] = [0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88];

                loop {
                    let Some((req_line, headers)) = read_http_head(&mut sock).await else {
                        break;
                    };
                    stats.requests.fetch_add(1, Ordering::SeqCst);
                    let mut parts = req_line.split_whitespace();
                    let method = parts.next().unwrap_or("");
                    let target = parts.next().unwrap_or("");

                    match &auth {
                        MockProxyAuth::None => {
                            stats.authed_requests.fetch_add(1, Ordering::SeqCst);
                        }
                        MockProxyAuth::DigestSha256 {
                            realm,
                            nonce,
                            user,
                            pass,
                        } => {
                            let valid = headers
                                .get("proxy-authorization")
                                .and_then(|v| v.strip_prefix("Digest "))
                                .map(|p| {
                                    verify_digest_sha256(p, method, target, realm, nonce, user, pass)
                                })
                                .unwrap_or(false);
                            if !valid {
                                stats.challenges_407.fetch_add(1, Ordering::SeqCst);
                                let resp = format!(
                                    "HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Digest realm=\"{realm}\", qop=\"auth\", algorithm=SHA-256, nonce=\"{nonce}\", opaque=\"proxyop\"\r\nContent-Length: 0\r\nProxy-Connection: Keep-Alive\r\n\r\n"
                                );
                                if sock.write_all(resp.as_bytes()).await.is_err() {
                                    break;
                                }
                                continue;
                            }
                            stats.authed_requests.fetch_add(1, Ordering::SeqCst);
                        }
                        MockProxyAuth::NtlmV2 { user, pass, domain } => {
                            if ntlm_stage != 2 {
                                let pauth = headers
                                    .get("proxy-authorization")
                                    .and_then(|v| v.strip_prefix("NTLM "))
                                    .map(str::trim);
                                match (ntlm_stage, pauth) {
                                    (0, None) => {
                                        stats.challenges_407.fetch_add(1, Ordering::SeqCst);
                                        let resp = "HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: NTLM\r\nContent-Length: 0\r\nProxy-Connection: Keep-Alive\r\n\r\n";
                                        if sock.write_all(resp.as_bytes()).await.is_err() {
                                            break;
                                        }
                                        continue;
                                    }
                                    (0, Some(tok)) if is_ntlm_type(tok, 1) => {
                                        ntlm_stage = 1;
                                        stats.challenges_407.fetch_add(1, Ordering::SeqCst);
                                        let t2 = build_mock_ntlm_type2(domain, server_chal);
                                        let resp = format!(
                                            "HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: NTLM {t2}\r\nContent-Length: 0\r\nProxy-Connection: Keep-Alive\r\n\r\n"
                                        );
                                        if sock.write_all(resp.as_bytes()).await.is_err() {
                                            break;
                                        }
                                        continue;
                                    }
                                    (1, Some(tok))
                                        if verify_ntlmv2_type3(
                                            tok,
                                            user,
                                            pass,
                                            domain,
                                            server_chal,
                                        ) =>
                                    {
                                        ntlm_stage = 2;
                                        let _ = ntlm_stage;
                                        stats.authed_requests.fetch_add(1, Ordering::SeqCst);
                                    }
                                    _ => {
                                        let _ = sock
                                            .write_all(b"HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: NTLM\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                                            .await;
                                        break;
                                    }
                                }
                            } else {
                                stats.authed_requests.fetch_add(1, Ordering::SeqCst);
                            }
                        }
                    }

                    if method.eq_ignore_ascii_case("CONNECT") {
                        let dial_res = match connect_override {
                            Some(addr) => TcpStream::connect(addr).await,
                            None => {
                                let resolved = target.replacen("origin.test:", "127.0.0.1:", 1);
                                TcpStream::connect(resolved).await
                            }
                        };
                        match dial_res {
                            Ok(mut up) => {
                                if sock
                                    .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                                    .await
                                    .is_ok()
                                {
                                    let _ = tokio::io::copy_bidirectional(&mut sock, &mut up).await;
                                }
                            }
                            Err(_) => {
                                let _ = sock
                                    .write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                                    .await;
                            }
                        }
                        break;
                    }

                    if let Some(data) = &payload {
                        write_range_response(&mut sock, &headers, data, false).await;
                    } else {
                        let _ = sock
                            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                            .await;
                    }
                    break;
                }
            });
        }
    });

    (addr, stats)
}

/// Spawn a mock SOCKS5 (RFC 1928 + optional RFC 1929 username/password) TCP tunnel proxy.
pub async fn spawn_mock_socks5_proxy(
    required_auth: Option<(String, String)>,
    host_rewrite: Option<String>,
) -> (SocketAddr, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let tunnels = Arc::new(AtomicUsize::new(0));
    let tunnels_srv = tunnels.clone();

    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let req_auth = required_auth.clone();
            let rewrite = host_rewrite.clone();
            let count = tunnels_srv.clone();
            tokio::spawn(async move {
                let mut hdr = [0u8; 2];
                if sock.read_exact(&mut hdr).await.is_err() || hdr[0] != 0x05 {
                    return;
                }
                let mut methods = vec![0u8; hdr[1] as usize];
                if sock.read_exact(&mut methods).await.is_err() {
                    return;
                }
                if let Some((eu, ep)) = req_auth {
                    if !methods.contains(&0x02) {
                        let _ = sock.write_all(&[0x05, 0xFF]).await;
                        return;
                    }
                    let _ = sock.write_all(&[0x05, 0x02]).await;
                    let mut v = [0u8; 2];
                    if sock.read_exact(&mut v).await.is_err() {
                        return;
                    }
                    let mut u = vec![0u8; v[1] as usize];
                    if sock.read_exact(&mut u).await.is_err() {
                        return;
                    }
                    let mut pl = [0u8; 1];
                    if sock.read_exact(&mut pl).await.is_err() {
                        return;
                    }
                    let mut p = vec![0u8; pl[0] as usize];
                    if sock.read_exact(&mut p).await.is_err() {
                        return;
                    }
                    if u != eu.as_bytes() || p != ep.as_bytes() {
                        let _ = sock.write_all(&[0x01, 0x01]).await;
                        return;
                    }
                    let _ = sock.write_all(&[0x01, 0x00]).await;
                } else {
                    let _ = sock.write_all(&[0x05, 0x00]).await;
                }

                let mut req = [0u8; 4];
                if sock.read_exact(&mut req).await.is_err() || req[1] != 0x01 {
                    return;
                }
                let target_host = match req[3] {
                    0x01 => {
                        let mut ip = [0u8; 4];
                        if sock.read_exact(&mut ip).await.is_err() {
                            return;
                        }
                        format!("{}.{}.{}.{}", ip[0], ip[1], ip[2], ip[3])
                    }
                    0x03 => {
                        let mut dl = [0u8; 1];
                        if sock.read_exact(&mut dl).await.is_err() {
                            return;
                        }
                        let mut dom = vec![0u8; dl[0] as usize];
                        if sock.read_exact(&mut dom).await.is_err() {
                            return;
                        }
                        String::from_utf8_lossy(&dom).into_owned()
                    }
                    _ => return,
                };
                let mut pb = [0u8; 2];
                if sock.read_exact(&mut pb).await.is_err() {
                    return;
                }
                let port = u16::from_be_bytes(pb);
                let dial_host = rewrite.unwrap_or(target_host);
                let Ok(mut up) = TcpStream::connect((dial_host.as_str(), port)).await else {
                    let _ = sock
                        .write_all(&[0x05, 0x05, 0x00, 0x01, 0, 0, 0, 0, 0, 0])
                        .await;
                    return;
                };
                count.fetch_add(1, Ordering::SeqCst);
                let _ = sock
                    .write_all(&[0x05, 0x00, 0x00, 0x01, 127, 0, 0, 1, 0, 0])
                    .await;
                let _ = tokio::io::copy_bidirectional(&mut sock, &mut up).await;
            });
        }
    });

    (addr, tunnels)
}

pub fn parse_kv_params(params: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for part in params.split(',') {
        if let Some((k, v)) = part.trim().split_once('=') {
            map.insert(
                k.trim().to_ascii_lowercase(),
                v.trim().trim_matches('"').to_string(),
            );
        }
    }
    map
}

fn verify_digest_sha256(
    params: &str,
    method: &str,
    uri: &str,
    realm: &str,
    nonce: &str,
    user: &str,
    pass: &str,
) -> bool {
    let kv = parse_kv_params(params);
    let ha1 = sha256_hex(format!("{user}:{realm}:{pass}").as_bytes());
    let ha2 = sha256_hex(format!("{method}:{uri}").as_bytes());
    let nc = kv.get("nc").map(String::as_str).unwrap_or("");
    let cnonce = kv.get("cnonce").map(String::as_str).unwrap_or("");
    let expected = sha256_hex(format!("{ha1}:{nonce}:{nc}:{cnonce}:auth:{ha2}").as_bytes());
    kv.get("username").map(String::as_str) == Some(user)
        && kv.get("response").map(String::as_str) == Some(expected.as_str())
}

fn encode_utf16le(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect()
}

fn build_mock_ntlm_type2(domain: &str, server_chal: [u8; 8]) -> String {
    let target_name = encode_utf16le(domain);
    let flags: u32 = 0x0000_0001 | 0x0000_0004 | 0x0000_0200 | 0x0008_0000;
    let offset = 32u32;
    let mut msg = Vec::with_capacity(32 + target_name.len());
    msg.extend_from_slice(b"NTLMSSP\0");
    msg.extend_from_slice(&2u32.to_le_bytes());
    msg.extend_from_slice(&(target_name.len() as u16).to_le_bytes());
    msg.extend_from_slice(&(target_name.len() as u16).to_le_bytes());
    msg.extend_from_slice(&offset.to_le_bytes());
    msg.extend_from_slice(&flags.to_le_bytes());
    msg.extend_from_slice(&server_chal);
    msg.extend_from_slice(&target_name);
    base64_encode(&msg)
}

fn is_ntlm_type(b64: &str, expected_type: u32) -> bool {
    let Some(raw) = base64_decode(b64) else {
        return false;
    };
    raw.len() >= 12
        && &raw[0..8] == b"NTLMSSP\0"
        && u32::from_le_bytes(raw[8..12].try_into().unwrap()) == expected_type
}

fn verify_ntlmv2_type3(
    b64: &str,
    user: &str,
    pass: &str,
    domain: &str,
    server_chal: [u8; 8],
) -> bool {
    let Some(raw) = base64_decode(b64) else {
        return false;
    };
    if raw.len() < 52 || &raw[0..8] != b"NTLMSSP\0" {
        return false;
    }
    if u32::from_le_bytes(raw[8..12].try_into().unwrap()) != 3 {
        return false;
    }
    let nt_len = u16::from_le_bytes(raw[20..22].try_into().unwrap()) as usize;
    let nt_off = u32::from_le_bytes(raw[24..28].try_into().unwrap()) as usize;
    if nt_len <= 16 || nt_off + nt_len > raw.len() {
        return false;
    }
    let nt_resp = &raw[nt_off..nt_off + nt_len];
    let proof = &nt_resp[..16];
    let blob = &nt_resp[16..];

    let nt_hash = md4(&encode_utf16le(pass));
    let id = format!("{}{}", user.to_uppercase(), domain);
    let key = hmac_md5(&nt_hash, &encode_utf16le(&id));
    let mut input = Vec::with_capacity(8 + blob.len());
    input.extend_from_slice(&server_chal);
    input.extend_from_slice(blob);
    let expected = hmac_md5(&key, &input);
    proof == expected
}
