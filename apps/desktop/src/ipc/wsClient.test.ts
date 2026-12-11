import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { AdmIpcError, AdmWsClient, buildAuthenticatedWsUrl, type WsLike } from './wsClient';
import { dispatchIncomingEnvelope } from './dispatch';
import type { Envelope, TaskStatusDto } from './types';
import { useGrabberStore } from '@/stores/grabber';
import { useQueuesStore } from '@/stores/queues';
import { useSettingsStore } from '@/stores/settings';
import { useTasksStore } from '@/stores/tasks';
import { useUiStore } from '@/stores/ui';

class FakeSocket implements WsLike {
  readyState = 0;
  onopen: ((ev: Event) => void) | null = null;
  onmessage: ((ev: MessageEvent) => void) | null = null;
  onerror: ((ev: Event) => void) | null = null;
  onclose: ((ev: CloseEvent) => void) | null = null;
  sent: Envelope[] = [];
  readonly url: string;

  constructor(url: string) {
    this.url = url;
  }

  send(data: string): void {
    this.sent.push(JSON.parse(data) as Envelope);
  }

  close(): void {
    this.readyState = 3;
    this.onclose?.(new CloseEvent('close'));
  }

  triggerOpen(): void {
    this.readyState = 1;
    this.onopen?.(new Event('open'));
  }

  triggerMessage(env: Envelope): void {
    this.onmessage?.(new MessageEvent('message', { data: JSON.stringify(env) }));
  }
}

function makeTask(id: string, overrides: Partial<TaskStatusDto> = {}): TaskStatusDto {
  return {
    task_id: id,
    url: `https://example.com/${id}.iso`,
    filename: `${id}.iso`,
    output_path: `/downloads/${id}.iso`,
    category: 'Programs',
    queue_id: 'main',
    queue_order: 0,
    task_kind: 'file',
    downloaded_bytes: 0,
    total_bytes: 1000,
    speed_bps: 0,
    active_workers: 0,
    total_splits: 0,
    status: 'queued',
    completion_action: 'none',
    created_at: 1700000000,
    retry_count: 0,
    ignore_quota: false,
    force_sync_without_validator: false,
    is_live_recording: false,
    recorded_duration_secs: 0,
    awaiting_address_refresh: false,
    headers: {},
    segments: [],
    ...overrides,
  };
}

describe('AdmWsClient & IPC store dispatch', () => {
  beforeEach(() => {
    useTasksStore.getState().reset();
    useQueuesStore.getState().reset();
    useGrabberStore.getState().reset();
    useSettingsStore.getState().reset();
    useUiStore.getState().reset();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('builds authenticated WebSocket URLs safely', () => {
    expect(buildAuthenticatedWsUrl('ws://127.0.0.1:17890', 'abc123')).toBe(
      'ws://127.0.0.1:17890/?token=abc123',
    );
    expect(buildAuthenticatedWsUrl('ws://127.0.0.1:17890/?foo=1', 'a+b')).toBe(
      'ws://127.0.0.1:17890/?foo=1&token=a%2Bb',
    );
    expect(buildAuthenticatedWsUrl('ws://127.0.0.1:17890', '')).toBe(
      'ws://127.0.0.1:17890',
    );
  });

  it('performs Hello handshake, hydrates snapshots, and correlates seq/reply_to requests', async () => {
    let socket!: FakeSocket;
    const statuses: string[] = [];

    const client = new AdmWsClient({
      resolveTarget: async () => ({
        wsUrl: 'ws://127.0.0.1:17890',
        authToken: 'secret-token',
      }),
      wsFactory: (url) => {
        socket = new FakeSocket(url);
        return socket;
      },
      onStatusChange: (s) => statuses.push(s),
    });

    await client.connect();
    expect(socket.url).toBe('ws://127.0.0.1:17890/?token=secret-token');

    socket.triggerOpen();
    expect(socket.sent).toHaveLength(1);
    expect(socket.sent[0]).toMatchObject({
      seq: 1,
      type: 'hello',
      browser: 'adm-desktop',
      auth_token: 'secret-token',
    });

    // Daemon answers Hello with Welcome
    socket.triggerMessage({
      seq: 100,
      reply_to: 1,
      type: 'welcome',
      protocol_version: 1,
      daemon_version: '0.1.0',
      ws_url: 'ws://127.0.0.1:17890',
      auth_token: 'secret-token',
      capture_extensions: ['zip'],
      excluded_domains: [],
    });

    // Wait microtask for handshake promise resolution & snapshot hydration
    await Promise.resolve();
    await Promise.resolve();

    expect(statuses).toContain('connected');
    const hydratedTypes = socket.sent.slice(1).map((m) => m.type);
    expect(hydratedTypes).toEqual(
      expect.arrayContaining([
        'list_tasks',
        'list_queues',
        'list_categories',
        'get_settings',
        'get_quota_status',
        'list_grabber_projects',
        'list_grabber_templates',
        'list_pending_offers',
        'get_diagnostics',
      ]),
    );

    // Correlated request/reply
    const pingPromise = client.request({ type: 'ping' });
    const sentPing = socket.sent[socket.sent.length - 1];
    expect(sentPing.type).toBe('ping');
    socket.triggerMessage({ seq: 200, reply_to: sentPing.seq, type: 'pong' });
    const pong = await pingPromise;
    expect(pong.type).toBe('pong');

    // Error reply rejects with AdmIpcError
    const errPromise = client.request({ type: 'delete_queue', queue_id: 'main' });
    const sentErr = socket.sent[socket.sent.length - 1];
    socket.triggerMessage({
      seq: 201,
      reply_to: sentErr.seq,
      type: 'error',
      code: 'forbidden',
      message: 'cannot delete main queue',
    });
    await expect(errPromise).rejects.toBeInstanceOf(AdmIpcError);

    client.disconnect();
  });

  it('ingests TaskProgress, QuotaStatus, and SettingsUpdated events into sliced Zustand stores', () => {
    const taskA = makeTask('task-a', { status: 'downloading', downloaded_bytes: 100 });
    const taskB = makeTask('task-b', { status: 'queued' });
    dispatchIncomingEnvelope({ seq: 1, type: 'task_list', tasks: [taskA, taskB] });

    const beforeTaskB = useTasksStore.getState().byId['task-b'];

    // Live 60fps TaskProgress patches only task-a, keeping task-b reference identical
    dispatchIncomingEnvelope({
      seq: 2,
      type: 'task_progress',
      task_id: 'task-a',
      url: taskA.url,
      filename: 'task-a.iso',
      output_path: taskA.output_path,
      downloaded_bytes: 650,
      total_bytes: 1000,
      speed_bps: 4_000_000,
      active_workers: 8,
      total_splits: 3,
      status: 'downloading',
      is_live_recording: false,
      recorded_duration_secs: 0,
      segments: [],
    });

    expect(useTasksStore.getState().byId['task-a'].downloaded_bytes).toBe(650);
    expect(useTasksStore.getState().byId['task-a'].speed_bps).toBe(4_000_000);
    expect(useTasksStore.getState().byId['task-b']).toBe(beforeTaskB);

    // QuotaStatus ingestion
    dispatchIncomingEnvelope({
      seq: 3,
      type: 'quota_status',
      enabled: true,
      used_bytes: 524_288_000,
      limit_bytes: 524_288_000,
      remaining_bytes: 0,
      window_secs: 3600,
      reset_in_secs: 420,
      quota_paused_task_ids: ['task-a'],
    });
    expect(useQueuesStore.getState().quota.enabled).toBe(true);
    expect(useQueuesStore.getState().quota.quota_paused_task_ids).toEqual(['task-a']);

    // SettingsUpdated syncs both settingsStore and uiStore theme/preset/language
    dispatchIncomingEnvelope({
      seq: 4,
      type: 'settings_updated',
      resolved_proxy: 'direct',
      settings: {
        language: 'en',
        download_dir: '/downloads',
        default_max_connections: 8,
        speed_limiter_enabled: true,
        global_speed_limit_kbps: 2048,
        default_user_agent: 'ADM',
        capture_extensions: [],
        excluded_domains: [],
        host_connection_rules: [],
        site_logins: [],
        proxy_mode: 'direct',
        proxy_scheme: 'http',
        proxy_host: '',
        proxy_port: '',
        proxy_username: '',
        proxy_password: '',
        proxy_pac_url: '',
        proxy_bypass_list: [],
        per_protocol_proxies: {},
        ftp_data_mode: 'auto',
        conflict_policy: 'auto_rename',
        duplicate_url_policy: 'ask',
        temp_download_dir: '',
        ignore_server_mtime_on_resume: false,
        set_file_mtime_from_server: false,
        remember_last_category_dir: false,
        offer_prefetch_enabled: false,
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
        media_auto_best_quality: false,
        force_capture_hotkey: 'Alt+Shift',
        bypass_capture_hotkey: 'Alt',
        download_quota: { enabled: true, limit_mb: 500, window_hours: 1 },
        media_panel: {
          custom_extensions: ['mp4'],
          min_size_kb: 512,
          excluded_domains: [],
          capture_audio_players: true,
          show_selection_bubble: true,
        },
        live_recording_max_hours: 6,
        live_recording_max_gb: 20,
        ui_preferences: {
          theme: 'dark',
          preset: 'high_contrast',
          accent_color: '#0ea5e9',
          density: 'compact',
          font_family: '',
          font_size: 13,
          reduced_motion: true,
        },
        quick_update_enabled: true,
        quick_update_interval_days: 7,
      },
    });

    expect(useSettingsStore.getState().settings?.speed_limiter_enabled).toBe(true);
    expect(useSettingsStore.getState().resolvedProxy).toBe('direct');
    expect(useUiStore.getState().theme).toBe('dark');
    expect(useUiStore.getState().preset).toBe('high_contrast');
    expect(useUiStore.getState().language).toBe('en');
    expect(useUiStore.getState().reducedMotion).toBe(true);
  });

  it('reconnects with exponential backoff when socket drops unexpectedly', async () => {
    vi.useFakeTimers();
    const sockets: FakeSocket[] = [];
    const client = new AdmWsClient({
      resolveTarget: async () => ({
        wsUrl: 'ws://127.0.0.1:17890',
        authToken: 'tok',
      }),
      wsFactory: (url) => {
        const s = new FakeSocket(url);
        sockets.push(s);
        return s;
      },
      baseReconnectMs: 200,
      maxReconnectMs: 1000,
      autoHydrate: false,
    });

    await client.connect();
    expect(sockets).toHaveLength(1);
    sockets[0].close();

    await vi.advanceTimersByTimeAsync(250);
    expect(sockets).toHaveLength(2);

    sockets[1].close();
    await vi.advanceTimersByTimeAsync(250);
    // Second backoff is 400ms, so 250ms shouldn't have reconnected yet
    expect(sockets).toHaveLength(2);
    await vi.advanceTimersByTimeAsync(200);
    expect(sockets).toHaveLength(3);

    client.disconnect();
  });
});
