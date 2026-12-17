pub mod auth;
pub mod checksum;
pub mod conflict;
pub mod congestion;
pub mod cookie_jar;
pub mod engine;
pub mod error;
pub mod ftp;
pub mod host_rules;
pub mod http_date;
pub mod pac;
pub mod probe;
pub mod proxy;
pub mod rate_limiter;
#[cfg(test)]
mod rate_limiter_tests;
pub mod redirect;
pub mod request;
pub mod scheduler;
#[cfg(test)]
mod scheduler_tests;
mod segmented;
mod single_stream;
pub mod storage;
mod worker;
pub mod zip_preview;

pub use auth::{
    build_basic_header, parse_proxy_authenticate, parse_www_authenticate, percent_decode_str,
    send_with_auth, send_with_auth_and_proxy, AuthChallenge, HttpAuth,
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
pub use congestion::{
    parse_retry_after, parse_retry_after_at, AdaptiveCongestionController, CongestionPermit,
    CongestionStats,
};
pub use cookie_jar::TaskCookieJar;
pub use engine::{
    DownloadControl, DownloadEngine, DownloadRequest, DownloadSummary, ProgressEvent,
    DEFAULT_USER_AGENT,
};
pub use error::{format_error_chain, AdmError, Result};
pub use ftp::{
    download_ftp, download_ftp_with_options, download_ftp_with_tls, is_ftp_url, FtpDataMode,
    FtpOptions, FtpProxy,
};
pub use host_rules::{
    extract_host, extract_url_path, match_host_rule, matches_host_pattern, matches_path_prefix,
    normalize_path_prefix, resolve_max_connections, select_best_host_and_path_match,
    select_best_host_match, HostConnectionRule,
};
pub use http_date::{apply_file_mtime_from_http_date, parse_http_date};
pub use pac::{
    clear_dns_cache, detect_system_pac_url, dns_domain_levels, dns_resolve, eval_pac_directive,
    eval_pac_directive_with_dns, evaluate_pac_directives, evaluate_pac_directives_with_dns,
    evaluate_pac_script, is_in_net, load_pac_script_async, load_pac_script_blocking,
    local_host_or_domain_is, my_ip_address, parse_pac_directive, parse_pac_directives,
    sh_exp_match, with_scoped_dns_overrides, DnsOverrideGuard, PacDirective,
};
pub use probe::{
    probe_request, probe_request_with_options, probe_request_with_proxy_auth, probe_url,
    send_with_redirects_and_cookies, ProbeInfo, ProbeOutcome,
};
pub use proxy::{
    apply_proxy, apply_proxy_with_bypass, is_host_bypassed, normalize_proxy_url,
    open_http_connect_tunnel, open_socks5_tunnel, parse_proxy_override, redact_proxy_url,
    resolve_proxy, select_proxy_candidates_for_url, select_proxy_for_url, split_proxy_url_auth,
    ConnectAuthBridge, ProtocolProxies, ProxyConfig, ProxyTarget, ResolvedProxy,
};
pub use rate_limiter::{BytesObserver, QuotaCancelHandle, TokenBucketLimiter, TwoTierLimiter};
pub use scheduler::{
    validate_checkpoint_segments, DynamicSegmentScheduler, SchedulerSnapshot, Segment,
    SegmentState, WorkLease,
};
pub use storage::{
    checkpoint_matches_probe, checkpoint_path_for, checkpoint_path_for_part,
    checkpoint_path_in_temp, has_valid_resume_checkpoint, has_valid_resume_checkpoint_for_part,
    has_valid_resume_checkpoint_with_options, load_checkpoint, load_checkpoint_for_part,
    remove_checkpoint_for_part, save_checkpoint_atomic, save_checkpoint_atomic_for_part,
    DownloadCheckpoint, RandomAccessFile,
};
pub use zip_preview::{
    parse_central_directory, preview_remote_zip, RemoteZipPreview, ZipEntryInfo,
};
