import type { ConflictPolicy } from './settings';

export type OfferAction = 'start_now' | 'download_later' | 'reject';

export type DuplicateUrlAction =
  | 'open_existing'
  | 'overwrite_existing'
  | 'download_as_new'
  | 'cancel';

export type TaskCompletionAction =
  | 'none'
  | 'open_file'
  | 'reveal_in_folder'
  | 'exit_app'
  | 'sleep'
  | 'shutdown';

export type QueueCompletionAction = 'none' | 'exit_app' | 'sleep' | 'shutdown';

export type QueueType = 'download' | 'sync';

export type RemuxBackendPreference = 'auto' | 'native' | 'ffmpeg';

export type GrabberDomainScope =
  | 'same_host'
  | 'include_subdomains'
  | 'allow_external_resources';

export type GrabberLayoutMode = 'mirror_directory' | 'flat_directory' | 'by_category';

export interface CategoryRule {
  id: string;
  name: string;
  extensions: string[];
  domain_patterns: string[];
  save_dir: string;
  sort_order: number;
}

export interface DownloadOfferDto {
  offer_id: string;
  browser_download_id?: number | null;
  url: string;
  filename: string;
  mime?: string | null;
  file_size?: number | null;
  supports_range?: boolean | null;
  category: string;
  save_dir: string;
  queue_id: string;
  conflict_policy: ConflictPolicy;
  referer?: string | null;
  method: string;
  created_at: number;
  prefetched_bytes: number;
  prefetch_status?: string | null;
}

export interface QueueScheduleDto {
  start_enabled: boolean;
  start_time: string;
  stop_enabled: boolean;
  stop_time: string;
  recurring: boolean;
  days_mask: number;
  start_on_startup: boolean;
  one_time_date?: string | null;
  wake_from_sleep: boolean;
}

export interface QueueDto {
  queue_id: string;
  name: string;
  queue_type: QueueType;
  max_concurrent: number;
  running: boolean;
  sync_interval_mins: number;
  retry_interval_secs: number;
  max_retries: number;
  schedule: QueueScheduleDto;
  completion_action: QueueCompletionAction;
  completion_command?: string | null;
  force_shutdown: boolean;
}

export interface SegmentDto {
  id: number;
  start: number;
  current: number;
  end: number;
  state: string;
  detail_state: string;
  downloaded_bytes: number;
  speed_bps: number;
}

export interface ZipEntryInfoDto {
  path: string;
  compressed_size: number;
  uncompressed_size: number;
  is_dir: boolean;
  crc32: number;
}

export interface TaskStatusDto {
  task_id: string;
  url: string;
  filename: string;
  output_path: string;
  category: string;
  queue_id: string;
  queue_order: number;
  task_kind: string;
  downloaded_bytes: number;
  total_bytes: number | null;
  speed_bps: number;
  active_workers: number;
  total_splits: number;
  status: string;
  speed_limit_bps?: number | null;
  completion_action: TaskCompletionAction;
  created_at: number;
  last_attempt_at?: number | null;
  retry_count: number;
  ignore_quota: boolean;
  force_sync_without_validator: boolean;
  is_live_recording: boolean;
  recorded_duration_secs: number;
  server_last_modified?: string | null;
  referer?: string | null;
  description?: string | null;
  expected_checksum?: string | null;
  actual_checksum?: string | null;
  checksum_status?: string | null;
  post_process_result?: string | null;
  awaiting_address_refresh: boolean;
  headers: Record<string, string>;
  segments: SegmentDto[];
}

export interface NativeHostStatusDto {
  browser: string;
  installed: boolean;
  manifest_path: string;
}

export interface AntivirusPresetDto {
  id: string;
  name: string;
  executable_path: string;
  args_template: string;
}

export interface HealthDiagnosticsDto {
  daemon_ok: boolean;
  daemon_version: string;
  ws_ok: boolean;
  ws_url: string;
  autostart_enabled: boolean;
  native_hosts: NativeHostStatusDto[];
  ffmpeg_available: boolean;
  ffmpeg_path?: string | null;
  ffmpeg_version?: string | null;
  ffmpeg_capability_note: string;
  antivirus_presets: AntivirusPresetDto[];
  wake_timer_note?: string | null;
}

export interface MediaVariantDto {
  id: string;
  kind: 'video' | 'audio' | 'subtitle' | string;
  label: string;
  width?: number | null;
  height?: number | null;
  frame_rate?: string | null;
  bandwidth_bps: number;
  codecs?: string | null;
  language?: string | null;
  estimated_bytes?: number | null;
  is_default: boolean;
}

export interface MediaProbeResultDto {
  protocol: string;
  manifest_url: string;
  suggested_title: string;
  duration_secs?: number | null;
  is_live: boolean;
  video_variants: MediaVariantDto[];
  audio_tracks: MediaVariantDto[];
  subtitle_tracks: MediaVariantDto[];
  is_drm_protected: boolean;
  drm_systems: string[];
  drm_message?: string | null;
}

export interface MediaSelectionDto {
  video_id?: string | null;
  audio_id?: string | null;
  subtitle_id?: string | null;
  audio_only: boolean;
}

export interface SiteRule {
  id: string;
  name: string;
  host_patterns: string[];
  title_selector?: string | null;
  response_url_patterns: string[];
  media_json_paths: string[];
  media_regexes: string[];
  enabled: boolean;
}

export interface BatchDownloadItem {
  url: string;
  filename?: string | null;
  referer?: string | null;
  cookies?: string | null;
  user_agent?: string | null;
  username?: string | null;
  password?: string | null;
  description?: string | null;
  headers?: Record<string, string>;
}

export interface GrabberProjectConfigDto {
  project_id: string;
  name: string;
  start_url: string;
  max_depth: number;
  external_max_depth: number;
  forbid_parent_directory: boolean;
  domain_scope: GrabberDomainScope;
  include_domain_patterns: string[];
  exclude_domain_patterns: string[];
  include_path_patterns: string[];
  exclude_path_patterns: string[];
  include_extensions: string[];
  exclude_extensions: string[];
  filename_patterns: string[];
  include_mime_prefixes: string[];
  min_size_bytes?: number | null;
  max_size_bytes?: number | null;
  hide_duplicate_files: boolean;
  auto_download: boolean;
  rewrite_links_for_offline: boolean;
  cookie_header?: string | null;
  use_site_logins: boolean;
  max_concurrency: number;
  polite_delay_ms: number;
  target_dir: string;
  layout_mode: GrabberLayoutMode;
  queue_id: string;
  schedule?: QueueScheduleDto | null;
}

export interface GrabberResourceDto {
  url: string;
  relative_path: string;
  filename: string;
  resource_kind: string;
  mime?: string | null;
  size_bytes?: number | null;
  depth: number;
}

export interface GrabberProjectStatusDto {
  config: GrabberProjectConfigDto;
  state: string;
  pages_crawled: number;
  resources: GrabberResourceDto[];
}

export interface GrabberTemplateDto {
  template_id: string;
  name: string;
  is_builtin: boolean;
  config_json: string;
  updated_at: number;
}

export interface QuotaStatusSnapshot {
  enabled: boolean;
  used_bytes: number;
  limit_bytes: number;
  remaining_bytes: number;
  window_secs: number;
  reset_in_secs: number;
  quota_paused_task_ids: string[];
}

export interface DuplicateUrlPrompt {
  pending_id: string;
  url: string;
  existing_task_id: string;
  existing_filename: string;
  existing_status: string;
  existing_output_path: string;
  suggested_filename: string;
  browser_download_id?: number | null;
}
