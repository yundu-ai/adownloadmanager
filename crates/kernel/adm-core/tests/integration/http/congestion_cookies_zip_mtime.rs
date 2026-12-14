use crate::mock_net;

use adm_core::{
    parse_http_date, AdmError, DownloadControl, DownloadEngine, DownloadRequest, ProgressEvent,
};
use crate::mock_net::zip::{
    build_test_zip, crc32, spawn_mutable_mtime_server, spawn_zip_preview_server,
};
use crate::mock_net::{make_payload, parse_range, read_http_head, temp_dir};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;
use tokio::time::{sleep, Duration, Instant};

#[tokio::test]
async fn http_429_retry_after_backs_off_shrinks_completes_and_restores_concurrency() {
    let payload = make_payload(7, 448 * 1024);
    let data = Arc::new(payload.clone());

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let active = Arc::new(AtomicUsize::new(0));
    let hits_429 = Arc::new(AtomicUsize::new(0));
    let first_429_at: Arc<Mutex<Option<Instant>>> = Arc::new(Mutex::new(None));
    let relaxed = Arc::new(AtomicBool::new(false));
    let peak_after_relax = Arc::new(AtomicUsize::new(0));

    let (sd, sa, sh, sf, sr, sp) = (
        data.clone(),
        active.clone(),
        hits_429.clone(),
        first_429_at.clone(),
        relaxed.clone(),
        peak_after_relax.clone(),
    );

    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let (data, active, hits, first, relaxed, peak) = (
                sd.clone(),
                sa.clone(),
                sh.clone(),
                sf.clone(),
                sr.clone(),
                sp.clone(),
            );
            tokio::spawn(async move {
                let Some((_, headers)) = read_http_head(&mut sock).await else {
                    return;
                };
                let total = data.len() as u64;
                let Some((start, end)) = parse_range(&headers, total) else {
                    return;
                };
                let slice = &data[start as usize..=end as usize];
                if slice.len() == 1 {
                    let hdr = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: 1\r\nContent-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\nETag: \"rl-v1\"\r\nConnection: close\r\n\r\n"
                    );
                    let _ = sock.write_all(hdr.as_bytes()).await;
                    let _ = sock.write_all(slice).await;
                    let _ = sock.shutdown().await;
                    return;
                }

                let cur = active.fetch_add(1, Ordering::SeqCst) + 1;
                let is_relaxed = first
                    .lock()
                    .unwrap()
                    .is_some_and(|t0| t0.elapsed() >= Duration::from_millis(1800));
                if is_relaxed {
                    relaxed.store(true, Ordering::SeqCst);
                }

                if !is_relaxed && cur > 1 {
                    active.fetch_sub(1, Ordering::SeqCst);
                    hits.fetch_add(1, Ordering::SeqCst);
                    first.lock().unwrap().get_or_insert_with(Instant::now);
                    let _ = sock
                        .write_all(b"HTTP/1.1 429 Too Many Requests\r\nRetry-After: 1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .await;
                    let _ = sock.shutdown().await;
                    return;
                }

                if relaxed.load(Ordering::SeqCst) {
                    peak.fetch_max(cur, Ordering::SeqCst);
                }
                let hdr = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\nETag: \"rl-v1\"\r\nConnection: close\r\n\r\n",
                    slice.len()
                );
                if sock.write_all(hdr.as_bytes()).await.is_ok() {
                    for chunk in slice.chunks(16 * 1024) {
                        sleep(Duration::from_millis(120)).await;
                        if relaxed.load(Ordering::SeqCst) {
                            peak.fetch_max(active.load(Ordering::SeqCst), Ordering::SeqCst);
                        }
                        if sock.write_all(chunk).await.is_err() {
                            break;
                        }
                    }
                }
                let _ = sock.shutdown().await;
                active.fetch_sub(1, Ordering::SeqCst);
            });
        }
    });

    let tmp = temp_dir("429");
    let out_path = tmp.join("rate_limited.bin");
    let mut req = DownloadRequest::new(format!("http://{addr}/rate_limited.bin"), &out_path);
    req.max_connections = 4;
    req.min_split_size = 32 * 1024;
    req.max_retries = 1; // Short error budget proves 429 uses its dedicated congestion budget.

    let started = Instant::now();
    let engine = DownloadEngine::new().unwrap();
    let summary = engine
        .download(req, DownloadControl::new(None), None)
        .await
        .expect("429 adaptive download should complete cleanly");

    assert_eq!(summary.total_bytes, payload.len() as u64);
    assert_eq!(std::fs::read(&out_path).unwrap(), payload);
    assert!(hits_429.load(Ordering::SeqCst) >= 2);
    assert!(started.elapsed() >= Duration::from_millis(1500));
    assert!(
        peak_after_relax.load(Ordering::SeqCst) >= 2,
        "expected concurrency to restore to >=2 after healthy window, got {}",
        peak_after_relax.load(Ordering::SeqCst)
    );
    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn permanent_http_429_terminates_cleanly_when_budget_exhausted() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let hits = Arc::new(AtomicUsize::new(0));
    let sh = hits.clone();
    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let hits = sh.clone();
            tokio::spawn(async move {
                if read_http_head(&mut sock).await.is_some() {
                    hits.fetch_add(1, Ordering::SeqCst);
                    let _ = sock
                        .write_all(b"HTTP/1.1 429 Too Many Requests\r\nRetry-After: 0\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .await;
                    let _ = sock.shutdown().await;
                }
            });
        }
    });

    let tmp = temp_dir("perm429");
    let req = DownloadRequest::new(format!("http://{addr}/always429.bin"), tmp.join("out.bin"));
    let engine = DownloadEngine::new().unwrap();
    let err = engine
        .download(req, DownloadControl::new(None), None)
        .await
        .unwrap_err();
    assert!(matches!(err, AdmError::HttpStatus { status: 429, .. }));
    assert!(
        hits.load(Ordering::SeqCst) > 5,
        "429 budget should be more generous than the 5-retry counter"
    );
    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn redirect_chain_cookies_flow_across_hops_and_segments_without_leaking_between_tasks() {
    let payload_a = make_payload(3, 192 * 1024);
    let payload_b = make_payload(99, 64 * 1024);

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let task_a_segment_hits = Arc::new(AtomicUsize::new(0));
    let task_b_cookies_seen: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let (sa, sb, seg_hits, b_seen) = (
        Arc::new(payload_a.clone()),
        Arc::new(payload_b.clone()),
        task_a_segment_hits.clone(),
        task_b_cookies_seen.clone(),
    );

    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let (sa, sb, seg_hits, b_seen) =
                (sa.clone(), sb.clone(), seg_hits.clone(), b_seen.clone());
            tokio::spawn(async move {
                let Some((req_line, headers)) = read_http_head(&mut sock).await else {
                    return;
                };
                let path = req_line.split_whitespace().nth(1).unwrap_or("/");
                let cookie = headers.get("cookie").cloned().unwrap_or_default();

                match path {
                    "/task-a/start" => {
                        let _ = sock
                            .write_all(
                                b"HTTP/1.1 302 Found\r\nLocation: /task-a/hop2\r\n\
                                  Set-Cookie: sid=hop1_val; Path=/\r\n\
                                  Set-Cookie: gate=pass1; Path=/task-a\r\n\
                                  Content-Length: 0\r\nConnection: close\r\n\r\n",
                            )
                            .await;
                    }
                    "/task-a/hop2" => {
                        if !cookie.contains("caller=keep")
                            || !cookie.contains("sid=hop1_val")
                            || !cookie.contains("gate=pass1")
                        {
                            let _ = sock
                                .write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                                .await;
                        } else {
                            let _ = sock
                                .write_all(
                                    b"HTTP/1.1 302 Found\r\nLocation: /task-a/payload.bin\r\n\
                                      Set-Cookie: sid=hop2_updated; Path=/\r\n\
                                      Set-Cookie: final_tok=ok; Path=/task-a\r\n\
                                      Content-Length: 0\r\nConnection: close\r\n\r\n",
                                )
                                .await;
                        }
                    }
                    "/task-a/payload.bin" => {
                        if !cookie.contains("caller=keep")
                            || !cookie.contains("sid=hop2_updated")
                            || !cookie.contains("gate=pass1")
                            || !cookie.contains("final_tok=ok")
                        {
                            let _ = sock
                                .write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                                .await;
                        } else {
                            let total = sa.len() as u64;
                            let (start, end) =
                                parse_range(&headers, total).unwrap_or((0, total - 1));
                            let slice = &sa[start as usize..=end as usize];
                            if slice.len() > 1 {
                                seg_hits.fetch_add(1, Ordering::SeqCst);
                            }
                            let hdr = format!(
                                "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                                slice.len()
                            );
                            if sock.write_all(hdr.as_bytes()).await.is_ok() {
                                for chunk in slice.chunks(16 * 1024) {
                                    if slice.len() > 1 {
                                        sleep(Duration::from_millis(8)).await;
                                    }
                                    if sock.write_all(chunk).await.is_err() {
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    "/task-b/other.bin" => {
                        if !cookie.is_empty() {
                            b_seen.lock().unwrap().push(cookie);
                        }
                        mock_net::write_range_response(&mut sock, &headers, &sb, false).await;
                    }
                    _ => {
                        let _ = sock
                            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                            .await;
                    }
                }
                let _ = sock.shutdown().await;
            });
        }
    });

    let tmp = temp_dir("cookie");
    let out_a = tmp.join("a.bin");
    let out_b = tmp.join("b.bin");
    let engine = DownloadEngine::new().unwrap();

    let mut req_a = DownloadRequest::new(format!("http://{addr}/task-a/start"), &out_a);
    req_a.max_connections = 3;
    req_a.min_split_size = 32 * 1024;
    req_a.headers.insert("Cookie".into(), "caller=keep; sid=stale".into());

    let sum_a = engine
        .download(req_a, DownloadControl::new(None), None)
        .await
        .expect("task A should follow redirects with captured cookies");
    assert_eq!(std::fs::read(&out_a).unwrap(), payload_a);
    assert!(sum_a.final_url.ends_with("/task-a/payload.bin"));
    assert!(task_a_segment_hits.load(Ordering::SeqCst) >= 2);

    let req_b = DownloadRequest::new(format!("http://{addr}/task-b/other.bin"), &out_b);
    engine
        .download(req_b, DownloadControl::new(None), None)
        .await
        .expect("task B should succeed cleanly");
    assert_eq!(std::fs::read(&out_b).unwrap(), payload_b);
    assert!(
        task_b_cookies_seen.lock().unwrap().is_empty(),
        "Task A redirect cookies leaked into Task B"
    );
    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn timestamp_controls_cover_ignore_mtime_on_resume_and_set_file_mtime_from_server() {
    let payload = make_payload(5, 256 * 1024);
    let server_lm = Arc::new(Mutex::new("Mon, 01 Jan 2024 00:00:00 GMT".to_string()));
    let (addr, recorded_ranges) =
        spawn_mutable_mtime_server(Arc::new(payload.clone()), server_lm.clone()).await;

    let tmp = temp_dir("mtime");
    let url = format!("http://{addr}/archive.bin");
    let engine = DownloadEngine::new().unwrap();

    let out_resume = tmp.join("resume_ignore.bin");
    let mut req1 = DownloadRequest::new(&url, &out_resume);
    req1.max_connections = 1;
    let ctrl = DownloadControl::new(None);
    let cancel_ctrl = ctrl.clone();
    let (tx, mut rx) = tokio::sync::broadcast::channel::<ProgressEvent>(32);
    tokio::spawn(async move {
        while let Ok(ev) = rx.recv().await {
            if ev.downloaded_bytes >= 64 * 1024 {
                cancel_ctrl.cancel();
                break;
            }
        }
    });
    assert!(matches!(
        engine.download(req1, ctrl, Some(tx)).await.unwrap_err(),
        AdmError::Cancelled
    ));

    let out_strict = tmp.join("resume_strict.bin");
    std::fs::copy(
        adm_core::part_path_for(&out_resume),
        adm_core::part_path_for(&out_strict),
    )
    .unwrap();
    std::fs::copy(
        adm_core::checkpoint_path_for(&out_resume),
        adm_core::checkpoint_path_for(&out_strict),
    )
    .unwrap();

    let target_lm = "Wed, 21 Oct 2015 07:28:00 GMT";
    *server_lm.lock().unwrap() = target_lm.to_string();

    // Strict mode (`ignore_server_mtime_on_resume = false`): rejects stale checkpoint & restarts at byte 0.
    recorded_ranges.lock().unwrap().clear();
    let mut strict_req = DownloadRequest::new(&url, &out_strict);
    strict_req.max_connections = 1;
    let strict_sum = engine
        .download(strict_req, DownloadControl::new(None), None)
        .await
        .unwrap();
    assert!(!strict_sum.resumed_from_checkpoint);
    assert_eq!(std::fs::read(&out_strict).unwrap(), payload);
    assert!(recorded_ranges.lock().unwrap().iter().any(|(s, _, _)| *s == 0));

    // Permissive mode + mtime sync: resumes remaining bytes, omits Last-Modified If-Range, and applies server mtime.
    recorded_ranges.lock().unwrap().clear();
    let mut perm_req = DownloadRequest::new(&url, &out_resume);
    perm_req.max_connections = 2;
    perm_req.min_split_size = 32 * 1024;
    perm_req.ignore_server_mtime_on_resume = true;
    perm_req.set_file_mtime_from_server = true;
    let perm_sum = engine
        .download(perm_req, DownloadControl::new(None), None)
        .await
        .unwrap();
    assert!(perm_sum.resumed_from_checkpoint);
    assert_eq!(std::fs::read(&out_resume).unwrap(), payload);
    {
        let ranges = recorded_ranges.lock().unwrap();
        assert!(!ranges.is_empty());
        assert!(ranges.iter().all(|(s, _, if_r)| *s > 0 && if_r.is_none()));
    }

    let expected_mtime = parse_http_date(target_lm).unwrap();
    let actual_mtime = std::fs::metadata(&out_resume).unwrap().modified().unwrap();
    let diff = actual_mtime
        .duration_since(expected_mtime)
        .or_else(|_| expected_mtime.duration_since(actual_mtime))
        .unwrap();
    assert!(diff <= Duration::from_secs(1), "mtime diff too large: {diff:?}");

    let strict_mtime = std::fs::metadata(&out_strict).unwrap().modified().unwrap();
    assert!(SystemTime::now().duration_since(strict_mtime).unwrap_or_default() < Duration::from_secs(60));
    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn remote_zip_preview_fetches_only_tail_and_handles_large_cd_extra_range() {
    let big_a = make_payload(1, 140 * 1024);
    let big_b = make_payload(2, 120 * 1024);
    let readme = b"Hello ADM remote ZIP preview!";
    let built = build_test_zip(&[
        ("docs/", &[]),
        ("docs/readme.txt", readme),
        ("assets/big_a.bin", &big_a),
        ("assets/big_b.bin", &big_b),
    ]);

    // Build a second ZIP whose Central Directory exceeds 65,557 bytes (1,200 entries * ~70B > 80 KiB)
    // preceded by a 100 KiB payload so we exercise the targeted 2nd CD Range fetch without reading payload!
    let large_payload = make_payload(4, 100 * 1024);
    let many_names: Vec<String> = (0..1200)
        .map(|i| format!("pkg/subdir/entry_{i:04}.dat"))
        .collect();
    let mut many_entries: Vec<(&str, &[u8])> = vec![("payload/blob.bin", &large_payload)];
    for name in &many_names {
        many_entries.push((name.as_str(), b"x"));
    }
    let large_cd_zip = build_test_zip(&many_entries);

    let (addr, requested_ranges) = spawn_zip_preview_server(
        Arc::new(built.bytes.clone()),
        Arc::new(large_cd_zip.bytes.clone()),
    )
    .await;
    let engine = DownloadEngine::new().unwrap();

    // 1. Standard ZIP preview: 4 entries, ZERO overlap with middle payload of `assets/big_a.bin`.
    let preview = engine
        .preview_remote_zip(&format!("http://{addr}/bundle.zip"), &HashMap::new(), None, None, Duration::from_secs(10))
        .await
        .expect("remote ZIP preview should succeed");
    assert_eq!(preview.total_archive_bytes, built.bytes.len() as u64);
    assert_eq!(preview.entries.len(), 4);
    assert_eq!(preview.entries[0].path, "docs/");
    assert!(preview.entries[0].is_dir);
    assert_eq!(preview.entries[1].path, "docs/readme.txt");
    assert_eq!(preview.entries[1].crc32, crc32(readme));
    assert_eq!(preview.entries[2].uncompressed_size, big_a.len() as u64);
    assert_eq!(preview.entries[3].uncompressed_size, big_b.len() as u64);

    let (_, big_a_start, big_a_end) = built
        .payload_ranges
        .iter()
        .find(|(n, _, _)| n == "assets/big_a.bin")
        .unwrap();
    for (p, s, e) in requested_ranges.lock().unwrap().iter() {
        if p == "/bundle.zip" {
            assert!(!(*s < *big_a_end && (*e + 1) > *big_a_start));
        }
    }

    // 2. Large Central Directory (>65,557 bytes) triggers targeted 2nd CD Range fetch without touching blob payload!
    let large_preview = engine
        .preview_remote_zip(&format!("http://{addr}/large-cd.zip"), &HashMap::new(), None, None, Duration::from_secs(10))
        .await
        .expect("large-CD ZIP preview should succeed via second targeted Range fetch");
    assert_eq!(large_preview.entries.len(), 1201);
    assert_eq!(large_preview.entries[0].path, "payload/blob.bin");
    assert_eq!(large_preview.entries[0].uncompressed_size, large_payload.len() as u64);
    assert_eq!(large_preview.entries[1200].path, "pkg/subdir/entry_1199.dat");

    let (_, blob_start, blob_end) = large_cd_zip
        .payload_ranges
        .iter()
        .find(|(n, _, _)| n == "payload/blob.bin")
        .unwrap();
    let large_reqs: Vec<(u64, u64)> = requested_ranges
        .lock()
        .unwrap()
        .iter()
        .filter(|(p, _, _)| p == "/large-cd.zip")
        .map(|(_, s, e)| (*s, *e))
        .collect();
    assert_eq!(large_reqs.len(), 3, "expected probe + tail + 1 CD fetch, got {large_reqs:?}");
    for (s, e) in large_reqs {
        assert!(!(s < *blob_end && (e + 1) > *blob_start));
    }

    // 3. Clean error messages for non-ZIP and non-Range responses.
    let non_zip_err = engine
        .preview_remote_zip(&format!("http://{addr}/not-a-zip.txt"), &HashMap::new(), None, None, Duration::from_secs(5))
        .await
        .unwrap_err();
    assert!(non_zip_err.to_string().contains("not a valid ZIP archive"));

    let no_range_err = engine
        .preview_remote_zip(&format!("http://{addr}/no-range.zip"), &HashMap::new(), None, None, Duration::from_secs(5))
        .await
        .unwrap_err();
    assert!(no_range_err.to_string().contains("Range"));
}
