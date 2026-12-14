//! SOCKS5 (RFC 1928 / RFC 1929 username/password) TCP tunnel connector.

use std::net::IpAddr;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::{timeout, Duration};

use super::tunnel::{connect_proxy_tcp, ProxyTarget};
use crate::error::{AdmError, Result};

/// Establish a SOCKS5 TCP tunnel (RFC 1928 / RFC 1929) through `proxy` to `target_host:target_port`.
pub async fn open_socks5_tunnel(
    proxy: &ProxyTarget,
    target_host: &str,
    target_port: u16,
    io_timeout: Duration,
) -> Result<TcpStream> {
    let mut stream = connect_proxy_tcp(proxy, io_timeout).await?;
    let greeting: &[u8] = if proxy.auth.is_some() {
        &[0x05, 0x02, 0x00, 0x02]
    } else {
        &[0x05, 0x01, 0x00]
    };
    timeout(io_timeout, stream.write_all(greeting))
        .await
        .map_err(|_| AdmError::Protocol("SOCKS5 greeting timed out".into()))?
        .map_err(AdmError::Io)?;

    let mut method_resp = [0u8; 2];
    timeout(io_timeout, stream.read_exact(&mut method_resp))
        .await
        .map_err(|_| AdmError::Protocol("SOCKS5 method response timed out".into()))?
        .map_err(AdmError::Io)?;
    if method_resp[0] != 0x05 {
        return Err(AdmError::Protocol("invalid SOCKS5 server version".into()));
    }
    match method_resp[1] {
        0x00 => {}
        0x02 => {
            let auth = proxy
                .auth
                .as_ref()
                .ok_or_else(|| AdmError::Protocol("SOCKS5 proxy requires authentication".into()))?;
            let u = auth.username.as_bytes();
            let p = auth.password.as_bytes();
            if u.len() > 255 || p.len() > 255 {
                return Err(AdmError::Protocol("SOCKS5 credentials exceed 255 bytes".into()));
            }
            let mut pkt = Vec::with_capacity(3 + u.len() + p.len());
            pkt.push(0x01);
            pkt.push(u.len() as u8);
            pkt.extend_from_slice(u);
            pkt.push(p.len() as u8);
            pkt.extend_from_slice(p);
            timeout(io_timeout, stream.write_all(&pkt))
                .await
                .map_err(|_| AdmError::Protocol("SOCKS5 auth write timed out".into()))?
                .map_err(AdmError::Io)?;
            let mut auth_resp = [0u8; 2];
            timeout(io_timeout, stream.read_exact(&mut auth_resp))
                .await
                .map_err(|_| AdmError::Protocol("SOCKS5 auth read timed out".into()))?
                .map_err(AdmError::Io)?;
            if auth_resp[1] != 0x00 {
                return Err(AdmError::Protocol("SOCKS5 authentication rejected".into()));
            }
        }
        other => {
            return Err(AdmError::Protocol(format!(
                "SOCKS5 unsupported auth method: 0x{other:02x}"
            )));
        }
    }

    let bare_host = target_host.trim_matches(['[', ']']);
    let mut req = vec![0x05, 0x01, 0x00];
    if let Ok(ip) = bare_host.parse::<IpAddr>() {
        match ip {
            IpAddr::V4(v4) => {
                req.push(0x01);
                req.extend_from_slice(&v4.octets());
            }
            IpAddr::V6(v6) => {
                req.push(0x04);
                req.extend_from_slice(&v6.octets());
            }
        }
    } else {
        let hb = bare_host.as_bytes();
        if hb.len() > 255 {
            return Err(AdmError::Protocol("SOCKS5 target hostname too long".into()));
        }
        req.push(0x03);
        req.push(hb.len() as u8);
        req.extend_from_slice(hb);
    }
    req.extend_from_slice(&target_port.to_be_bytes());
    timeout(io_timeout, stream.write_all(&req))
        .await
        .map_err(|_| AdmError::Protocol("SOCKS5 CONNECT write timed out".into()))?
        .map_err(AdmError::Io)?;

    let mut hdr = [0u8; 4];
    timeout(io_timeout, stream.read_exact(&mut hdr))
        .await
        .map_err(|_| AdmError::Protocol("SOCKS5 CONNECT reply timed out".into()))?
        .map_err(AdmError::Io)?;
    if hdr[0] != 0x05 || hdr[1] != 0x00 {
        return Err(AdmError::Protocol(format!(
            "SOCKS5 CONNECT rejected (reply=0x{:02x})",
            hdr[1]
        )));
    }
    let skip_len = match hdr[3] {
        0x01 => 4 + 2,
        0x04 => 16 + 2,
        0x03 => {
            let mut l = [0u8; 1];
            timeout(io_timeout, stream.read_exact(&mut l))
                .await
                .map_err(|_| AdmError::Protocol("SOCKS5 reply domain len timed out".into()))?
                .map_err(AdmError::Io)?;
            l[0] as usize + 2
        }
        _ => return Err(AdmError::Protocol("SOCKS5 invalid reply ATYP".into())),
    };
    let mut drain = vec![0u8; skip_len];
    timeout(io_timeout, stream.read_exact(&mut drain))
        .await
        .map_err(|_| AdmError::Protocol("SOCKS5 reply drain timed out".into()))?
        .map_err(AdmError::Io)?;
    Ok(stream)
}
