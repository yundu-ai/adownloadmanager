pub mod auth;
pub mod checksum;
pub mod conflict;
pub mod engine;
pub mod error;
pub mod host_rules;
pub mod probe;
pub mod proxy;
pub mod rate_limiter;
pub mod request;
pub mod scheduler;
pub mod storage;
mod worker;

pub use auth::{
    build_basic_header, parse_www_authenticate, send_with_auth, AuthChallenge, HttpAuth,
};
pub use checksum::{
    compute_file_checksum, parse_expected_checksum, verify_file_checksum, ChecksumAlgorithm,
    ChecksumVerification,
};
pub use conflict::{
    finalize_part_file, numbered_candidate, part_path_for, ConflictPolicy, FinalizeOutcome,
};
pub use engine::{
    DownloadControl, DownloadEngine, DownloadRequest, DownloadSummary, ProgressEvent,
    DEFAULT_USER_AGENT,
};
pub use error::{format_error_chain, AdmError, Result};
pub use host_rules::{
    extract_host, match_host_rule, matches_host_pattern, resolve_max_connections,
    select_best_host_match, HostConnectionRule,
};
pub use probe::{probe_request, probe_url, ProbeInfo, ProbeOutcome};
pub use proxy::{apply_proxy, normalize_proxy_url, resolve_proxy, ProxyConfig, ResolvedProxy};
pub use rate_limiter::{TokenBucketLimiter, TwoTierLimiter};
pub use scheduler::{DynamicSegmentScheduler, SchedulerSnapshot, Segment, SegmentState, WorkLease};
pub use storage::{
    checkpoint_path_for, load_checkpoint, save_checkpoint_atomic, DownloadCheckpoint,
    RandomAccessFile,
};
