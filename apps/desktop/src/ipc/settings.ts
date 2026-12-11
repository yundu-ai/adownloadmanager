export type ConflictPolicy = 'auto_rename' | 'overwrite' | 'skip' | 'ask';

export type DuplicateUrlPolicy =
  | 'ask'
  | 'overwrite'
  | 'auto_rename'
  | 'open_existing'
  | 'skip';

export interface HostConnectionRule {
  pattern: string;
  max_connections: number;
}

export interface SiteLogin {
  pattern: string;
  path_prefix: string;
  protocol: string;
  username: string;
  password: string;
  domain?: string | null;
}

export interface ManualProxySpec {
  scheme: string;
  host: string;
  port: string;
  username: string;
  password: string;
}

export interface PerProtocolProxies {
  http?: ManualProxySpec | null;
  https?: ManualProxySpec | null;
  ftp?: ManualProxySpec | null;
  socks5?: ManualProxySpec | null;
}

export interface DownloadQuotaConfig {
  enabled: boolean;
  limit_mb: number;
  window_hours: number;
}

export interface MediaPanelSettings {
  custom_extensions: string[];
  min_size_kb: number;
  excluded_domains: string[];
  capture_audio_players: boolean;
  show_selection_bubble: boolean;
}

export interface SoundEventConfig {
  enabled: boolean;
  sound_path: string;
}

export interface SoundEventsSettings {
  task_complete: SoundEventConfig;
  task_failed: SoundEventConfig;
  queue_complete: SoundEventConfig;
}

export type ThemeMode = 'system' | 'light' | 'dark';
export type VisualPreset = 'modern' | 'classic' | 'high_contrast';
export type RowDensity = 'comfortable' | 'compact' | 'spacious';

export interface UiPreferences {
  theme: ThemeMode | string;
  preset: VisualPreset | string;
  accent_color: string;
  density: RowDensity | string;
  font_family: string;
  font_size: number;
  reduced_motion: boolean;
}

export interface AppSettings {
  language: string;
  download_dir: string;
  default_max_connections: number;
  speed_limiter_enabled: boolean;
  global_speed_limit_kbps: number;
  default_user_agent: string;
  capture_extensions: string[];
  excluded_domains: string[];
  host_connection_rules: HostConnectionRule[];
  site_logins: SiteLogin[];
  proxy_mode: string;
  proxy_scheme: string;
  proxy_host: string;
  proxy_port: string;
  proxy_username: string;
  proxy_password: string;
  proxy_pac_url: string;
  proxy_bypass_list: string[];
  per_protocol_proxies: PerProtocolProxies;
  ftp_data_mode: string;
  conflict_policy: ConflictPolicy;
  duplicate_url_policy: DuplicateUrlPolicy;
  temp_download_dir: string;
  ignore_server_mtime_on_resume: boolean;
  set_file_mtime_from_server: boolean;
  remember_last_category_dir: boolean;
  offer_prefetch_enabled: boolean;
  offer_prefetch_max_mb: number;
  silent_download_mode: boolean;
  close_to_tray: boolean;
  auto_open_progress_window: boolean;
  clipboard_monitor_enabled: boolean;
  drop_target_enabled: boolean;
  notifications_enabled: boolean;
  notification_sound: boolean;
  sound_events: SoundEventsSettings;
  post_process_enabled: boolean;
  post_process_command: string;
  autostart_enabled: boolean;
  ffmpeg_path: string;
  chrome_extension_id: string;
  media_auto_best_quality: boolean;
  force_capture_hotkey: string;
  bypass_capture_hotkey: string;
  download_quota: DownloadQuotaConfig;
  media_panel: MediaPanelSettings;
  live_recording_max_hours: number;
  live_recording_max_gb: number;
  ui_preferences: UiPreferences;
  quick_update_enabled: boolean;
  quick_update_interval_days: number;
}
