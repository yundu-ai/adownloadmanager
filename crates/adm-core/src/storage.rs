use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::error::Result;
use crate::scheduler::Segment;

/// Persisted checkpoint file (`<output>.adm.json`) enabling crash-safe resumable downloads.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadCheckpoint {
    pub version: u32,
    pub url: String,
    pub final_url: String,
    pub total_size: u64,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub segments: Vec<Segment>,
}

/// Positional random-access file writer that allows N workers to write disjoint byte ranges
/// concurrently into a preallocated file without seeking races or a final concat copy.
#[derive(Clone)]
pub struct RandomAccessFile {
    file: Arc<File>,
}

impl RandomAccessFile {
    /// Open or create the output file and preallocate `total_size` bytes if creating fresh.
    pub fn open_or_create(path: &Path, total_size: Option<u64>, truncate: bool) -> Result<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(truncate)
            .open(path)?;

        if let Some(size) = total_size {
            if truncate || file.metadata()?.len() != size {
                file.set_len(size)?;
            }
        }

        Ok(Self {
            file: Arc::new(file),
        })
    }

    /// Write all bytes of `buf` at exact `offset` using OS positional write syscalls.
    pub fn write_all_at(&self, mut offset: u64, mut buf: &[u8]) -> Result<()> {
        while !buf.is_empty() {
            let n = write_at_impl(&self.file, buf, offset)?;
            if n == 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::WriteZero,
                    "positional write returned 0 bytes",
                )
                .into());
            }
            offset += n as u64;
            buf = &buf[n..];
        }
        Ok(())
    }

    pub fn sync_all(&self) -> Result<()> {
        self.file.sync_all()?;
        Ok(())
    }
}

#[cfg(windows)]
fn write_at_impl(file: &File, buf: &[u8], offset: u64) -> std::io::Result<usize> {
    use std::os::windows::fs::FileExt;
    file.seek_write(buf, offset)
}

#[cfg(unix)]
fn write_at_impl(file: &File, buf: &[u8], offset: u64) -> std::io::Result<usize> {
    use std::os::unix::fs::FileExt;
    file.write_at(buf, offset)
}

pub fn checkpoint_path_for(output_path: &Path) -> PathBuf {
    let part = crate::conflict::part_path_for(output_path);
    let mut name = part.into_os_string();
    name.push(".adm.json");
    PathBuf::from(name)
}

pub fn load_checkpoint(output_path: &Path) -> Result<Option<DownloadCheckpoint>> {
    let cp_path = checkpoint_path_for(output_path);
    if !cp_path.exists() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(&cp_path)?;
    let cp: DownloadCheckpoint = serde_json::from_str(&text)?;
    Ok(Some(cp))
}

/// Atomically save checkpoint via write-to-temp + rename so sudden process termination
/// never leaves a half-written JSON metadata file.
pub fn save_checkpoint_atomic(output_path: &Path, cp: &DownloadCheckpoint) -> Result<()> {
    let cp_path = checkpoint_path_for(output_path);
    let mut tmp = cp_path.as_os_str().to_os_string();
    tmp.push(".tmp");
    let tmp_path = PathBuf::from(tmp);

    let json = serde_json::to_vec_pretty(cp)?;
    std::fs::write(&tmp_path, json)?;
    // On Windows, `std::fs::rename` replaces existing target if we remove first on older semantics,
    // or use rename directly. Removing old if rename fails keeps it portable.
    if std::fs::rename(&tmp_path, &cp_path).is_err() {
        let _ = std::fs::remove_file(&cp_path);
        std::fs::rename(&tmp_path, &cp_path)?;
    }
    Ok(())
}

pub fn remove_checkpoint(output_path: &Path) {
    let cp_path = checkpoint_path_for(output_path);
    let _ = std::fs::remove_file(cp_path);
}

/// Returns true when `output_path` has both an existing `.admpart` file and a persisted checkpoint
/// matching `total_size` and optional HTTP validators.
pub fn has_valid_resume_checkpoint(
    output_path: &Path,
    total_size: u64,
    etag: Option<&str>,
    last_modified: Option<&str>,
) -> bool {
    if total_size == 0 || !crate::conflict::part_path_for(output_path).exists() {
        return false;
    }
    load_checkpoint(output_path)
        .ok()
        .flatten()
        .is_some_and(|cp| {
            cp.total_size == total_size
                && (cp.etag.is_none() || cp.etag.as_deref() == etag)
                && (cp.last_modified.is_none() || cp.last_modified.as_deref() == last_modified)
        })
}
