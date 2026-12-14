//! Persistent disk-backed Media Fragment store for constant-memory streaming and true resume.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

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

pub struct FragmentStore {
    work_dir: PathBuf,
    index_path: PathBuf,
    index: Mutex<FragmentIndex>,
}

impl FragmentStore {
    pub fn open(work_dir: PathBuf, manifest_url: &str) -> io::Result<Self> {
        fs::create_dir_all(&work_dir)?;
        let index_path = work_dir.join("index.json");
        let index = if index_path.exists() {
            fs::read_to_string(&index_path)
                .ok()
                .and_then(|s| serde_json::from_str::<FragmentIndex>(&s).ok())
                .unwrap_or_else(|| FragmentIndex {
                    manifest_url: manifest_url.to_string(),
                    completed: BTreeMap::new(),
                })
        } else {
            FragmentIndex {
                manifest_url: manifest_url.to_string(),
                completed: BTreeMap::new(),
            }
        };
        Ok(Self {
            work_dir,
            index_path,
            index: Mutex::new(index),
        })
    }

    pub fn work_dir(&self) -> &Path {
        &self.work_dir
    }

    pub fn fragment_path(&self, key: &str) -> PathBuf {
        self.work_dir.join(format!("{key}.frag"))
    }

    /// Check if a fragment is already recorded in `index.json` AND present on disk with matching length.
    pub fn completed_fragment_len(&self, key: &str) -> Option<u64> {
        let expected_len = self.index.lock().unwrap().completed.get(key).copied()?;
        let path = self.fragment_path(key);
        let meta = fs::metadata(path).ok()?;
        if meta.len() == expected_len && expected_len > 0 {
            Some(expected_len)
        } else {
            None
        }
    }

    /// Atomically write a Media Fragment to disk and persist `index.json`.
    pub fn write_fragment(&self, key: &str, bytes: &[u8]) -> io::Result<()> {
        let final_path = self.fragment_path(key);
        let tmp_path = self.work_dir.join(format!("{key}.frag.tmp"));
        {
            let mut f = File::create(&tmp_path)?;
            f.write_all(bytes)?;
            f.sync_data()?;
        }
        fs::rename(&tmp_path, &final_path)?;

        let mut idx = self.index.lock().unwrap();
        idx.completed.insert(key.to_string(), bytes.len() as u64);
        let json = serde_json::to_vec(&*idx)
            .map_err(|e| io::Error::new(io::ErrorKind::Other, e.to_string()))?;
        let tmp_idx = self.work_dir.join("index.json.tmp");
        fs::write(&tmp_idx, json)?;
        fs::rename(&tmp_idx, &self.index_path)?;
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

    /// Remove the entire temporary fragment directory once final remux + atomic rename succeed.
    pub fn cleanup(self) {
        let _ = fs::remove_dir_all(&self.work_dir);
    }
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
}
