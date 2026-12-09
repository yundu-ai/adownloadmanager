use std::fs::{File, OpenOptions, TryLockError};
use std::io::Write;
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum LockError {
    #[error("I/O error while acquiring instance lock: {0}")]
    Io(#[from] std::io::Error),
}

/// Cross-platform OS-backed single-instance lock using `File::try_lock`.
/// Automatically releases when dropped or if the process terminates abnormally.
pub struct SingleInstanceLock {
    _file: File,
}

impl SingleInstanceLock {
    pub fn try_acquire(path: &Path) -> Result<Option<Self>, LockError> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let mut file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(path)?;

        match file.try_lock() {
            Ok(()) => {
                let _ = file.set_len(0);
                let _ = writeln!(file, "{}", std::process::id());
                let _ = file.flush();
                Ok(Some(Self { _file: file }))
            }
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(err)) => Err(LockError::Io(err)),
        }
    }
}
