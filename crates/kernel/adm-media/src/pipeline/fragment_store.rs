//! Persistent disk-backed Media Fragment store for constant-memory streaming and true resume.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const INDEX_JSON_NAME: &str = "index.json";
const INDEX_LOG_NAME: &str = "index.log";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FragmentIndex {
    pub manifest_url: String,
    /// Map of fragment key (e.g., `"v_init"`, `"v_000001"`) -> persisted byte length.
    pub completed: BTreeMap<String, u64>,
}

/// Deterministic work directory path next to a media output file so pauses/restarts reuse fragments.
pub fn default_media_work_dir(output_path: &Path) -> PathBuf {
    let mut os = output_path.as_os_str().to_os_string();
    os.push(".admmedia");
    PathBuf::from(os)
}

/// Deterministic Media Fragment work directory placed inside `temp_dir` when configured,
/// otherwise beside `output_path` (`<output>.admmedia`).
pub fn media_work_dir_in_temp(output_path: &Path, temp_dir: Option<&Path>) -> PathBuf {
    let Some(dir) = temp_dir.filter(|p| !p.as_os_str().is_empty()) else {
        return default_media_work_dir(output_path);
    };
    dir.join(format!("{}.admmedia", adm_core::temp_stem_for(output_path)))
}

struct FragmentIndexState {
    index: FragmentIndex,
    log: File,
}

pub struct FragmentStore {
    work_dir: PathBuf,
    state: Mutex<FragmentIndexState>,
}

impl FragmentStore {
    pub fn open(work_dir: PathBuf, manifest_url: &str) -> io::Result<Self> {
        fs::create_dir_all(&work_dir)?;
        let index_path = work_dir.join(INDEX_JSON_NAME);
        let mut index = if index_path.exists() {
            fs::read_to_string(&index_path)
                .ok()
                .and_then(|s| serde_json::from_str::<FragmentIndex>(&s).ok())
                .unwrap_or_else(|| FragmentIndex {
                    manifest_url: manifest_url.to_string(),
                    completed: BTreeMap::new(),
                })
        } else {
            let fresh = FragmentIndex {
                manifest_url: manifest_url.to_string(),
                completed: BTreeMap::new(),
            };
            // Write initial metadata once so legacy watchers checking `index.json` observe the
            // active work directory; per-fragment updates go exclusively to append-only `index.log`.
            if let Ok(json) = serde_json::to_vec(&fresh) {
                let tmp_idx = work_dir.join("index.json.tmp");
                let _ = fs::write(&tmp_idx, &json).and_then(|()| fs::rename(&tmp_idx, &index_path));
            }
            fresh
        };

        let log_path = work_dir.join(INDEX_LOG_NAME);
        let truncated_valid_len = replay_index_log(&log_path, &mut index)?;
        if let Some(valid_len) = truncated_valid_len {
            // Trim any partial trailing line left by an abrupt crash before appending new records.
            let f = OpenOptions::new().write(true).open(&log_path)?;
            f.set_len(valid_len)?;
        }
        let log = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)?;

        Ok(Self {
            work_dir,
            state: Mutex::new(FragmentIndexState { index, log }),
        })
    }

    pub fn work_dir(&self) -> &Path {
        &self.work_dir
    }

    pub fn fragment_path(&self, key: &str) -> PathBuf {
        self.work_dir.join(format!("{key}.frag"))
    }

    /// Check if a fragment is already recorded in the index AND present on disk with matching length.
    pub fn completed_fragment_len(&self, key: &str) -> Option<u64> {
        let expected_len = self.state.lock().unwrap().index.completed.get(key).copied()?;
        let path = self.fragment_path(key);
        let meta = fs::metadata(path).ok()?;
        if meta.len() == expected_len && expected_len > 0 {
            Some(expected_len)
        } else {
            None
        }
    }

    /// Atomically write a Media Fragment to disk and append an O(1) entry to `index.log`.
    pub fn write_fragment(&self, key: &str, bytes: &[u8]) -> io::Result<()> {
        let final_path = self.fragment_path(key);
        let tmp_path = self.work_dir.join(format!("{key}.frag.tmp"));
        {
            let mut f = File::create(&tmp_path)?;
            f.write_all(bytes)?;
        }
        fs::rename(&tmp_path, &final_path)?;

        let len = bytes.len() as u64;
        let line = format!("{key}\t{len}\n");
        let mut state = self.state.lock().unwrap();
        state.log.write_all(line.as_bytes())?;
        state.index.completed.insert(key.to_string(), len);
        Ok(())
    }

    /// Concatenate persisted fragments sequentially to `dest` using a fixed 64 KiB streaming buffer
    /// (constant memory footprint regardless of total video size).
    pub fn concat_fragments_to_file(&self, keys: &[String], dest: &Path) -> io::Result<u64> {
        if let Some(parent) = dest.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let mut out = File::create(dest)?;
        let mut buf = vec![0u8; 64 * 1024];
        let mut total = 0u64;
        for key in keys {
            let mut inp = File::open(self.fragment_path(key))?;
            loop {
                let n = inp.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                out.write_all(&buf[..n])?;
                total += n as u64;
            }
        }
        out.sync_data()?;
        Ok(total)
    }

    /// Non-blocking wrapper around [`Self::concat_fragments_to_file`] offloaded to Tokio's
    /// blocking thread pool so large media concatenations never stall async workers.
    pub async fn concat_fragments_to_file_async(
        self: &Arc<Self>,
        keys: Vec<String>,
        dest: PathBuf,
    ) -> io::Result<u64> {
        let store = Arc::clone(self);
        tokio::task::spawn_blocking(move || store.concat_fragments_to_file(&keys, &dest))
            .await
            .map_err(|e| io::Error::new(io::ErrorKind::Other, format!("concat task panicked: {e}")))?
    }

    /// Remove the entire temporary fragment directory once final remux + atomic rename succeed.
    pub fn cleanup(self) {
        let work_dir = self.work_dir;
        drop(self.state);
        let _ = fs::remove_dir_all(&work_dir);
    }
}

/// Replay append-only `index.log` into `index`, ignoring any incomplete trailing line without `\n`.
/// Returns `Some(valid_byte_len)` if the file ended with a truncated line that should be trimmed.
fn replay_index_log(log_path: &Path, index: &mut FragmentIndex) -> io::Result<Option<u64>> {
    let raw = match fs::read(log_path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let mut offset = 0usize;
    let mut valid_end = 0usize;
    while offset < raw.len() {
        let Some(rel_nl) = raw[offset..].iter().position(|&b| b == b'\n') else {
            // Truncated trailing line without `\n` (crash mid-write): ignore and request trim.
            return Ok(Some(valid_end as u64));
        };
        let line_bytes = &raw[offset..offset + rel_nl];
        let trimmed = line_bytes.strip_suffix(b"\r").unwrap_or(line_bytes);
        if let Ok(line) = std::str::from_utf8(trimmed) {
            if let Some((key, len_str)) = line.split_once('\t') {
                if !key.is_empty() {
                    if let Ok(len) = len_str.parse::<u64>() {
                        index.completed.insert(key.to_string(), len);
                    }
                }
            }
        }
        offset += rel_nl + 1;
        valid_end = offset;
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::MediaDownloadOptions;

    #[test]
    fn media_temp_dir_isolates_work_dir_and_part_path_collision_free() {
        let out_a = PathBuf::from("/dl/Video/clip.mp4");
        let out_b = PathBuf::from("/dl/Other/clip.mp4");
        let tmp = PathBuf::from("/tmp/adm_media_tmp");

        assert_eq!(media_work_dir_in_temp(&out_a, None), default_media_work_dir(&out_a));
        assert_eq!(
            media_work_dir_in_temp(&out_a, Some(Path::new(""))),
            default_media_work_dir(&out_a)
        );

        let mut opts_a = MediaDownloadOptions::simple("https://example.com/a.m3u8".into(), out_a);
        opts_a.temp_dir = Some(tmp.clone());
        let mut opts_b = MediaDownloadOptions::simple("https://example.com/b.m3u8".into(), out_b);
        opts_b.temp_dir = Some(tmp.clone());

        let wd_a = opts_a.effective_work_dir();
        let wd_b = opts_b.effective_work_dir();
        assert_eq!(wd_a.parent(), Some(tmp.as_path()));
        assert_ne!(wd_a, wd_b);
        assert!(wd_a.to_string_lossy().ends_with(".admmedia"));

        let part_a = opts_a.effective_part_path();
        assert_eq!(part_a.parent(), Some(tmp.as_path()));
        assert!(part_a.to_string_lossy().ends_with(".mp4.admpart"));
    }

    #[test]
    fn journal_replays_legacy_index_json_and_recovers_from_truncated_tail() {
        let dir = std::env::temp_dir().join(format!("adm_frag_journal_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        // Seed a legacy index.json entry alongside its fragment on disk.
        let mut legacy = FragmentIndex {
            manifest_url: "https://example.com/legacy.m3u8".into(),
            completed: BTreeMap::new(),
        };
        legacy.completed.insert("v_init".into(), 128);
        fs::write(dir.join("v_init.frag"), vec![1u8; 128]).unwrap();
        fs::write(dir.join(INDEX_JSON_NAME), serde_json::to_vec(&legacy).unwrap()).unwrap();

        {
            let store = FragmentStore::open(dir.clone(), "https://example.com/legacy.m3u8").unwrap();
            assert_eq!(store.completed_fragment_len("v_init"), Some(128));
            store.write_fragment("v_000000", &vec![2u8; 256]).unwrap();
            store.write_fragment("v_000001", &vec![3u8; 512]).unwrap();
        }

        // Simulate crash mid-write leaving a truncated trailing line without '\n'.
        {
            let mut log = OpenOptions::new()
                .append(true)
                .open(dir.join(INDEX_LOG_NAME))
                .unwrap();
            log.write_all(b"v_000002\t99").unwrap();
        }
        fs::write(dir.join("v_000002.frag"), vec![4u8; 99]).unwrap();

        // Reopen must preserve legacy + complete journal entries, ignore truncated tail,
        // and allow clean subsequent appends without corrupting the next line.
        {
            let store = FragmentStore::open(dir.clone(), "https://example.com/legacy.m3u8").unwrap();
            assert_eq!(store.completed_fragment_len("v_init"), Some(128));
            assert_eq!(store.completed_fragment_len("v_000000"), Some(256));
            assert_eq!(store.completed_fragment_len("v_000001"), Some(512));
            assert_eq!(store.completed_fragment_len("v_000002"), None);

            store.write_fragment("v_000002", &vec![5u8; 1024]).unwrap();
        }

        let reopened = FragmentStore::open(dir.clone(), "https://example.com/legacy.m3u8").unwrap();
        assert_eq!(reopened.completed_fragment_len("v_000002"), Some(1024));
        reopened.cleanup();
        assert!(!dir.exists());
    }

    #[test]
    #[ignore]
    fn bench_write_500_fragments_4kib() {
        use std::time::Instant;

        let payload = vec![0xABu8; 4096];
        let mut durations = Vec::new();
        for run in 0..3 {
            let dir = std::env::temp_dir().join(format!(
                "adm_bench_frag_{}_{}",
                std::process::id(),
                run
            ));
            let _ = fs::remove_dir_all(&dir);
            let store = FragmentStore::open(dir.clone(), "https://example.com/bench.m3u8").unwrap();
            let t0 = Instant::now();
            for i in 0..500usize {
                let key = format!("v_{i:06}");
                store.write_fragment(&key, &payload).unwrap();
            }
            let write_elapsed = t0.elapsed();

            let t1 = Instant::now();
            let reopened =
                FragmentStore::open(dir.clone(), "https://example.com/bench.m3u8").unwrap();
            let reopen_elapsed = t1.elapsed();
            assert_eq!(reopened.completed_fragment_len("v_000000"), Some(4096));
            assert_eq!(reopened.completed_fragment_len("v_000499"), Some(4096));
            reopened.cleanup();

            println!(
                "[bench_fragment_store run={run}] write_500x4KiB={:.2}ms ({:.3}ms/frag), reopen={:.2}ms",
                write_elapsed.as_secs_f64() * 1000.0,
                write_elapsed.as_secs_f64() * 1000.0 / 500.0,
                reopen_elapsed.as_secs_f64() * 1000.0
            );
            durations.push(write_elapsed);
        }
        durations.sort();
        println!(
            "[bench_fragment_store median] write_500x4KiB={:.2}ms",
            durations[1].as_secs_f64() * 1000.0
        );
    }
}
