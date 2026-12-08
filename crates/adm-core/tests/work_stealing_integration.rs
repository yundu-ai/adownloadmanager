use adm_core::{DownloadControl, DownloadEngine, DownloadRequest};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::{sleep, Duration};

/// Minimal HTTP/1.1 server supporting `Range: bytes=start-end` and `ETag`,
/// optionally throttling the first non-probe connection to trigger dynamic work-stealing.
async fn spawn_range_server(payload: Arc<Vec<u8>>, throttle_first_range: bool) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let conn_counter = Arc::new(AtomicUsize::new(0));

    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let data = payload.clone();
            let counter = conn_counter.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 4096];
                let Ok(n) = socket.read(&mut buf).await else {
                    return;
                };
                if n == 0 {
                    return;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                let mut range_hdr: Option<(u64, u64)> = None;
                for line in req.lines() {
                    if let Some(rest) = line.strip_prefix("range: bytes=").or_else(|| line.strip_prefix("Range: bytes=")) {
                        let rest = rest.trim();
                        if let Some((s, e)) = rest.split_once('-') {
                            let start = s.parse::<u64>().unwrap_or(0);
                            let end = if e.is_empty() {
                                data.len() as u64 - 1
                            } else {
                                e.parse::<u64>().unwrap_or(data.len() as u64 - 1)
                            };
                            range_hdr = Some((start, end.min(data.len() as u64 - 1)));
                        }
                    }
                }

                let total = data.len() as u64;
                let (start, end, status_line) = match range_hdr {
                    Some((s, e)) => (s, e, "HTTP/1.1 206 Partial Content"),
                    None => (0, total - 1, "HTTP/1.1 200 OK"),
                };
                let slice = &data[start as usize..=end as usize];
                let is_probe = slice.len() == 1;
                let idx = if is_probe {
                    0
                } else {
                    counter.fetch_add(1, Ordering::SeqCst) + 1
                };

                let header = format!(
                    "{status_line}\r\n\
                     Content-Length: {}\r\n\
                     Content-Range: bytes {start}-{end}/{total}\r\n\
                     Accept-Ranges: bytes\r\n\
                     ETag: \"adm-test-v1\"\r\n\
                     Content-Disposition: attachment; filename=\"sample.bin\"\r\n\
                     Connection: close\r\n\r\n",
                    slice.len()
                );
                if socket.write_all(header.as_bytes()).await.is_err() {
                    return;
                }

                // Stream in 16 KiB chunks; throttle worker #1 to guarantee work-stealing occurs!
                for chunk in slice.chunks(16 * 1024) {
                    if throttle_first_range && idx == 1 {
                        sleep(Duration::from_millis(12)).await;
                    }
                    if socket.write_all(chunk).await.is_err() {
                        return;
                    }
                }
                let _ = socket.shutdown().await;
            });
        }
    });

    format!("http://{addr}/sample.bin")
}

#[tokio::test]
async fn end_to_end_dynamic_work_stealing_download_matches_exact_bytes() {
    let payload: Vec<u8> = (0..(512 * 1024)).map(|i| ((i * 31 + 17) & 0xFF) as u8).collect();
    let url = spawn_range_server(Arc::new(payload.clone()), true).await;

    let tmp_dir = std::env::temp_dir().join(format!("adm_test_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let out_path = tmp_dir.join("downloaded.bin");

    let mut req = DownloadRequest::new(url, &out_path);
    req.max_connections = 4;
    req.min_split_size = 32 * 1024; // 32 KiB split threshold

    let engine = DownloadEngine::new().unwrap();
    let summary = engine
        .download(req, DownloadControl::new(None), None)
        .await
        .unwrap();

    assert!(summary.used_dynamic_segmentation);
    assert_eq!(summary.total_bytes, payload.len() as u64);
    assert!(
        summary.total_splits >= 2,
        "expected dynamic work-stealing splits, got {}",
        summary.total_splits
    );

    let disk_bytes = std::fs::read(&out_path).unwrap();
    assert_eq!(disk_bytes.len(), payload.len());
    assert_eq!(disk_bytes, payload);

    let _ = std::fs::remove_dir_all(&tmp_dir);
}
