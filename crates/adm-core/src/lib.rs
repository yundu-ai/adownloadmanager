pub mod auth;
pub mod checksum;
pub mod conflict;
pub mod engine;
pub mod error;
pub mod ftp;
pub mod host_rules;
pub mod pac;
pub mod probe;
pub mod proxy;
pub mod rate_limiter;
pub mod request;
pub mod scheduler;
pub mod storage;
mod stream_download;
mod worker;

pub use auth::{
    build_basic_header, parse_www_authenticate, send_with_auth, AuthChallenge, HttpAuth,
};
pub use checksum::{
    compute_file_checksum, parse_expected_checksum, verify_file_checksum, ChecksumAlgorithm,
    ChecksumVerification,
};
pub use conflict::{
    finalize_part_file, numbered_candidate, part_path_for, part_path_in_temp,
    pick_unique_target_path, pick_unique_target_path_in_temp, precheck_disk_conflict,
    precheck_disk_conflict_in_temp, temp_stem_for, ConflictPolicy, FinalizeOutcome,
    PrecheckDecision,
};
pub use engine::{
    DownloadControl, DownloadEngine, DownloadRequest, DownloadSummary, ProgressEvent,
    DEFAULT_USER_AGENT,
};
pub use error::{format_error_chain, AdmError, Result};
pub use ftp::{download_ftp, is_ftp_url};
pub use host_rules::{
    extract_host, match_host_rule, matches_host_pattern, resolve_max_connections,
    select_best_host_match, HostConnectionRule,
};
pub use pac::{
    detect_system_pac_url, eval_pac_directive, evaluate_pac_script, is_in_net,
    load_pac_script_async, load_pac_script_blocking, parse_pac_directive, sh_exp_match,
};
pub use probe::{probe_request, probe_url, ProbeInfo, ProbeOutcome};
pub use proxy::{
    apply_proxy, apply_proxy_with_bypass, is_host_bypassed, normalize_proxy_url, redact_proxy_url,
    resolve_proxy, select_proxy_for_url, ProxyConfig, ResolvedProxy,
};
pub use rate_limiter::{TokenBucketLimiter, TwoTierLimiter};
pub use scheduler::{DynamicSegmentScheduler, SchedulerSnapshot, Segment, SegmentState, WorkLease};
pub use storage::{
    checkpoint_path_for, checkpoint_path_for_part, checkpoint_path_in_temp,
    has_valid_resume_checkpoint_for_part, load_checkpoint, load_checkpoint_for_part,
    remove_checkpoint_for_part, save_checkpoint_atomic, save_checkpoint_atomic_for_part,
    DownloadCheckpoint, RandomAccessFile,
};
