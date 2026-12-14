//! HTTP `CONNECT` proxy tunnel connector with full `407 Proxy Authentication Required`
//! (Digest, NTLMv2, Basic) and an ephemeral loopback `ConnectAuthBridge` for `reqwest` HTTPS.

use std::net::SocketAddr;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::AbortHandle;
use tokio::time::{timeout, Duration};
use url::Url;

use crate::auth::{
    build_basic_header, generate_client_challenge, generate_cnonce, next_digest_nc,
    ntlm::{build_ntlm_type1, build_ntlm_type3, current_windows_filetime, parse_ntlm_type2},
    parse_authenticate_value, AuthChallenge, HttpAuth,
};
use crate::error::{AdmError, Result};

const MAX_HEADER_BYTES: usize = 32 * 1024;

/// Parsed proxy endpoint with credentials separated from the bare URL.
#[derive(Debug, Clone)]
pub struct ProxyTarget {
    pub scheme: String,
    pub host: String,
    pub port: u16,
    pub auth: Option<HttpAuth>,
    pub url_without_auth: String,
}

impl ProxyTarget {
    pub fn is_http_like(&self) -> bool {
        matches!(self.scheme.as_str(), "http" | "https")
    }

    pub fn is_socks5(&self) -> bool {
        matches!(self.scheme.as_str(), "socks" | "socks5" | "socks5h")
    }

    pub fn is_ftp(&self) -> bool {
        self.scheme == "ftp"
    }
}

/// Split a proxy URL into host/port, optional percent-decoded credentials, and an auth-free URL.
pub fn split_proxy_url_auth(proxy_url: &str) -> Result<ProxyTarget> {
    let mut parsed = Url::parse(proxy_url)?;
    let scheme = parsed.scheme().to_ascii_lowercase();
    let host = parsed
        .host_str()
        .ok_or_else(|| AdmError::Protocol(format!("proxy URL missing host: {proxy_url}")))?
        .trim_matches(['[', ']'])
        .to_string();
    let default_port = match scheme.as_str() {
        "https" => 443,
        "socks" | "socks5" | "socks5h" => 1080,
        "ftp" => 21,
        _ => 80,
    };
    let port = parsed.port().unwrap_or(default_port);
    let auth = HttpAuth::from_url(&parsed);
    let _ = parsed.set_username("");
    let _ = parsed.set_password(None);
    let url_without_auth = parsed.to_string().trim_end_matches('/').to_string();
    Ok(ProxyTarget {
        scheme,
        host,
        port,
        auth,
        url_without_auth,
    })
}

fn format_authority(host: &str, port: u16) -> String {
    let bare = host.trim_matches(['[', ']']);
    if bare.contains(':') {
        format!("[{bare}]:{port}")
    } else {
        format!("{bare}:{port}")
    }
}

struct RawHttpHead {
    status: u16,
    proxy_auth_headers: Vec<String>,
    connection_close: bool,
}

/// Read HTTP response headers byte-by-byte until `\r\n\r\n` so zero post-tunnel bytes
/// (such as an FTP `220` greeting or TLS ServerHello) are ever over-read into a buffer.
async fn read_http_response_head(
    stream: &mut TcpStream,
    io_timeout: Duration,
) -> Result<RawHttpHead> {
    let mut raw = Vec::with_capacity(512);
    let mut byte = [0u8; 1];
    while raw.len() < MAX_HEADER_BYTES {
        let n = timeout(io_timeout, stream.read(&mut byte))
            .await
            .map_err(|_| AdmError::Protocol("HTTP CONNECT response timed out".into()))?
            .map_err(AdmError::Io)?;
        if n == 0 {
            return Err(AdmError::Protocol(
                "proxy closed connection during CONNECT handshake".into(),
            ));
        }
        raw.push(byte[0]);
        if raw.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    if !raw.ends_with(b"\r\n\r\n") {
        return Err(AdmError::Protocol(
            "HTTP CONNECT response headers too large or malformed".into(),
        ));
    }

    let text = String::from_utf8_lossy(&raw);
    let mut lines = text.split("\r\n");
    let status_line = lines
        .next()
        .ok_or_else(|| AdmError::Protocol("empty HTTP CONNECT response".into()))?;
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| AdmError::Protocol(format!("invalid HTTP status line: {status_line}")))?;

    let mut proxy_auth_headers = Vec::new();
    let mut content_length = 0usize;
    let mut connection_close = false;

    for line in lines {
        if line.is_empty() {
            break;
        }
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        if key.eq_ignore_ascii_case("proxy-authenticate") {
            proxy_auth_headers.push(val.to_string());
        } else if key.eq_ignore_ascii_case("content-length") {
            content_length = val.parse().unwrap_or(0);
        } else if key.eq_ignore_ascii_case("connection")
            || key.eq_ignore_ascii_case("proxy-connection")
        {
            if val.to_ascii_lowercase().contains("close") {
                connection_close = true;
            }
        }
    }

    if content_length > 0 {
        let mut sink = vec![0u8; content_length.min(64 * 1024)];
        let mut remaining = content_length;
        while remaining > 0 {
            let chunk = remaining.min(sink.len());
            timeout(io_timeout, stream.read_exact(&mut sink[..chunk]))
                .await
                .map_err(|_| AdmError::Protocol("timed out draining proxy response body".into()))?
                .map_err(AdmError::Io)?;
            remaining -= chunk;
        }
    }

    Ok(RawHttpHead {
        status,
        proxy_auth_headers,
        connection_close,
    })
}

async fn send_connect_request(
    stream: &mut TcpStream,
    authority: &str,
    proxy_auth_header: Option<&str>,
    io_timeout: Duration,
) -> Result<RawHttpHead> {
    let mut req = format!(
        "CONNECT {authority} HTTP/1.1\r\nHost: {authority}\r\nProxy-Connection: Keep-Alive\r\n"
    );
    if let Some(hdr) = proxy_auth_header {
        req.push_str(&format!("Proxy-Authorization: {hdr}\r\n"));
    }
    req.push_str("\r\n");

    timeout(io_timeout, stream.write_all(req.as_bytes()))
        .await
        .map_err(|_| AdmError::Protocol("HTTP CONNECT write timed out".into()))?
        .map_err(AdmError::Io)?;
    read_http_response_head(stream, io_timeout).await
}

pub(super) async fn connect_proxy_tcp(
    proxy: &ProxyTarget,
    io_timeout: Duration,
) -> Result<TcpStream> {
    timeout(io_timeout, TcpStream::connect((proxy.host.as_str(), proxy.port)))
        .await
        .map_err(|_| {
            AdmError::Protocol(format!(
                "proxy TCP connect timed out: {}:{}",
                proxy.host, proxy.port
            ))
        })?
        .map_err(AdmError::Io)
}

/// Establish an HTTP `CONNECT` tunnel through `proxy` to `target_host:target_port`,
/// automatically negotiating `407 Proxy Authentication Required` (Digest, NTLMv2, Basic).
pub async fn open_http_connect_tunnel(
    proxy: &ProxyTarget,
    target_host: &str,
    target_port: u16,
    io_timeout: Duration,
) -> Result<TcpStream> {
    let authority = format_authority(target_host, target_port);
    let mut stream = connect_proxy_tcp(proxy, io_timeout).await?;

    let head = send_connect_request(&mut stream, &authority, None, io_timeout).await?;
    if (200..300).contains(&head.status) {
        return Ok(stream);
    }
    if head.status != 407 {
        return Err(AdmError::HttpStatus {
            status: head.status,
            url: authority,
        });
    }

    let Some(creds) = proxy.auth.as_ref() else {
        return Err(AdmError::HttpStatus {
            status: 407,
            url: authority,
        });
    };

    let challenges: Vec<AuthChallenge> = head
        .proxy_auth_headers
        .iter()
        .filter_map(|v| parse_authenticate_value(v))
        .collect();
    if challenges.is_empty() {
        return Err(AdmError::HttpStatus {
            status: 407,
            url: authority,
        });
    }

    if head.connection_close {
        stream = connect_proxy_tcp(proxy, io_timeout).await?;
    }

    // 1. Prefer Digest (RFC 7616)
    if let Some(AuthChallenge::Digest(dc)) = challenges
        .iter()
        .find(|c| matches!(c, AuthChallenge::Digest(_)))
    {
        let auth_hdr = dc.build_authorization(
            &creds.username,
            &creds.password,
            "CONNECT",
            &authority,
            next_digest_nc(),
            &generate_cnonce(),
        )?;
        let resp = send_connect_request(&mut stream, &authority, Some(&auth_hdr), io_timeout).await?;
        if (200..300).contains(&resp.status) {
            return Ok(stream);
        }
        return Err(AdmError::HttpStatus {
            status: resp.status,
            url: authority,
        });
    }

    // 2. NTLMv2 3-way handshake on a single persistent TCP stream
    if let Some(AuthChallenge::Ntlm { type2_token }) = challenges
        .iter()
        .find(|c| matches!(c, AuthChallenge::Ntlm { .. }))
    {
        let t2 = if let Some(tok) = type2_token {
            tok.clone()
        } else {
            let t1 = build_ntlm_type1();
            let resp2 = send_connect_request(&mut stream, &authority, Some(&t1), io_timeout).await?;
            if (200..300).contains(&resp2.status) {
                return Ok(stream);
            }
            if resp2.status != 407 {
                return Err(AdmError::HttpStatus {
                    status: resp2.status,
                    url: authority,
                });
            }
            resp2
                .proxy_auth_headers
                .iter()
                .filter_map(|v| parse_authenticate_value(v))
                .find_map(|c| match c {
                    AuthChallenge::Ntlm { type2_token } => type2_token,
                    _ => None,
                })
                .ok_or_else(|| {
                    AdmError::Protocol("NTLM proxy did not return Type-2 challenge".into())
                })?
        };

        let parsed = parse_ntlm_type2(&t2)?;
        let t3 = build_ntlm_type3(
            &parsed,
            &creds.username,
            &creds.password,
            creds.domain.as_deref(),
            "ADM-CLIENT",
            generate_client_challenge(),
            current_windows_filetime(),
        );
        let resp3 = send_connect_request(&mut stream, &authority, Some(&t3), io_timeout).await?;
        if (200..300).contains(&resp3.status) {
            return Ok(stream);
        }
        return Err(AdmError::HttpStatus {
            status: resp3.status,
            url: authority,
        });
    }

    // 3. Fallback to HTTP Basic
    if challenges
        .iter()
        .any(|c| matches!(c, AuthChallenge::Basic { .. }))
    {
        let auth_hdr = build_basic_header(&creds.username, &creds.password);
        let resp = send_connect_request(&mut stream, &authority, Some(&auth_hdr), io_timeout).await?;
        if (200..300).contains(&resp.status) {
            return Ok(stream);
        }
        return Err(AdmError::HttpStatus {
            status: resp.status,
            url: authority,
        });
    }

    Err(AdmError::HttpStatus {
        status: 407,
        url: authority,
    })
}

/// Ephemeral loopback proxy bridge that upgrades `CONNECT` tunnels from `reqwest`
/// to support upstream HTTP proxy `407` Digest and NTLMv2 authentication.
/// Automatically shuts down its accept loop when dropped.
pub struct ConnectAuthBridge {
    local_addr: SocketAddr,
    accept_handle: AbortHandle,
}

impl ConnectAuthBridge {
    pub async fn start(upstream: ProxyTarget, io_timeout: Duration) -> Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let local_addr = listener.local_addr()?;
        let task = tokio::spawn(async move {
            loop {
                let Ok((mut client_sock, _)) = listener.accept().await else {
                    break;
                };
                let up = upstream.clone();
                tokio::spawn(async move {
                    let _ = handle_bridge_conn(&mut client_sock, &up, io_timeout).await;
                });
            }
        });
        Ok(Self {
            local_addr,
            accept_handle: task.abort_handle(),
        })
    }

    pub fn proxy_url(&self) -> String {
        format!("http://{}", self.local_addr)
    }
}

impl Drop for ConnectAuthBridge {
    fn drop(&mut self) {
        self.accept_handle.abort();
    }
}

async fn handle_bridge_conn(
    client_sock: &mut TcpStream,
    upstream: &ProxyTarget,
    io_timeout: Duration,
) -> Result<()> {
    let mut raw = Vec::with_capacity(512);
    let mut b = [0u8; 1];
    while raw.len() < MAX_HEADER_BYTES {
        let n = timeout(io_timeout, client_sock.read(&mut b))
            .await
            .map_err(|_| AdmError::Protocol("bridge request read timed out".into()))?
            .map_err(AdmError::Io)?;
        if n == 0 {
            return Ok(());
        }
        raw.push(b[0]);
        if raw.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    let text = String::from_utf8_lossy(&raw);
    let first_line = text.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");
    if !method.eq_ignore_ascii_case("CONNECT") {
        let _ = client_sock
            .write_all(b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\n\r\n")
            .await;
        return Ok(());
    }

    let (host, port) = parse_host_port(target, 443)?;
    match open_http_connect_tunnel(upstream, &host, port, io_timeout).await {
        Ok(mut upstream_sock) => {
            client_sock
                .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                .await?;
            let _ = tokio::io::copy_bidirectional(client_sock, &mut upstream_sock).await;
            Ok(())
        }
        Err(AdmError::HttpStatus { status: 407, .. }) => {
            let _ = client_sock
                .write_all(b"HTTP/1.1 407 Proxy Authentication Required\r\nContent-Length: 0\r\n\r\n")
                .await;
            Ok(())
        }
        Err(_) => {
            let _ = client_sock
                .write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n")
                .await;
            Ok(())
        }
    }
}

fn parse_host_port(authority: &str, default_port: u16) -> Result<(String, u16)> {
    let trimmed = authority.trim();
    if let Some(rest) = trimmed.strip_prefix('[') {
        let (host, after) = rest
            .split_once(']')
            .ok_or_else(|| AdmError::Protocol(format!("invalid IPv6 CONNECT target: {authority}")))?;
        let port = after
            .strip_prefix(':')
            .and_then(|p| p.parse::<u16>().ok())
            .unwrap_or(default_port);
        return Ok((host.to_string(), port));
    }
    if let Some((h, p)) = trimmed.rsplit_once(':') {
        if let Ok(port) = p.parse::<u16>() {
            return Ok((h.to_string(), port));
        }
    }
    Ok((trimmed.to_string(), default_port))
}
