import type { AppSettings, QueueDto, TaskStatusDto } from '@/ipc/types';
import { useCategoriesStore } from '@/stores/categories';
import { useConnectionStore } from '@/stores/connection';
import { useQueuesStore } from '@/stores/queues';
import { useSettingsStore } from '@/stores/settings';
import { useTasksStore } from '@/stores/tasks';
import { useUiStore } from '@/stores/ui';

export function makeSettings(overrides: Partial<AppSettings> = {}): AppSettings {
  return {
    language: 'zh-CN',
    download_dir: '/downloads',
    default_max_connections: 8,
    speed_limiter_enabled: false,
    global_speed_limit_kbps: 2048,
    default_user_agent: 'ADM/1.0',
    capture_extensions: ['zip', 'iso'],
    excluded_domains: [],
    host_connection_rules: [],
    site_logins: [],
    proxy_mode: 'system',
    proxy_scheme: 'http',
    proxy_host: '',
    proxy_port: '',
    proxy_username: '',
    proxy_password: '',
    proxy_pac_url: '',
    proxy_bypass_list: [],
    per_protocol_proxies: {},
    ftp_data_mode: 'passive',
    conflict_policy: 'auto_rename',
    duplicate_url_policy: 'ask',
    temp_download_dir: '',
    ignore_server_mtime_on_resume: false,
    set_file_mtime_from_server: false,
    remember_last_category_dir: false,
    offer_prefetch_enabled: true,
    offer_prefetch_max_mb: 32,
    silent_download_mode: false,
    close_to_tray: true,
    auto_open_progress_window: false,
    clipboard_monitor_enabled: false,
    drop_target_enabled: false,
    notifications_enabled: true,
    notification_sound: true,
    sound_events: {
      task_complete: { enabled: true, sound_path: '' },
      task_failed: { enabled: true, sound_path: '' },
      queue_complete: { enabled: true, sound_path: '' },
    },
    post_process_enabled: false,
    post_process_command: '',
    autostart_enabled: false,
    ffmpeg_path: '',
    chrome_extension_id: '',
    media_auto_best_quality: true,
    force_capture_hotkey: 'Alt',
    bypass_capture_hotkey: 'Ctrl+Alt',
    download_quota: { enabled: true, limit_mb: 500, window_hours: 1 },
    media_panel: {
      custom_extensions: [],
      min_size_kb: 512,
      excluded_domains: [],
      capture_audio_players: true,
      show_selection_bubble: true,
    },
    live_recording_max_hours: 6,
    live_recording_max_gb: 20,
    ui_preferences: {
      theme: 'system',
      preset: 'modern',
      accent_color: '#2563eb',
      density: 'comfortable',
      font_family: '',
      font_size: 13,
      reduced_motion: true,
    },
    quick_update_enabled: true,
    quick_update_interval_days: 7,
    ...overrides,
  };
}

export function makeQueue(id: string, overrides: Partial<QueueDto> = {}): QueueDto {
  return {
    queue_id: id,
    name: id === 'main' ? 'Main Queue' : id,
    queue_type: 'download',
    max_concurrent: 4,
    running: true,
    sync_interval_mins: 60,
    retry_interval_secs: 30,
    max_retries: 5,
    schedule: {
      start_enabled: false,
      start_time: '02:00',
      stop_enabled: false,
      stop_time: '06:00',
      recurring: true,
      days_mask: 0x7f,
      start_on_startup: false,
      one_time_date: null,
      wake_from_sleep: false,
    },
    completion_action: 'none',
    completion_command: null,
    force_shutdown: false,
    ...overrides,
  };
}

export function makeTask(
  id: string,
  overrides: Partial<TaskStatusDto> = {},
): TaskStatusDto {
  return {
    task_id: id,
    url: `https://cdn.example.com/${id}.bin`,
    filename: `${id}.bin`,
    output_path: `/downloads/${id}.bin`,
    category: 'General',
    queue_id: 'main',
    queue_order: 1,
    task_kind: 'file',
    downloaded_bytes: 50 * 1024 * 1024,
    total_bytes: 100 * 1024 * 1024,
    speed_bps: 1_000_000,
    active_workers: 2,
    total_splits: 2,
    status: 'queued',
    completion_action: 'none',
    created_at: 1700000100,
    last_attempt_at: 1700000900,
    retry_count: 0,
    ignore_quota: false,
    force_sync_without_validator: false,
    is_live_recording: false,
    recorded_duration_secs: 0,
    server_last_modified: 'Wed, 10 Dec 2026 08:30:00 GMT',
    awaiting_address_refresh: false,
    headers: {},
    segments: [],
    ...overrides,
  };
}

export function createMockDataTransfer() {
  const store = new Map<string, string>();
  return {
    effectAllowed: 'all',
    dropEffect: 'move',
    types: [] as string[],
    setData(type: string, val: string) {
      store.set(type, val);
      if (!this.types.includes(type)) this.types.push(type);
    },
    getData(type: string) {
      return store.get(type) ?? '';
    },
  };
}

export function resetAndSeedSchedulerState() {
  useTasksStore.getState().reset();
  useQueuesStore.getState().reset();
  useCategoriesStore.getState().reset();
  useSettingsStore.getState().reset();
  useConnectionStore.getState().reset();
  useUiStore.getState().reset();
  useUiStore.getState().setReducedMotion(true);

  useConnectionStore.getState().setConnected({
    wsUrl: 'ws://127.0.0.1:17890',
    daemonVersion: '0.2.0',
  });
  useSettingsStore.getState().setSettingsSnapshot(makeSettings(), 'direct');
  useSettingsStore.getState().setDiagnostics({
    daemon_ok: true,
    daemon_version: '0.2.0',
    ws_ok: true,
    ws_url: 'ws://127.0.0.1:17890',
    autostart_enabled: false,
    native_hosts: [],
    ffmpeg_available: true,
    ffmpeg_capability_note: 'ok',
    antivirus_presets: [],
    wake_timer_note:
      'macOS wake-from-sleep requires elevated pmset schedule privileges.',
  });
  useQueuesStore.getState().setQueues([
    makeQueue('main', { name: 'Main Queue', queue_type: 'download', running: true }),
    makeQueue('night-dl', { name: 'Nightly Batch', queue_type: 'download', running: false }),
    makeQueue('docs-sync', {
      name: 'Docs Sync',
      queue_type: 'sync',
      max_concurrent: 2,
      running: false,
      sync_interval_mins: 45,
      schedule: {
        start_enabled: true,
        start_time: '03:00',
        stop_enabled: false,
        stop_time: '',
        recurring: true,
        days_mask: 0x1f,
        start_on_startup: false,
        one_time_date: null,
        wake_from_sleep: false,
      },
    }),
  ]);
  useQueuesStore.getState().setQuota({
    enabled: true,
    used_bytes: 400 * 1024 * 1024,
    limit_bytes: 500 * 1024 * 1024,
    remaining_bytes: 100 * 1024 * 1024,
    window_secs: 3600,
    reset_in_secs: 900,
    quota_paused_task_ids: ['t-quota'],
  });
  useTasksStore.getState().setTaskList([
    makeTask('t-a', { filename: 'alpha.iso', queue_id: 'main', queue_order: 1, status: 'queued' }),
    makeTask('t-b', { filename: 'beta.iso', queue_id: 'main', queue_order: 2, status: 'queued' }),
    makeTask('t-c', { filename: 'gamma.iso', queue_id: 'main', queue_order: 3, status: 'paused' }),
    makeTask('t-done', {
      filename: 'handbook.pdf',
      queue_id: 'docs-sync',
      queue_order: 1,
      status: 'completed',
      downloaded_bytes: 100 * 1024 * 1024,
      server_last_modified: 'Thu, 11 Dec 2026 04:00:00 GMT',
    }),
    makeTask('t-quota', {
      filename: 'big-archive.tar.gz',
      queue_id: 'night-dl',
      queue_order: 1,
      status: 'quota_paused',
    }),
  ]);
}
