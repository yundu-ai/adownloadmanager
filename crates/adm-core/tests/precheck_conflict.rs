use adm_core::{
    AdmError, ConflictPolicy, DownloadControl, DownloadEngine, DownloadRequest, ProxyConfig,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "adm_precheck_{tag}_{}_{}",
        std::process::id(),
        uuid::Uuid::new_v4()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

struct CountingServer {
    url: String,
    probe_reqs: Arc<AtomicUsize>,
    body_reqs: Arc<AtomicUsize>,
}

async fn spawn_counting_range_server(
    payload: Arc<Vec<u8>>,
    disposition_filename: Option<&str>,
) -> CountingServer {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let probe_reqs = Arc::new(AtomicUsize::new(0));
    let body_reqs = Arc::new(AtomicUsize::new(0));
    let probe_srv = probe_reqs.clone();
    let body_srv = body_reqs.clone();
    let disp = disposition_filename.map(str::to_string);

    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let data = payload.clone();
            let probe_c = probe_srv.clone();
            let body_c = body_srv.clone();
            let disp = disp.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 4096];
                let Ok(n) = sock.read(&mut buf).await else {
                    return;
                };
                if n == 0 {
                    return;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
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
                if slice.len() == 1 && start == 0 {
                    probe_c.fetch_add(1, Ordering::SeqCst);
                } else {
                    body_c.fetch_add(1, Ordering::SeqCst);
                }

                let cd_line = disp
                    .as_deref()
                    .map(|f| format!("Content-Disposition: attachment; filename=\"{f}\"\r\n"))
                    .unwrap_or_default();
                let hdr = format!(
                    "{status}\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\n{cd_line}ETag: \"precheck-v1\"\r\nConnection: close\r\n\r\n",
                    slice.len()
                );
                let _ = sock.write_all(hdr.as_bytes()).await;
                let _ = sock.write_all(slice).await;
                let _ = sock.shutdown().await;
            });
        }
    });

    CountingServer {
        url: format!("http://{addr}/download?id=1"),
        probe_reqs,
        body_reqs,
    }
}

async fn spawn_single_stream_server(payload: Arc<Vec<u8>>) -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let req_count = Arc::new(AtomicUsize::new(0));
    let req_srv = req_count.clone();

    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let data = payload.clone();
            let count = req_srv.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 4096];
                let Ok(n) = sock.read(&mut buf).await else {
                    return;
                };
                if n == 0 {
                    return;
                }
                count.fetch_add(1, Ordering::SeqCst);
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    data.len()
                );
                if sock.write_all(hdr.as_bytes()).await.is_err() {
                    return;
                }
                for chunk in data.chunks(16 * 1024) {
                    if sock.write_all(chunk).await.is_err() {
                        return;
                    }
                }
                let _ = sock.shutdown().await;
            });
        }
    });

    (format!("http://{addr}/stream.bin"), req_count)
}

#[tokio::test]
async fn range_skip_and_ask_precheck_abort_before_fetching_any_body_bytes() {
    let dir = temp_dir("range_skip_ask");
    let payload: Vec<u8> = (0..(128 * 1024)).map(|i| (i & 0xFF) as u8).collect();
    let server = spawn_counting_range_server(Arc::new(payload.clone()), Some("resolved.bin")).await;
    let engine = DownloadEngine::with_proxy(&ProxyConfig::Direct).unwrap();

    // 1. Skip with explicit path: 1 probe, 0 body GETs, no .admpart
    let target = dir.join("existing.bin");
    std::fs::write(&target, b"ORIGINAL").unwrap();
    let mut req_skip = DownloadRequest::new(&server.url, &target);
    req_skip.conflict_policy = ConflictPolicy::Skip;
    let summary = engine
        .download(req_skip, DownloadControl::new(None), None)
        .await
        .expect("Skip should succeed");
    assert!(summary.skipped);
    assert_eq!(summary.total_bytes, 0);
    assert_eq!(server.probe_reqs.load(Ordering::SeqCst), 1);
    assert_eq!(
        server.body_reqs.load(Ordering::SeqCst),
        0,
        "Skip must issue ZERO body GET requests after probe"
    );
    assert!(!adm_core::part_path_for(&target).exists());
    assert_eq!(std::fs::read(&target).unwrap(), b"ORIGINAL");

    // 2. Ask with explicit path: 1 more probe, still 0 body GETs, no .admpart
    let mut req_ask = DownloadRequest::new(&server.url, &target);
    req_ask.conflict_policy = ConflictPolicy::Ask;
    let err = engine
        .download(req_ask, DownloadControl::new(None), None)
        .await
        .expect_err("Ask must return FileConflict before downloading body");
    assert!(matches!(err, AdmError::FileConflict { .. }));
    assert_eq!(server.probe_reqs.load(Ordering::SeqCst), 2);
    assert_eq!(
        server.body_reqs.load(Ordering::SeqCst),
        0,
        "Ask must issue ZERO body GET requests after probe"
    );
    assert!(!adm_core::part_path_for(&target).exists());

    // 3. AutoRename picks numbered target before downloading & keeps original intact
    let mut req_rename = DownloadRequest::new(&server.url, &target);
    req_rename.conflict_policy = ConflictPolicy::AutoRename;
    let renamed = engine
        .download(req_rename, DownloadControl::new(None), None)
        .await
        .expect("AutoRename should succeed");
    assert!(!renamed.skipped);
    assert_eq!(renamed.output_path, dir.join("existing (1).bin"));
    assert_eq!(std::fs::read(&target).unwrap(), b"ORIGINAL");
    assert_eq!(std::fs::read(&renamed.output_path).unwrap(), payload);
    assert!(server.body_reqs.load(Ordering::SeqCst) >= 1);

    // 4. Probe-resolved Content-Disposition filename checked BEFORE body fetch
    let resolved_path = dir.join("resolved.bin");
    std::fs::write(&resolved_path, b"EXISTING_RESOLVED").unwrap();
    let body_before = server.body_reqs.load(Ordering::SeqCst);
    let mut req_cd = DownloadRequest::new(&server.url, dir.join("download"));
    req_cd.allow_probe_filename_override = true;
    req_cd.conflict_policy = ConflictPolicy::Skip;
    let cd_summary = engine
        .download(req_cd, DownloadControl::new(None), None)
        .await
        .expect("probe-resolved Skip should succeed");
    assert!(cd_summary.skipped);
    assert_eq!(cd_summary.output_path, resolved_path);
    assert_eq!(
        server.body_reqs.load(Ordering::SeqCst),
        body_before,
        "probe-resolved Skip must issue ZERO body GET requests"
    );
    assert_eq!(std::fs::read(&resolved_path).unwrap(), b"EXISTING_RESOLVED");

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn single_stream_precheck_skips_and_asks_without_creating_part_file() {
    let dir = temp_dir("single_stream");
    let payload: Vec<u8> = (0..(64 * 1024)).map(|i| ((i * 7) & 0xFF) as u8).collect();
    let (url, req_count) = spawn_single_stream_server(Arc::new(payload.clone())).await;
    let engine = DownloadEngine::with_proxy(&ProxyConfig::Direct).unwrap();

    let target = dir.join("stream.bin");
    std::fs::write(&target, b"KEEP_STREAM").unwrap();

    let mut req_skip = DownloadRequest::new(&url, &target);
    req_skip.conflict_policy = ConflictPolicy::Skip;
    let summary = engine
        .download(req_skip, DownloadControl::new(None), None)
        .await
        .expect("single-stream Skip should succeed");
    assert!(summary.skipped);
    assert_eq!(summary.total_bytes, 0);
    assert_eq!(req_count.load(Ordering::SeqCst), 1);
    assert!(!adm_core::part_path_for(&target).exists());
    assert_eq!(std::fs::read(&target).unwrap(), b"KEEP_STREAM");

    let mut req_ask = DownloadRequest::new(&url, &target);
    req_ask.conflict_policy = ConflictPolicy::Ask;
    let err = engine
        .download(req_ask, DownloadControl::new(None), None)
        .await
        .expect_err("single-stream Ask must return FileConflict");
    assert!(matches!(err, AdmError::FileConflict { .. }));
    assert!(!adm_core::part_path_for(&target).exists());
    assert_eq!(std::fs::read(&target).unwrap(), b"KEEP_STREAM");

    let mut req_overwrite = DownloadRequest::new(&url, &target);
    req_overwrite.conflict_policy = ConflictPolicy::Overwrite;
    let ow = engine
        .download(req_overwrite, DownloadControl::new(None), None)
        .await
        .expect("single-stream Overwrite should succeed");
    assert!(!ow.skipped);
    assert_eq!(std::fs::read(&target).unwrap(), payload);

    let _ = std::fs::remove_dir_all(&dir);
}
