//! Low-level FTP wire helpers (line framing, EPSV/PASV parsers, default TLS roots).

use rustls::{ClientConfig, RootCertStore};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::time::{timeout, Duration};

use crate::error::{AdmError, Result};

pub(super) fn build_tls_client_config() -> Arc<ClientConfig> {
    let mut roots = RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    Arc::new(
        ClientConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth(),
    )
}

pub(super) async fn write_ftp_line<W: AsyncWrite + Unpin>(
    writer: &mut W,
    cmd: &str,
    io_timeout: Duration,
) -> Result<()> {
    if cmd.contains('\r') || cmd.contains('\n') {
        return Err(AdmError::Protocol(
            "FTP command contains illegal CR/LF characters".into(),
        ));
    }
    let line = format!("{cmd}\r\n");
    timeout(io_timeout, writer.write_all(line.as_bytes()))
        .await
        .map_err(|_| AdmError::Protocol("FTP control write timed out".into()))?
        .map_err(AdmError::Io)?;
    timeout(io_timeout, writer.flush())
        .await
        .map_err(|_| AdmError::Protocol("FTP control flush timed out".into()))?
        .map_err(AdmError::Io)?;
    Ok(())
}

pub(super) async fn read_ftp_response<R: AsyncRead + Unpin>(
    reader: &mut BufReader<R>,
    io_timeout: Duration,
) -> Result<(u16, String)> {
    let mut first_line = String::new();
    let n = timeout(io_timeout, reader.read_line(&mut first_line))
        .await
        .map_err(|_| AdmError::Protocol("FTP control read timed out".into()))?
        .map_err(AdmError::Io)?;
    if n == 0 {
        return Err(AdmError::Protocol(
            "unexpected EOF on FTP control channel".into(),
        ));
    }
    let trimmed = first_line.trim_end_matches(['\r', '\n']);
    if trimmed.len() < 3 {
        return Err(AdmError::Protocol(format!(
            "malformed FTP response: {trimmed}"
        )));
    }
    let code: u16 = trimmed[..3]
        .parse()
        .map_err(|_| AdmError::Protocol(format!("invalid FTP status code: {trimmed}")))?;
    let is_multiline = trimmed.as_bytes().get(3) == Some(&b'-');
    let mut body = trimmed.get(4..).unwrap_or("").trim().to_string();

    if is_multiline {
        let end_prefix = format!("{code:03} ");
        loop {
            let mut next = String::new();
            let rn = timeout(io_timeout, reader.read_line(&mut next))
                .await
                .map_err(|_| AdmError::Protocol("FTP multiline read timed out".into()))?
                .map_err(AdmError::Io)?;
            if rn == 0 {
                break;
            }
            let t = next.trim_end_matches(['\r', '\n']);
            if let Some(rest) = t.strip_prefix(&end_prefix) {
                body = rest.trim().to_string();
                break;
            }
        }
    }
    Ok((code, body))
}

pub(crate) fn parse_epsv_port(msg: &str) -> Option<u16> {
    let start = msg.find('(')?;
    let end = msg[start + 1..].find(')')?;
    let inner = &msg[start + 1..start + 1 + end];
    let mut chars = inner.chars();
    let delim = chars.next()?;
    let parts: Vec<&str> = inner.split(delim).collect();
    parts.get(3)?.parse::<u16>().ok()
}

pub(crate) fn parse_pasv_addr(msg: &str) -> Option<(String, u16)> {
    let start = msg.find('(')?;
    let end = msg[start + 1..].find(')')?;
    let nums: Vec<u16> = msg[start + 1..start + 1 + end]
        .split(',')
        .filter_map(|s| s.trim().parse::<u16>().ok())
        .collect();
    if nums.len() != 6 {
        return None;
    }
    let host = format!("{}.{}.{}.{}", nums[0], nums[1], nums[2], nums[3]);
    let port = (nums[4] << 8) | nums[5];
    Some((host, port))
}

pub(crate) fn percent_decode_path(path: &str) -> String {
    crate::auth::percent_decode_str(path)
}
