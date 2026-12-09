pub mod instance_lock;
pub mod os;
pub mod paths;

pub use instance_lock::{LockError, SingleInstanceLock};
pub use os::{
    BrowserKind, FakeOsPlatform, FfmpegInfo, OsPlatform, PlatformAction, PlatformError,
    PowerAction, RealOsPlatform,
};
pub use paths::{
    daemon_lock_path, data_dir, default_download_dir, ipc_token_path, local_socket_endpoint,
};
