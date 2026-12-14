//! Async RFC 959 / RFC 2428 / RFC 4217 FTP and FTPS (explicit TLS) protocol client
//! with Passive (EPSV/PASV), Active (PORT/EPRT), proxy tunneling, and control-channel reuse.

use rustls::pki_types::ServerName;
use rustls::ClientConfig;
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{timeout, Duration};
use tokio_rustls::client::TlsStream;
use tokio_rustls::TlsConnector;

use super::wire::{
    build_tls_client_config, parse_epsv_port, parse_pasv_addr, read_ftp_response, write_ftp_line,
};
use crate::error::{AdmError, Result};
use crate::proxy::{
    open_http_connect_tunnel, open_socks5_tunnel, split_proxy_url_auth, ProxyTarget,
};

/// FTP data connection transfer mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FtpDataMode {
    /// Try Passive (EPSV/PASV) first, automatically fall back to Active (PORT/EPRT) on failure.
    #[default]
    Auto,
    /// Passive mode only (EPSV -> PASV).
    Passive,
    /// Active mode only (PORT for IPv4 with EPRT fallback, EPRT for IPv6).
    Active,
}

impl FtpDataMode {
    pub fn from_setting_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "passive" | "pasv" => Self::Passive,
            "active" | "port" | "eprt" => Self::Active,
            _ => Self::Auto,
        }
    }
}

/// Resolved proxy transport for FTP control and data channels.
#[derive(Debug, Clone)]
pub enum FtpProxy {
    HttpConnect(ProxyTarget),
    Socks5(ProxyTarget),
    FtpGateway(ProxyTarget),
}

impl FtpProxy {
    pub fn from_proxy_url(proxy_url: &str) -> Result<Self> {
        let target = split_proxy_url_auth(proxy_url)?;
        if target.is_socks5() {
            Ok(Self::Socks5(target))
        } else if target.is_ftp() {
            Ok(Self::FtpGateway(target))
        } else {
            Ok(Self::HttpConnect(target))
        }
    }
}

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
    port: u16,
    local_addr: Option<SocketAddr>,
    use_tls: bool,
    tls_config: Option<Arc<ClientConfig>>,
    proxy: Option<FtpProxy>,
    io_timeout: Duration,
}

impl FtpControl {
    /// Connect directly to an FTP or explicit FTPS (`AUTH TLS` + `PBSZ 0` + `PROT P`) server.
    pub async fn connect_clean(
        host: &str,
        port: u16,
        use_tls: bool,
        io_timeout: Duration,
    ) -> Result<Self> {
        Self::connect_with_options(host, port, use_tls, None, None, io_timeout).await
    }

    /// Connect with an optional custom `rustls::ClientConfig` (used for custom roots / FTPS tests).
    pub async fn connect_with_tls(
        host: &str,
        port: u16,
        use_tls: bool,
        custom_tls: Option<Arc<ClientConfig>>,
        io_timeout: Duration,
    ) -> Result<Self> {
        Self::connect_with_options(host, port, use_tls, custom_tls, None, io_timeout).await
    }

    /// Connect to FTP/FTPS optionally through an HTTP CONNECT, SOCKS5, or FTP Gateway proxy.
    pub async fn connect_with_options(
        host: &str,
        port: u16,
        use_tls: bool,
        custom_tls: Option<Arc<ClientConfig>>,
        proxy: Option<FtpProxy>,
        io_timeout: Duration,
    ) -> Result<Self> {
        let tcp = match &proxy {
            None => timeout(io_timeout, TcpStream::connect((host, port)))
                .await
                .map_err(|_| AdmError::Protocol(format!("FTP connect timed out: {host}:{port}")))?
                .map_err(AdmError::Io)?,
            Some(FtpProxy::HttpConnect(target)) => {
                open_http_connect_tunnel(target, host, port, io_timeout).await?
            }
            Some(FtpProxy::Socks5(target)) => {
                open_socks5_tunnel(target, host, port, io_timeout).await?
            }
            Some(FtpProxy::FtpGateway(target)) => {
                timeout(io_timeout, TcpStream::connect((target.host.as_str(), target.port)))
                    .await
                    .map_err(|_| {
                        AdmError::Protocol(format!(
                            "FTP proxy connect timed out: {}:{}",
                            target.host, target.port
                        ))
                    })?
                    .map_err(AdmError::Io)?
            }
        };
        let local_addr = tcp.local_addr().ok();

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
                port,
                local_addr,
                use_tls: true,
                tls_config: Some(cfg),
                proxy,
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
                port,
                local_addr,
                use_tls: false,
                tls_config: None,
                proxy,
                io_timeout,
            })
        }
    }

    pub async fn login(&mut self, username: &str, password: &str) -> Result<()> {
        if let Some(FtpProxy::FtpGateway(gw)) = self.proxy.clone() {
            if let Some(gw_auth) = &gw.auth {
                let (c, m) = self.command(&format!("USER {}", gw_auth.username)).await?;
                if c == 331 {
                    let (pc, pm) = self.command(&format!("PASS {}", gw_auth.password)).await?;
                    if pc != 230 && pc != 202 && pc != 332 {
                        return Err(AdmError::Protocol(format!(
                            "FTP proxy auth failed ({pc}): {pm}"
                        )));
                    }
                } else if c != 230 && c != 332 {
                    return Err(AdmError::Protocol(format!(
                        "FTP proxy USER rejected ({c}): {m}"
                    )));
                }
            }
            let target_user = if self.port == 21 {
                format!("{username}@{}", self.host)
            } else {
                format!("{username}@{}:{}", self.host, self.port)
            };
            return self.login_plain(&target_user, password).await;
        }
        self.login_plain(username, password).await
    }

    async fn login_plain(&mut self, username: &str, password: &str) -> Result<()> {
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

    /// Open a data stream for `RETR` using the requested `FtpDataMode` (`Auto`, `Passive`, or `Active`).
    pub async fn open_retr_stream_with_mode(
        &mut self,
        remote_path: &str,
        start_offset: u64,
        mode: FtpDataMode,
    ) -> Result<FtpStream> {
        match mode {
            FtpDataMode::Passive => self.open_passive_retr_stream(remote_path, start_offset).await,
            FtpDataMode::Active => self.open_active_retr_stream(remote_path, start_offset).await,
            FtpDataMode::Auto => match self.open_passive_retr_stream(remote_path, start_offset).await
            {
                Ok(s) => Ok(s),
                Err(_) if self.proxy.is_none() => {
                    self.open_active_retr_stream(remote_path, start_offset).await
                }
                Err(e) => Err(e),
            },
        }
    }

    pub async fn open_retr_stream(
        &mut self,
        remote_path: &str,
        start_offset: u64,
    ) -> Result<FtpStream> {
        self.open_retr_stream_with_mode(remote_path, start_offset, FtpDataMode::Auto)
            .await
    }

    async fn open_passive_retr_stream(
        &mut self,
        remote_path: &str,
        start_offset: u64,
    ) -> Result<FtpStream> {
        let epsv_host = match &self.proxy {
            Some(FtpProxy::FtpGateway(gw)) => gw.host.clone(),
            _ => self.host.clone(),
        };
        let (data_host, data_port) = match self.command("EPSV").await {
            Ok((229, msg)) => parse_epsv_port(&msg)
                .map(|p| (epsv_host, p))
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

        let tcp = match &self.proxy {
            Some(FtpProxy::HttpConnect(target)) => {
                open_http_connect_tunnel(target, &data_host, data_port, self.io_timeout).await?
            }
            Some(FtpProxy::Socks5(target)) => {
                open_socks5_tunnel(target, &data_host, data_port, self.io_timeout).await?
            }
            None | Some(FtpProxy::FtpGateway(_)) => timeout(
                self.io_timeout,
                TcpStream::connect((data_host.as_str(), data_port)),
            )
            .await
            .map_err(|_| AdmError::Protocol("FTP passive data connect timed out".into()))?
            .map_err(AdmError::Io)?,
        };

        if start_offset > 0 && !self.rest(start_offset).await? {
            return Err(AdmError::Protocol(format!(
                "FTP REST {start_offset} rejected"
            )));
        }
        self.start_retr(remote_path).await?;
        self.wrap_data_stream(tcp).await
    }

    async fn open_active_retr_stream(
        &mut self,
        remote_path: &str,
        start_offset: u64,
    ) -> Result<FtpStream> {
        let bind_ip = self
            .local_addr
            .map(|a| a.ip())
            .unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
        let listener = TcpListener::bind((bind_ip, 0)).await?;
        let listen_addr = listener.local_addr()?;

        match listen_addr {
            SocketAddr::V4(v4) => {
                let oct = v4.ip().octets();
                let port = v4.port();
                let port_cmd = format!(
                    "PORT {},{},{},{},{},{}",
                    oct[0],
                    oct[1],
                    oct[2],
                    oct[3],
                    port >> 8,
                    port & 0xFF
                );
                let (code, msg) = self.command(&port_cmd).await?;
                if code != 200 {
                    let eprt_cmd = format!("EPRT |1|{}|{port}|", v4.ip());
                    let (ec, em) = self.command(&eprt_cmd).await?;
                    if ec != 200 {
                        return Err(AdmError::Protocol(format!(
                            "FTP active PORT ({code}: {msg}) and EPRT ({ec}: {em}) failed"
                        )));
                    }
                }
            }
            SocketAddr::V6(v6) => {
                let eprt_cmd = format!("EPRT |2|{}|{}|", v6.ip(), v6.port());
                let (ec, em) = self.command(&eprt_cmd).await?;
                if ec != 200 {
                    return Err(AdmError::Protocol(format!(
                        "FTP active EPRT failed ({ec}): {em}"
                    )));
                }
            }
        }

        if start_offset > 0 && !self.rest(start_offset).await? {
            return Err(AdmError::Protocol(format!(
                "FTP REST {start_offset} rejected"
            )));
        }
        self.start_retr(remote_path).await?;

        let (tcp, _) = timeout(self.io_timeout, listener.accept())
            .await
            .map_err(|_| AdmError::Protocol("FTP active data accept timed out".into()))?
            .map_err(AdmError::Io)?;
        self.wrap_data_stream(tcp).await
    }

    async fn wrap_data_stream(&self, tcp: TcpStream) -> Result<FtpStream> {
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

    /// Drain the server's final transfer reply (`226`/`250`/`426`) after closing the data socket
    /// so this authenticated control connection can be cleanly reused for the next segment.
    pub async fn finish_transfer(&mut self) -> bool {
        let drain_timeout = self.io_timeout.min(Duration::from_secs(2));
        match timeout(drain_timeout, self.read_response()).await {
            Ok(Ok((code, _))) => matches!(code, 226 | 250 | 426 | 425 | 450 | 451),
            _ => false,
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
