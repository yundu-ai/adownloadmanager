import type { DownloadOfferDto, TaskStatusDto } from '@/ipc/types';
import { useCategoriesStore } from '@/stores/categories';
import { useQueuesStore } from '@/stores/queues';
import { useSettingsStore } from '@/stores/settings';
import { useTasksStore } from '@/stores/tasks';
import { useUiStore } from '@/stores/ui';
import { useWindowsStore } from '@/stores/windows';

export function makeOffer(overrides: Partial<DownloadOfferDto> = {}): DownloadOfferDto {
  return {
    offer_id: 'offer-1',
    browser_download_id: 101,
    url: 'https://cdn.example.com/releases/package.zip',
    filename: 'package.zip',
    mime: 'application/zip',
    file_size: 20_000_000,
    supports_range: true,
    category: 'Compressed',
    save_dir: '/downloads/compressed',
    queue_id: 'main',
    conflict_policy: 'auto_rename',
    referer: 'https://example.com/releases',
    method: 'GET',
    created_at: 1700000100,
    prefetched_bytes: 5_000_000,
    prefetch_status: 'prefetching',
    ...overrides,
  };
}

export function makeTask(id: string, overrides: Partial<TaskStatusDto> = {}): TaskStatusDto {
  return {
    task_id: id,
    url: 'https://cdn.example.com/video-4k.mp4',
    filename: 'video-4k.mp4',
    output_path: '/downloads/video/video-4k.mp4',
    category: 'Video',
    queue_id: 'main',
    queue_order: 0,
    task_kind: 'file',
    downloaded_bytes: 40_000_000,
    total_bytes: 100_000_000,
    speed_bps: 5_000_000,
    active_workers: 4,
    total_splits: 2,
    status: 'downloading',
    completion_action: 'none',
    created_at: 1700000100,
    retry_count: 0,
    ignore_quota: false,
    force_sync_without_validator: false,
    is_live_recording: false,
    recorded_duration_secs: 0,
    awaiting_address_refresh: false,
    headers: {},
    segments: [
      {
        id: 0,
        start: 0,
        current: 25_000_000,
        end: 50_000_000,
        state: 'downloading',
        detail_state: 'Receiving data',
        downloaded_bytes: 25_000_000,
        speed_bps: 2_500_000,
      },
      {
        id: 1,
        start: 50_000_000,
        current: 65_000_000,
        end: 100_000_000,
        state: 'downloading',
        detail_state: 'Receiving data',
        downloaded_bytes: 15_000_000,
        speed_bps: 2_500_000,
      },
    ],
    ...overrides,
  };
}

export function resetAndSeedWindowStores(): void {
  useTasksStore.getState().reset();
  useQueuesStore.getState().reset();
  useCategoriesStore.getState().reset();
  useSettingsStore.getState().reset();
  useUiStore.getState().reset();
  useWindowsStore.getState().reset();
  useUiStore.getState().setReducedMotion(true);

  useCategoriesStore.getState().setCategories([
    {
      id: 'cat-zip',
      name: 'Compressed',
      extensions: ['zip'],
      domain_patterns: [],
      save_dir: '/downloads/compressed',
      sort_order: 1,
    },
    {
      id: 'cat-vid',
      name: 'Video',
      extensions: ['mp4', 'mkv'],
      domain_patterns: [],
      save_dir: '/downloads/video',
      sort_order: 2,
    },
  ]);

  const baseSchedule = {
    start_enabled: false,
    start_time: '',
    stop_enabled: false,
    stop_time: '',
    recurring: true,
    days_mask: 0x7f,
    start_on_startup: false,
    wake_from_sleep: false,
  };

  useQueuesStore.getState().setQueues([
    {
      queue_id: 'main',
      name: 'Main Queue',
      queue_type: 'download',
      max_concurrent: 4,
      running: true,
      sync_interval_mins: 60,
      retry_interval_secs: 30,
      max_retries: 5,
      schedule: baseSchedule,
      completion_action: 'none',
      force_shutdown: false,
    },
    {
      queue_id: 'night',
      name: 'Night Queue',
      queue_type: 'download',
      max_concurrent: 2,
      running: false,
      sync_interval_mins: 60,
      retry_interval_secs: 30,
      max_retries: 5,
      schedule: baseSchedule,
      completion_action: 'none',
      force_shutdown: false,
    },
  ]);
}
