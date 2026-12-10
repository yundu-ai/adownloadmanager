//! Async RFC 959 / RFC 4217 FTP and FTPS (explicit TLS) protocol client.

use rustls::pki_types::ServerName;
use rustls::{ClientConfig, RootCertStore};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::time::{timeout, Duration};
use tokio_rustls::client::TlsStream;
use tokio_rustls::TlsConnector;

use crate::error::{AdmError, Result};

pub enum FtpStream {
    Plain(TcpStream),
    Tls(Box<TlsStream<TcpStream>>),
}

impl FtpStream {
    pub async fn read_chunk(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Self::Plain(s) => s.read(buf).await,
            Self::Tls(s) => s.read(buf).await,
        }
    }
}

enum ControlStream {
    Plain(BufReader<TcpStream>),
    Tls(Box<BufReader<TlsStream<TcpStream>>>),
}

pub struct FtpControl {
    stream: ControlStream,
    host: String,
    use_tls: bool,
    tls_config: Option<Arc<ClientConfig>>,
    io_timeout: Duration,
}

impl FtpControl {
    /// Connect to an FTP or explicit FTPS (`AUTH TLS` + `PBSZ 0` + `PROT P`) server.
    pub async fn connect_clean(
        host: &str,
        port: u16,
        use_tls: bool,
        io_timeout: Duration,
    ) -> Result<Self> {
        Self::connect_with_tls(host, port, use_tls, None, io_timeout).await
    }

    /// Connect with an optional custom `rustls::ClientConfig` (used for custom roots / FTPS tests).
    pub async fn connect_with_tls(
        host: &str,
        port: u16,
        use_tls: bool,
        custom_tls: Option<Arc<ClientConfig>>,
        io_timeout: Duration,
    ) -> Result<Self> {
        let tcp = timeout(io_timeout, TcpStream::connect((host, port)))
            .await
            .map_err(|_| AdmError::Protocol(format!("FTP connect timed out: {host}:{port}")))?
            .map_err(AdmError::Io)?;

        let mut reader = BufReader::new(tcp);
        let (code, msg) = read_ftp_response(&mut reader, io_timeout).await?;
        if code != 220 {
            return Err(AdmError::Protocol(format!(
                "unexpected FTP greeting {code}: {msg}"
            )));
        }

        if use_tls {
            write_ftp_line(reader.get_mut(), "AUTH TLS", io_timeout).await?;
            let (auth_code, auth_msg) = read_ftp_response(&mut reader, io_timeout).await?;
            if auth_code != 234 {
                return Err(AdmError::Protocol(format!(
                    "FTPS AUTH TLS rejected ({auth_code}): {auth_msg}"
                )));
            }
            if !reader.buffer().is_empty() {
                return Err(AdmError::Protocol(
                    "unexpected trailing bytes before FTPS TLS upgrade".into(),
                ));
            }
            let tcp = reader.into_inner();
            let cfg = custom_tls.unwrap_or_else(build_tls_client_config);
            let connector = TlsConnector::from(cfg.clone());
            let server_name = ServerName::try_from(host.to_string())
                .map_err(|_| AdmError::Protocol(format!("invalid TLS server name '{host}'")))?;
            let tls = timeout(io_timeout, connector.connect(server_name, tcp))
                .await
                .map_err(|_| AdmError::Protocol("FTPS TLS handshake timed out".into()))?
                .map_err(AdmError::Io)?;
            let mut ctrl = Self {
                stream: ControlStream::Tls(Box::new(BufReader::new(tls))),
                host: host.to_string(),
                use_tls: true,
                tls_config: Some(cfg),
                io_timeout,
            };
            let _ = ctrl.command("PBSZ 0").await?;
            let (prot_code, prot_msg) = ctrl.command("PROT P").await?;
            if prot_code != 200 {
                return Err(AdmError::Protocol(format!(
                    "FTPS PROT P rejected ({prot_code}): {prot_msg}"
                )));
            }
            Ok(ctrl)
        } else {
            Ok(Self {
                stream: ControlStream::Plain(reader),
                host: host.to_string(),
                use_tls: false,
                tls_config: None,
                io_timeout,
            })
        }
    }

    pub async fn login(&mut self, username: &str, password: &str) -> Result<()> {
        let (code, msg) = self.command(&format!("USER {username}")).await?;
        match code {
            230 => Ok(()),
            331 => {
                let (p_code, p_msg) = self.command(&format!("PASS {password}")).await?;
                if p_code == 230 || p_code == 202 {
                    Ok(())
                } else {
                    Err(AdmError::Protocol(format!(
                        "FTP login failed ({p_code}): {p_msg}"
                    )))
                }
            }
            _ => Err(AdmError::Protocol(format!(
                "FTP USER rejected ({code}): {msg}"
            ))),
        }
    }

    pub async fn set_binary(&mut self) -> Result<()> {
        let (code, msg) = self.command("TYPE I").await?;
        if code == 200 {
            Ok(())
        } else {
            Err(AdmError::Protocol(format!("TYPE I failed ({code}): {msg}")))
        }
    }

    pub async fn size(&mut self, remote_path: &str) -> Result<Option<u64>> {
        let (code, msg) = self.command(&format!("SIZE {remote_path}")).await?;
        if code == 213 {
            let size = msg
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<u64>().ok());
            Ok(size)
        } else {
            Ok(None)
        }
    }

    pub async fn rest(&mut self, offset: u64) -> Result<bool> {
        let (code, _) = self.command(&format!("REST {offset}")).await?;
        Ok(code == 350)
    }

    /// Open passive data TCP socket, send optional `REST` + `RETR` (expecting `125`/`150`),
    /// and perform RFC 4217 TLS handshake on the data channel AFTER `RETR` starts.
    pub async fn open_retr_stream(
        &mut self,
        remote_path: &str,
        start_offset: u64,
    ) -> Result<FtpStream> {
        let (data_host, data_port) = match self.command("EPSV").await {
            Ok((229, msg)) => parse_epsv_port(&msg)
                .map(|p| (self.host.clone(), p))
                .ok_or_else(|| AdmError::Protocol(format!("invalid EPSV reply: {msg}")))?,
            _ => {
                let (code, msg) = self.command("PASV").await?;
                if code != 227 {
                    return Err(AdmError::Protocol(format!("PASV failed ({code}): {msg}")));
                }
                parse_pasv_addr(&msg)
                    .ok_or_else(|| AdmError::Protocol(format!("invalid PASV reply: {msg}")))?
            }
        };

        let tcp = timeout(
            self.io_timeout,
            TcpStream::connect((data_host.as_str(), data_port)),
        )
        .await
        .map_err(|_| AdmError::Protocol("FTP data connect timed out".into()))?
        .map_err(AdmError::Io)?;

        if start_offset > 0 && !self.rest(start_offset).await? {
            return Err(AdmError::Protocol(format!(
                "FTP REST {start_offset} rejected"
            )));
        }
        self.start_retr(remote_path).await?;

        if self.use_tls {
            let cfg = self
                .tls_config
                .clone()
                .unwrap_or_else(build_tls_client_config);
            let connector = TlsConnector::from(cfg);
            let server_name = ServerName::try_from(self.host.clone())
                .map_err(|_| AdmError::Protocol(format!("invalid TLS host '{}'", self.host)))?;
            let tls = timeout(self.io_timeout, connector.connect(server_name, tcp))
                .await
                .map_err(|_| AdmError::Protocol("FTPS data TLS handshake timed out".into()))?
                .map_err(AdmError::Io)?;
            Ok(FtpStream::Tls(Box::new(tls)))
        } else {
            Ok(FtpStream::Plain(tcp))
        }
    }

    pub async fn start_retr(&mut self, remote_path: &str) -> Result<()> {
        let (code, msg) = self.command(&format!("RETR {remote_path}")).await?;
        if code == 125 || code == 150 {
            Ok(())
        } else {
            Err(AdmError::Protocol(format!(
                "FTP RETR failed ({code}): {msg}"
            )))
        }
    }

    pub async fn quit(&mut self) {
        let _ = self.command("QUIT").await;
    }

    pub async fn command(&mut self, cmd: &str) -> Result<(u16, String)> {
        match &mut self.stream {
            ControlStream::Plain(r) => write_ftp_line(r.get_mut(), cmd, self.io_timeout).await?,
            ControlStream::Tls(r) => write_ftp_line(r.get_mut(), cmd, self.io_timeout).await?,
        }
        self.read_response().await
    }

    pub async fn read_response(&mut self) -> Result<(u16, String)> {
        match &mut self.stream {
            ControlStream::Plain(r) => read_ftp_response(r, self.io_timeout).await,
            ControlStream::Tls(r) => read_ftp_response(r, self.io_timeout).await,
        }
    }
}

fn build_tls_client_config() -> Arc<ClientConfig> {
    let mut roots = RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    Arc::new(
        ClientConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth(),
    )
}

async fn write_ftp_line<W: AsyncWrite + Unpin>(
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

async fn read_ftp_response<R: AsyncRead + Unpin>(
    reader: &mut BufReader<R>,
    io_timeout: Duration,
) -> Result<(u16, String)> {
    let mut first_line = String::new();
    let n = timeout(io_timeout, reader.read_line(&mut first_line))
        .await
        .map_err(|_| AdmError::Protocol("FTP control read timed out".into()))?
        .map_err(AdmError::Io)?;
    if n == 0 {
        return Err(AdmError::Protocol("unexpected EOF on FTP control channel".into()));
    }
    let trimmed = first_line.trim_end_matches(['\r', '\n']);
    if trimmed.len() < 3 {
        return Err(AdmError::Protocol(format!("malformed FTP response: {trimmed}")));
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
    // Format: |||port| -> ["", "", "", "port", ""]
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
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex_str, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
