use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{sleep, Duration};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FtpServerMode {
    PassiveOnly,
    ActivePortOnly,
    ActiveEprtOnly,
}

pub struct FtpStats {
    pub logins: AtomicUsize,
    pub retrs: AtomicUsize,
    pub port_cmds: AtomicUsize,
    pub eprt_cmds: AtomicUsize,
    pub last_user: Mutex<String>,
    pub last_pass: Mutex<String>,
    pub last_path: Mutex<String>,
}

impl FtpStats {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            logins: AtomicUsize::new(0),
            retrs: AtomicUsize::new(0),
            port_cmds: AtomicUsize::new(0),
            eprt_cmds: AtomicUsize::new(0),
            last_user: Mutex::new(String::new()),
            last_pass: Mutex::new(String::new()),
            last_path: Mutex::new(String::new()),
        })
    }
}

pub async fn spawn_mock_ftp(
    files: HashMap<String, Vec<u8>>,
    required_auth: Option<(String, String)>,
    mode: FtpServerMode,
    chunk_delay_ms: u64,
) -> (u16, Arc<FtpStats>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let files = Arc::new(files);
    let req_auth = Arc::new(required_auth);
    let stats = FtpStats::new();

    let srv_stats = stats.clone();
    tokio::spawn(async move {
        while let Ok((sock, _)) = listener.accept().await {
            let files = files.clone();
            let req_auth = req_auth.clone();
            let stats = srv_stats.clone();
            tokio::spawn(async move {
                let (r, mut w) = sock.into_split();
                let mut reader = BufReader::new(r);
                let _ = w.write_all(b"220 ADM Mock FTP\r\n").await;
                let mut cur_user = String::new();
                let mut authed = false;
                let mut rest_off = 0u64;
                let mut pasv_dl: Option<TcpListener> = None;
                let mut active_target: Option<SocketAddr> = None;
                let mut line = String::new();

                while reader.read_line(&mut line).await.unwrap_or(0) > 0 {
                    let cmd = line.trim();
                    let (verb, arg) = cmd
                        .split_once(' ')
                        .map(|(v, a)| (v.to_ascii_uppercase(), a.trim()))
                        .unwrap_or_else(|| (cmd.to_ascii_uppercase(), ""));

                    match verb.as_str() {
                        "USER" => {
                            cur_user = arg.to_string();
                            let _ = w.write_all(b"331 Password required\r\n").await;
                        }
                        "PASS" => {
                            let ok = match req_auth.as_ref() {
                                Some((u, p)) => cur_user == *u && arg == *p,
                                None => true,
                            };
                            if ok {
                                authed = true;
                                stats.logins.fetch_add(1, Ordering::SeqCst);
                                *stats.last_user.lock().unwrap() = cur_user.clone();
                                *stats.last_pass.lock().unwrap() = arg.to_string();
                                let _ = w.write_all(b"230 Login OK\r\n").await;
                            } else {
                                let _ = w.write_all(b"530 Login incorrect\r\n").await;
                            }
                        }
                        "TYPE" => {
                            let _ = w.write_all(b"200 Binary OK\r\n").await;
                        }
                        "SIZE" if authed => {
                            if let Some(d) = files.get(arg) {
                                let _ = w.write_all(format!("213 {}\r\n", d.len()).as_bytes()).await;
                            } else {
                                let _ = w.write_all(b"550 Not found\r\n").await;
                            }
                        }
                        "EPSV" | "PASV" => {
                            if mode != FtpServerMode::PassiveOnly {
                                let _ = w.write_all(b"502 Passive disabled\r\n").await;
                            } else {
                                let dl = TcpListener::bind("127.0.0.1:0").await.unwrap();
                                let dp = dl.local_addr().unwrap().port();
                                pasv_dl = Some(dl);
                                if verb == "EPSV" {
                                    let _ = w
                                        .write_all(format!("229 Extended Passive (|||{dp}|)\r\n").as_bytes())
                                        .await;
                                } else {
                                    let _ = w
                                        .write_all(
                                            format!(
                                                "227 Passive (127,0,0,1,{},{})\r\n",
                                                dp >> 8,
                                                dp & 0xFF
                                            )
                                            .as_bytes(),
                                        )
                                        .await;
                                }
                            }
                        }
                        "PORT" => {
                            if mode == FtpServerMode::ActivePortOnly {
                                if let Some(addr) = parse_port_cmd(arg) {
                                    stats.port_cmds.fetch_add(1, Ordering::SeqCst);
                                    active_target = Some(addr);
                                    let _ = w.write_all(b"200 PORT OK\r\n").await;
                                } else {
                                    let _ = w.write_all(b"501 Bad PORT\r\n").await;
                                }
                            } else {
                                let _ = w.write_all(b"502 Use EPRT\r\n").await;
                            }
                        }
                        "EPRT" => {
                            if mode == FtpServerMode::ActiveEprtOnly {
                                if let Some(addr) = parse_eprt_cmd(arg) {
                                    stats.eprt_cmds.fetch_add(1, Ordering::SeqCst);
                                    active_target = Some(addr);
                                    let _ = w.write_all(b"200 EPRT OK\r\n").await;
                                } else {
                                    let _ = w.write_all(b"501 Bad EPRT\r\n").await;
                                }
                            } else {
                                let _ = w.write_all(b"502 EPRT unsupported\r\n").await;
                            }
                        }
                        "REST" => {
                            rest_off = arg.parse::<u64>().unwrap_or(0);
                            let _ = w.write_all(b"350 Restart OK\r\n").await;
                        }
                        "RETR" if authed => {
                            let Some(data) = files.get(arg).cloned() else {
                                let _ = w.write_all(b"550 Not found\r\n").await;
                                line.clear();
                                continue;
                            };
                            stats.retrs.fetch_add(1, Ordering::SeqCst);
                            *stats.last_path.lock().unwrap() = arg.to_string();
                            let start = (rest_off as usize).min(data.len());
                            rest_off = 0;

                            let data_stream = if let Some(dl) = pasv_dl.take() {
                                let _ = w.write_all(b"150 Opening passive data\r\n").await;
                                dl.accept().await.ok().map(|(s, _)| s)
                            } else if let Some(addr) = active_target.take() {
                                let _ = w.write_all(b"150 Opening active data\r\n").await;
                                TcpStream::connect(addr).await.ok()
                            } else {
                                let _ = w.write_all(b"425 No data channel\r\n").await;
                                line.clear();
                                continue;
                            };

                            let mut aborted = false;
                            if let Some(mut ds) = data_stream {
                                for chunk in data[start..].chunks(16 * 1024) {
                                    if chunk_delay_ms > 0 {
                                        sleep(Duration::from_millis(chunk_delay_ms)).await;
                                    }
                                    if ds.write_all(chunk).await.is_err() {
                                        aborted = true;
                                        break;
                                    }
                                }
                                let _ = ds.shutdown().await;
                            }
                            if aborted {
                                let _ = w.write_all(b"426 Transfer aborted\r\n").await;
                            } else {
                                let _ = w.write_all(b"226 Transfer complete\r\n").await;
                            }
                        }
                        "QUIT" => {
                            let _ = w.write_all(b"221 Bye\r\n").await;
                            break;
                        }
                        _ => {
                            let _ = w.write_all(b"502 Not implemented\r\n").await;
                        }
                    }
                    line.clear();
                }
            });
        }
    });

    (port, stats)
}

/// Spawn a mock FTP Gateway proxy (`USER gw_user` / `PASS gw_pass`, then `USER user@host:port` / `PASS pass`).
pub async fn spawn_mock_ftp_gateway(
    gw_auth: (String, String),
    expected_target_user_at_host: String,
    expected_target_pass: String,
    files: HashMap<String, Vec<u8>>,
) -> (u16, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let files = Arc::new(files);
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_srv = hits.clone();

    tokio::spawn(async move {
        while let Ok((sock, _)) = listener.accept().await {
            let files = files.clone();
            let gw_auth = gw_auth.clone();
            let exp_target_u = expected_target_user_at_host.clone();
            let exp_target_p = expected_target_pass.clone();
            let hits = hits_srv.clone();
            tokio::spawn(async move {
                let (r, mut w) = sock.into_split();
                let mut reader = BufReader::new(r);
                let _ = w.write_all(b"220 ADM FTP Gateway Proxy\r\n").await;
                let mut stage = 0u8; // 0=need gw user, 1=need gw pass, 2=need target user@host, 3=need target pass, 4=authed
                let mut rest_off = 0u64;
                let mut dl: Option<TcpListener> = None;
                let mut line = String::new();

                while reader.read_line(&mut line).await.unwrap_or(0) > 0 {
                    let cmd = line.trim();
                    let (verb, arg) = cmd
                        .split_once(' ')
                        .map(|(v, a)| (v.to_ascii_uppercase(), a.trim()))
                        .unwrap_or_else(|| (cmd.to_ascii_uppercase(), ""));
                    match verb.as_str() {
                        "USER" if stage == 0 => {
                            if arg == gw_auth.0 {
                                stage = 1;
                                let _ = w.write_all(b"331 Gateway password\r\n").await;
                            } else {
                                let _ = w.write_all(b"530 Bad gateway user\r\n").await;
                            }
                        }
                        "PASS" if stage == 1 => {
                            if arg == gw_auth.1 {
                                stage = 2;
                                let _ = w.write_all(b"332 Need target USER@host\r\n").await;
                            } else {
                                let _ = w.write_all(b"530 Bad gateway pass\r\n").await;
                            }
                        }
                        "USER" if stage == 2 => {
                            if arg == exp_target_u {
                                stage = 3;
                                let _ = w.write_all(b"331 Target password\r\n").await;
                            } else {
                                let _ = w.write_all(b"530 Bad target user@host\r\n").await;
                            }
                        }
                        "PASS" if stage == 3 => {
                            if arg == exp_target_p {
                                stage = 4;
                                hits.fetch_add(1, Ordering::SeqCst);
                                let _ = w.write_all(b"230 Proxied login OK\r\n").await;
                            } else {
                                let _ = w.write_all(b"530 Bad target pass\r\n").await;
                            }
                        }
                        "TYPE" if stage == 4 => {
                            let _ = w.write_all(b"200 Binary\r\n").await;
                        }
                        "SIZE" if stage == 4 => {
                            if let Some(d) = files.get(arg) {
                                let _ = w.write_all(format!("213 {}\r\n", d.len()).as_bytes()).await;
                            } else {
                                let _ = w.write_all(b"550 Missing\r\n").await;
                            }
                        }
                        "EPSV" if stage == 4 => {
                            let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
                            let dp = l.local_addr().unwrap().port();
                            dl = Some(l);
                            let _ = w
                                .write_all(format!("229 Extended Passive (|||{dp}|)\r\n").as_bytes())
                                .await;
                        }
                        "REST" if stage == 4 => {
                            rest_off = arg.parse::<u64>().unwrap_or(0);
                            let _ = w.write_all(b"350 Restart OK\r\n").await;
                        }
                        "RETR" if stage == 4 => {
                            if let (Some(data), Some(l)) = (files.get(arg).cloned(), dl.take()) {
                                let _ = w.write_all(b"150 Opening proxied data\r\n").await;
                                let st = (rest_off as usize).min(data.len());
                                rest_off = 0;
                                if let Ok((mut ds, _)) = l.accept().await {
                                    let _ = ds.write_all(&data[st..]).await;
                                    let _ = ds.shutdown().await;
                                }
                                let _ = w.write_all(b"226 Transfer complete\r\n").await;
                            } else {
                                let _ = w.write_all(b"550 Missing\r\n").await;
                            }
                        }
                        "QUIT" => {
                            let _ = w.write_all(b"221 Bye\r\n").await;
                            break;
                        }
                        _ => {
                            let _ = w.write_all(b"500 Err\r\n").await;
                        }
                    }
                    line.clear();
                }
            });
        }
    });

    (port, hits)
}

fn parse_port_cmd(arg: &str) -> Option<SocketAddr> {
    let nums: Vec<u16> = arg
        .split(',')
        .filter_map(|s| s.trim().parse::<u16>().ok())
        .collect();
    if nums.len() != 6 {
        return None;
    }
    let ip = std::net::Ipv4Addr::new(nums[0] as u8, nums[1] as u8, nums[2] as u8, nums[3] as u8);
    let port = (nums[4] << 8) | nums[5];
    Some(SocketAddr::from((ip, port)))
}

fn parse_eprt_cmd(arg: &str) -> Option<SocketAddr> {
    let mut chars = arg.chars();
    let delim = chars.next()?;
    let parts: Vec<&str> = arg.split(delim).collect();
    if parts.len() < 4 {
        return None;
    }
    let ip: std::net::IpAddr = parts[2].parse().ok()?;
    let port: u16 = parts[3].parse().ok()?;
    Some(SocketAddr::new(ip, port))
}
