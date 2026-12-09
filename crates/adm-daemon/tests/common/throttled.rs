#![allow(dead_code)]

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::time::{sleep, Duration};

pub fn make_payload(seed: u8, len: usize) -> Vec<u8> {
    (0..len)
        .map(|i| ((i as u32 * 31 + seed as u32 * 17) & 0xFF) as u8)
        .collect()
}

pub struct ThrottledServer {
    base_url: String,
    release_tx: watch::Sender<bool>,
    active_files: Arc<Mutex<HashSet<String>>>,
    max_observed_files: Arc<AtomicUsize>,
}

impl ThrottledServer {
    pub async fn spawn(files: HashMap<String, Vec<u8>>, chunk_delay_ms: u64) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (release_tx, release_rx) = watch::channel(false);
        let active_files = Arc::new(Mutex::new(HashSet::<String>::new()));
        let max_observed_files = Arc::new(AtomicUsize::new(0));

        let files = Arc::new(files);
        let active_bg = active_files.clone();
        let max_bg = max_observed_files.clone();

        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let files = files.clone();
                let mut rx = release_rx.clone();
                let active_bg = active_bg.clone();
                let max_bg = max_bg.clone();

                tokio::spawn(async move {
                    let mut buf = vec![0u8; 4096];
                    let Ok(n) = sock.read(&mut buf).await else {
                        return;
                    };
                    if n == 0 {
                        return;
                    }
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let first_line = req.lines().next().unwrap_or("");
                    let path = first_line
                        .split_whitespace()
                        .nth(1)
                        .unwrap_or("/")
                        .trim_start_matches('/')
                        .to_string();

                    let Some(data) = files.get(&path) else {
                        let _ = sock
                            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                            .await;
                        return;
                    };

                    let mut range: Option<(u64, u64)> = None;
                    for line in req.lines() {
                        if let Some(rest) = line
                            .strip_prefix("range: bytes=")
                            .or_else(|| line.strip_prefix("Range: bytes="))
                        {
                            if let Some((s, e)) = rest.trim().split_once('-') {
                                let start = s.parse::<u64>().unwrap_or(0);
                                let end = if e.is_empty() {
                                    data.len() as u64 - 1
                                } else {
                                    e.parse::<u64>().unwrap_or(data.len() as u64 - 1)
                                };
                                range = Some((start, end.min(data.len() as u64 - 1)));
                            }
                        }
                    }

                    let total = data.len() as u64;
                    let (start, end, status) = match range {
                        Some((s, e)) => (s, e, "HTTP/1.1 206 Partial Content"),
                        None => (0, total - 1, "HTTP/1.1 200 OK"),
                    };
                    let slice = &data[start as usize..=end as usize];
                    let hdr = format!(
                        "{status}\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\nETag: \"t05-{path}\"\r\nConnection: close\r\n\r\n",
                        slice.len()
                    );
                    if sock.write_all(hdr.as_bytes()).await.is_err() {
                        return;
                    }

                    if slice.len() <= 1 {
                        let _ = sock.write_all(slice).await;
                        let _ = sock.shutdown().await;
                        return;
                    }

                    struct ActiveGuard {
                        set: Arc<Mutex<HashSet<String>>>,
                        key: String,
                    }
                    impl Drop for ActiveGuard {
                        fn drop(&mut self) {
                            if let Ok(mut g) = self.set.lock() {
                                g.remove(&self.key);
                            }
                        }
                    }

                    {
                        let mut g = active_bg.lock().unwrap();
                        g.insert(path.clone());
                        let cur = g.len();
                        max_bg.fetch_max(cur, Ordering::SeqCst);
                    }
                    let _guard = ActiveGuard {
                        set: active_bg,
                        key: path.clone(),
                    };

                    let chunk_size = 16 * 1024;
                    let mut offset = 0usize;
                    let first_end = chunk_size.min(slice.len());
                    if sock.write_all(&slice[offset..first_end]).await.is_err() {
                        return;
                    }
                    offset = first_end;

                    while !*rx.borrow() {
                        if rx.changed().await.is_err() {
                            return;
                        }
                    }

                    while offset < slice.len() {
                        if chunk_delay_ms > 0 {
                            sleep(Duration::from_millis(chunk_delay_ms)).await;
                        }
                        let next_end = (offset + chunk_size).min(slice.len());
                        if sock.write_all(&slice[offset..next_end]).await.is_err() {
                            return;
                        }
                        offset = next_end;
                    }
                    let _ = sock.shutdown().await;
                });
            }
        });

        Self {
            base_url: format!("http://{addr}"),
            release_tx,
            active_files,
            max_observed_files,
        }
    }

    pub fn url(&self, name: &str) -> String {
        format!("{}/{name}", self.base_url)
    }

    pub fn release(&self) {
        let _ = self.release_tx.send(true);
    }

    pub fn reset_max_observed(&self) {
        self.max_observed_files.store(0, Ordering::SeqCst);
    }

    pub fn max_observed(&self) -> usize {
        self.max_observed_files.load(Ordering::SeqCst)
    }

    pub fn current_active(&self) -> usize {
        self.active_files.lock().unwrap().len()
    }
}
