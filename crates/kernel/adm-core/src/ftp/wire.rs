//! Low-level FTP wire helpers (line framing, EPSV/PASV parsers, default TLS roots).

use rustls::{ClientConfig, RootCertStore};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::time::{timeout, Duration};

use crate::error::{AdmError, Result};

pub(super) fn build_tls_client_config() -> Arc<ClientConfig> {
    let mut roots = RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    Arc::new(
        ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .expect("aws-lc-rs provider supports default TLS versions")
            .with_root_certificates(roots)
            .with_no_client_auth(),
    )
}

pub async fn write_ftp_line<W: AsyncWrite + Unpin>(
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
    let code_bytes = trimmed.as_bytes().get(..3).ok_or_else(|| {
        AdmError::Protocol(format!("malformed FTP response: {trimmed}"))
    })?;
    if !code_bytes.iter().all(|b| b.is_ascii_digit()) {
        return Err(AdmError::Protocol(format!(
            "invalid FTP status code: {trimmed}"
        )));
    }
    let code: u16 = std::str::from_utf8(code_bytes)
        .map_err(|_| AdmError::Protocol(format!("invalid FTP status code: {trimmed}")))?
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
    let inner = &msg[start + 1..start + 1 + end];
    let parts: Vec<&str> = inner.split(',').collect();
    if parts.len() != 6 {
        return None;
    }
    let mut nums = [0u8; 6];
    for (i, part) in parts.into_iter().enumerate() {
        nums[i] = part.trim().parse::<u8>().ok()?;
    }
    let host = format!("{}.{}.{}.{}", nums[0], nums[1], nums[2], nums[3]);
    let port = (u16::from(nums[4]) << 8) | u16::from(nums[5]);
    Some((host, port))
}

pub(crate) fn percent_decode_path(path: &str) -> String {
    crate::auth::percent_decode_str(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn read_ftp_response_rejects_multibyte_utf8_without_panicking() {
        let raw = "😀\r\n".as_bytes();
        let mut reader = BufReader::new(raw);
        let err = read_ftp_response(&mut reader, Duration::from_secs(1))
            .await
            .unwrap_err();
        assert!(matches!(err, AdmError::Protocol(_)));
    }

    #[test]
    fn parse_pasv_addr_strictly_validates_six_u8_tokens() {
        assert_eq!(
            parse_pasv_addr("227 Entering Passive Mode (127,0,0,1,195,149)."),
            Some(("127.0.0.1".to_string(), (195 << 8) | 149))
        );
        assert_eq!(parse_pasv_addr("227 (127,0,0,1,300,300)"), None);
        assert_eq!(parse_pasv_addr("227 (127,0,0,1,junk,1,2)"), None);
        assert_eq!(parse_pasv_addr("227 (127,0,0,1,junk,2)"), None);
    }
}
