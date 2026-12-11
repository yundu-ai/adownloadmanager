import { beforeEach, describe, expect, it } from 'vitest';
import { fireEvent, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { App } from '@/App';
import { useCategoriesStore } from '@/stores/categories';
import { useConnectionStore } from '@/stores/connection';
import { useQueuesStore } from '@/stores/queues';
import { useSettingsStore } from '@/stores/settings';
import { useTasksStore } from '@/stores/tasks';
import { useUiStore } from '@/stores/ui';

function seedDemoState() {
  useConnectionStore.getState().setConnected({
    wsUrl: 'ws://127.0.0.1:17890',
    daemonVersion: '0.1.0',
    portableMode: true,
    dataDir: '/tmp/adm-portable',
  });
  useCategoriesStore.getState().setCategories([
    {
      id: 'cat-vid',
      name: 'Video',
      extensions: ['mp4', 'mkv'],
      domain_patterns: ['*.googlevideo.com'],
      save_dir: '/downloads/video',
      sort_order: 1,
    },
  ]);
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
      schedule: {
        start_enabled: false,
        start_time: '',
        stop_enabled: false,
        stop_time: '',
        recurring: true,
        days_mask: 0x7f,
        start_on_startup: false,
        wake_from_sleep: false,
      },
      completion_action: 'none',
      force_shutdown: false,
    },
    {
      queue_id: 'docs-sync',
      name: 'Docs Sync',
      queue_type: 'sync',
      max_concurrent: 2,
      running: false,
      sync_interval_mins: 30,
      retry_interval_secs: 30,
      max_retries: 5,
      schedule: {
        start_enabled: true,
        start_time: '02:00',
        stop_enabled: false,
        stop_time: '',
        recurring: true,
        days_mask: 0x7f,
        start_on_startup: false,
        wake_from_sleep: false,
      },
      completion_action: 'none',
      force_shutdown: false,
    },
  ]);
  useQueuesStore.getState().setQuota({
    enabled: true,
    used_bytes: 400 * 1024 * 1024,
    limit_bytes: 500 * 1024 * 1024,
    remaining_bytes: 100 * 1024 * 1024,
    window_secs: 3600,
    reset_in_secs: 900,
    quota_paused_task_ids: ['t2'],
  });
  useTasksStore.getState().setTaskList([
    {
      task_id: 't1',
      url: 'https://cdn.example.com/ubuntu-24.04.iso',
      filename: 'ubuntu-24.04.iso',
      output_path: '/downloads/ubuntu-24.04.iso',
      category: 'Programs',
      queue_id: 'main',
      queue_order: 0,
      task_kind: 'file',
      downloaded_bytes: 500_000_000,
      total_bytes: 1_000_000_000,
      speed_bps: 12_500_000,
      active_workers: 8,
      total_splits: 4,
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
      segments: [],
    },
    {
      task_id: 't2',
      url: 'https://cdn.example.com/release-notes.pdf',
      filename: 'release-notes.pdf',
      output_path: '/downloads/release-notes.pdf',
      category: 'Video',
      queue_id: 'docs-sync',
      queue_order: 1,
      task_kind: 'file',
      downloaded_bytes: 20_000,
      total_bytes: 100_000,
      speed_bps: 0,
      active_workers: 0,
      total_splits: 0,
      status: 'quota_paused',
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
    },
  ]);
}

describe('Main desktop three-pane shell', () => {
  beforeEach(() => {
    useTasksStore.getState().reset();
    useQueuesStore.getState().reset();
    useCategoriesStore.getState().reset();
    useSettingsStore.getState().reset();
    useConnectionStore.getState().reset();
    useUiStore.getState().reset();
    seedDemoState();
  });

  it('renders left rail (status, categories, download vs sync queues, quota gauge) and task table', () => {
    render(<App autoConnect={false} />);

    const sidebar = screen.getByTestId('sidebar');
    expect(sidebar).toBeInTheDocument();
    expect(screen.getByTestId('quota-mini-gauge')).toHaveTextContent('配额暂停 (1)');
    expect(within(sidebar).getByText('Main Queue')).toBeInTheDocument();
    expect(within(sidebar).getByText('Docs Sync')).toBeInTheDocument();
    expect(within(sidebar).getByText('同步')).toBeInTheDocument();
    expect(screen.getByTestId('task-row-t1')).toHaveTextContent('ubuntu-24.04.iso');
    expect(screen.getByTestId('task-row-t2')).toHaveTextContent('release-notes.pdf');
    expect(screen.getByTestId('speed-quota-capsule')).toHaveTextContent('MB/s');
  });

  it('focuses global search on Ctrl/Cmd+F, filters rows, and clears on Escape', async () => {
    const user = userEvent.setup();
    render(<App autoConnect={false} />);

    const search = screen.getByRole('searchbox');
    expect(document.activeElement).not.toBe(search);

    fireEvent.keyDown(window, { key: 'f', ctrlKey: true });
    expect(document.activeElement).toBe(search);

    await user.type(search, 'ubuntu');
    expect(screen.getByTestId('task-row-t1')).toBeInTheDocument();
    expect(screen.queryByTestId('task-row-t2')).not.toBeInTheDocument();

    fireEvent.keyDown(search, { key: 'Escape' });
    expect(search).toHaveValue('');
    expect(screen.getByTestId('task-row-t2')).toBeInTheDocument();
  });

  it('toggles sidebar collapse, language (zh-CN <-> en), and settings visual presets', async () => {
    const user = userEvent.setup();
    render(<App autoConnect={false} />);

    const sidebar = screen.getByTestId('sidebar');
    expect(sidebar).toHaveAttribute('data-collapsed', 'false');

    await user.click(screen.getByRole('button', { name: '折叠侧边栏' }));
    expect(sidebar).toHaveAttribute('data-collapsed', 'true');

    await user.click(screen.getByRole('button', { name: '展开侧边栏' }));
    expect(sidebar).toHaveAttribute('data-collapsed', 'false');

    // Switch language zh-CN -> en
    await user.click(screen.getByRole('button', { name: 'Switch to English' }));
    expect(screen.getByRole('button', { name: 'New download' })).toBeInTheDocument();

    // Open Settings view and switch visual preset to High Contrast
    await user.click(screen.getByRole('button', { name: 'Settings' }));
    await user.click(screen.getByRole('button', { name: 'High Contrast' }));
    expect(document.documentElement.dataset.preset).toBe('high_contrast');
  });
});
