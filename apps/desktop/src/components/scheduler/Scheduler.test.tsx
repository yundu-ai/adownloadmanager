import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, fireEvent, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { App } from '@/App';
import * as dispatchMod from '@/ipc/dispatch';
import { useQueuesStore } from '@/stores/queues';
import { useTasksStore } from '@/stores/tasks';
import {
  createMockDataTransfer,
  resetAndSeedSchedulerState,
} from './testFixtures';

describe('Ticket 16: Queue Scheduler, Sync Queue, Cross-Queue DnD, Power Countdown & Quota UI', () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    resetAndSeedSchedulerState();
  });

  it('creates Download & Sync queues, protects main queue, and configures schedule, retry, completion & wake options', async () => {
    const spy = vi.spyOn(dispatchMod, 'sendIpcCommand').mockReturnValue(true);
    const user = userEvent.setup();
    render(<App autoConnect={false} />);

    // Navigate to Scheduler workbench
    await user.click(screen.getByRole('button', { name: '计划与队列' }));
    expect(screen.getByTestId('scheduler-workbench')).toBeInTheDocument();

    // Main queue must be protected from deletion and rename
    expect(screen.getByTestId('queue-name-input')).toBeDisabled();
    expect(screen.getByTestId('queue-delete-btn')).toBeDisabled();

    // 1. Create a Download Queue
    await user.click(screen.getByTestId('new-queue-btn'));
    await user.type(screen.getByTestId('new-queue-name'), 'Weekend ISOs');
    fireEvent.change(screen.getByTestId('new-queue-max-concurrent'), {
      target: { value: '3' },
    });
    await user.click(screen.getByTestId('new-queue-submit'));
    expect(spy).toHaveBeenCalledWith({
      type: 'create_queue',
      name: 'Weekend ISOs',
      queue_type: 'download',
      max_concurrent: 3,
      sync_interval_mins: null,
    });

    // 2. Create a Sync Queue
    await user.click(screen.getByTestId('new-queue-btn'));
    await user.click(screen.getByTestId('new-queue-type-sync'));
    await user.type(screen.getByTestId('new-queue-name'), 'SDK Mirror');
    fireEvent.change(screen.getByTestId('new-queue-sync-interval'), {
      target: { value: '90' },
    });
    await user.click(screen.getByTestId('new-queue-submit'));
    expect(spy).toHaveBeenCalledWith(
      expect.objectContaining({
        type: 'create_queue',
        name: 'SDK Mirror',
        queue_type: 'sync',
        sync_interval_mins: 90,
      }),
    );

    // 3. Configure Download Queue 'night-dl': one-time date, startup, retry, completion command, force_shutdown, wake_from_sleep
    await user.click(screen.getByTestId('queue-item-night-dl'));
    expect(screen.getByTestId('queue-name-input')).not.toBeDisabled();
    expect(screen.getByTestId('queue-delete-btn')).not.toBeDisabled();

    fireEvent.change(screen.getByTestId('queue-name-input'), {
      target: { value: 'Overnight ISO' },
    });
    fireEvent.change(screen.getByTestId('queue-max-concurrent-input'), {
      target: { value: '6' },
    });
    await user.click(screen.getByTestId('queue-start-enabled'));
    fireEvent.change(screen.getByTestId('queue-start-time'), {
      target: { value: '01:30' },
    });
    await user.click(screen.getByTestId('queue-mode-onetime'));
    fireEvent.change(screen.getByTestId('queue-onetime-date'), {
      target: { value: '2026-12-25' },
    });
    await user.click(screen.getByTestId('queue-start-on-startup'));
    fireEvent.change(screen.getByTestId('queue-retry-interval'), {
      target: { value: '45' },
    });
    fireEvent.change(screen.getByTestId('queue-max-retries'), {
      target: { value: '0' },
    });
    fireEvent.change(screen.getByTestId('queue-completion-command'), {
      target: { value: '/usr/local/bin/notify.sh --done' },
    });
    fireEvent.change(screen.getByTestId('queue-completion-action'), {
      target: { value: 'shutdown' },
    });
    await user.click(screen.getByTestId('queue-force-shutdown'));
    await user.click(screen.getByTestId('queue-wake-from-sleep'));

    expect(screen.getByTestId('wake-timer-note')).toHaveTextContent(
      'pmset schedule privileges',
    );

    await user.click(screen.getByTestId('queue-save-btn'));
    expect(spy).toHaveBeenCalledWith(
      expect.objectContaining({
        type: 'configure_queue',
        queue_id: 'night-dl',
        name: 'Overnight ISO',
        max_concurrent: 6,
        retry_interval_secs: 45,
        max_retries: 0,
        completion_action: 'shutdown',
        completion_command: '/usr/local/bin/notify.sh --done',
        force_shutdown: true,
        schedule: expect.objectContaining({
          start_enabled: true,
          start_time: '01:30',
          recurring: false,
          one_time_date: '2026-12-25',
          start_on_startup: true,
          wake_from_sleep: true,
        }),
      }),
    );

    // Delete non-main queue dispatches delete_queue
    await user.click(screen.getByTestId('queue-delete-btn'));
    expect(spy).toHaveBeenCalledWith({
      type: 'delete_queue',
      queue_id: 'night-dl',
    });

    // 4. Configure Sync Queue 'docs-sync': weekday toggle, sync_interval_mins, Sync Now, and per-task force_sync_without_validator
    await user.click(screen.getByTestId('queue-item-docs-sync'));
    await user.click(screen.getByTestId('queue-day-pill-5')); // Toggle Saturday bit (1 << 5 = 0x20; 0x1f | 0x20 = 0x3f)
    fireEvent.change(screen.getByTestId('queue-sync-interval'), {
      target: { value: '120' },
    });
    await user.click(screen.getByTestId('queue-save-btn'));
    expect(spy).toHaveBeenCalledWith(
      expect.objectContaining({
        type: 'configure_queue',
        queue_id: 'docs-sync',
        sync_interval_mins: 120,
        schedule: expect.objectContaining({ days_mask: 0x3f }),
      }),
    );

    await user.click(screen.getByTestId('queue-sync-now-btn'));
    expect(spy).toHaveBeenCalledWith({
      type: 'trigger_sync_queue',
      queue_id: 'docs-sync',
    });

    // Files in Queue tab for Sync Queue: shows server_last_modified, disables Download Queue move targets for completed task, toggles force_sync
    await user.click(screen.getByTestId('scheduler-tab-files'));
    const syncRow = screen.getByTestId('queue-file-row-t-done');
    expect(syncRow).toHaveTextContent('Thu, 11 Dec 2026 04:00:00 GMT');
    const moveSelect = screen.getByTestId('queue-file-move-t-done') as HTMLSelectElement;
    const dlOption = Array.from(moveSelect.options).find((o) => o.value === 'main');
    expect(dlOption?.disabled).toBe(true);

    await user.click(screen.getByTestId('queue-file-force-sync-t-done'));
    expect(spy).toHaveBeenCalledWith({
      type: 'update_task_properties',
      task_id: 't-done',
      force_sync_without_validator: true,
    });
  });

  it('reorders tasks in a queue via Up/Down buttons and HTML5 drag-and-drop sending reorder_queue_tasks', async () => {
    const spy = vi.spyOn(dispatchMod, 'sendIpcCommand').mockReturnValue(true);
    const user = userEvent.setup();
    render(<App autoConnect={false} />);

    await user.click(screen.getByRole('button', { name: '计划与队列' }));
    await user.click(screen.getByTestId('scheduler-tab-files'));

    // Move second task (t-b) up -> [t-b, t-a, t-c]
    await user.click(screen.getByTestId('queue-file-up-t-b'));
    expect(spy).toHaveBeenCalledWith({
      type: 'reorder_queue_tasks',
      queue_id: 'main',
      task_ids: ['t-b', 't-a', 't-c'],
    });

    // Drag third task (t-c) onto first task (t-b) -> [t-c, t-b, t-a]
    const dt = createMockDataTransfer();
    const rowC = screen.getByTestId('queue-file-row-t-c');
    const rowB = screen.getByTestId('queue-file-row-t-b');
    fireEvent.dragStart(rowC, { dataTransfer: dt });
    fireEvent.dragOver(rowB, { dataTransfer: dt });
    fireEvent.drop(rowB, { dataTransfer: dt });

    expect(spy).toHaveBeenCalledWith({
      type: 'reorder_queue_tasks',
      queue_id: 'main',
      task_ids: ['t-c', 't-b', 't-a'],
    });
  });

  it('enforces cross-queue DnD from main table to sidebar: rejects completed on Download Queue, allows on Sync Queue, handles multi-select', () => {
    const spy = vi.spyOn(dispatchMod, 'sendIpcCommand').mockReturnValue(true);
    render(<App autoConnect={false} />);

    const completedRow = screen.getByTestId('task-row-t-done');
    const dlQueueTarget = screen.getByTestId('sidebar-queue-night-dl');
    const syncQueueTarget = screen.getByTestId('sidebar-queue-docs-sync');

    // 1. Completed task -> Download Queue: blocked with banner, no move_task
    const dt1 = createMockDataTransfer();
    fireEvent.dragStart(completedRow, { dataTransfer: dt1 });
    fireEvent.dragOver(dlQueueTarget, { dataTransfer: dt1 });
    fireEvent.drop(dlQueueTarget, { dataTransfer: dt1 });

    expect(spy).not.toHaveBeenCalledWith(
      expect.objectContaining({ type: 'move_task', task_id: 't-done' }),
    );
    expect(screen.getByTestId('action-banner')).toHaveTextContent('已完成');

    // 2. Completed task -> Sync Queue: allowed
    const dt2 = createMockDataTransfer();
    fireEvent.dragStart(completedRow, { dataTransfer: dt2 });
    fireEvent.dragOver(syncQueueTarget, { dataTransfer: dt2 });
    fireEvent.drop(syncQueueTarget, { dataTransfer: dt2 });

    expect(spy).toHaveBeenCalledWith({
      type: 'move_task',
      task_id: 't-done',
      queue_id: 'docs-sync',
    });

    // 3. Multi-selected mixed tasks (t-a unfinished + t-done completed) -> Download Queue: moves ONLY t-a!
    spy.mockClear();
    act(() => {
      useTasksStore.getState().selectAll(['t-a', 't-done']);
    });
    const unfinishedRow = screen.getByTestId('task-row-t-a');
    const dt3 = createMockDataTransfer();
    fireEvent.dragStart(unfinishedRow, { dataTransfer: dt3 });
    fireEvent.dragOver(dlQueueTarget, { dataTransfer: dt3 });
    fireEvent.drop(dlQueueTarget, { dataTransfer: dt3 });

    expect(spy).toHaveBeenCalledWith({
      type: 'move_task',
      task_id: 't-a',
      queue_id: 'night-dl',
    });
    expect(spy).not.toHaveBeenCalledWith(
      expect.objectContaining({ type: 'move_task', task_id: 't-done' }),
    );
  });

  it('renders global PowerCountdownModal when active and dispatches cancel_power_action', async () => {
    const spy = vi.spyOn(dispatchMod, 'sendIpcCommand').mockReturnValue(true);
    const user = userEvent.setup();
    useQueuesStore.getState().setPowerCountdown({
      countdown_id: 'cd-42',
      source: 'night-dl',
      action: 'shutdown',
      remaining_secs: 25,
    });

    render(<App autoConnect={false} />);

    const modal = screen.getByTestId('power-countdown-modal');
    expect(modal).toBeInTheDocument();
    expect(within(modal).getByTestId('power-countdown-remaining')).toHaveTextContent('25');
    expect(modal).toHaveTextContent('Nightly Batch');

    await user.click(screen.getByTestId('power-countdown-cancel'));
    expect(spy).toHaveBeenCalledWith({
      type: 'cancel_power_action',
      countdown_id: 'cd-42',
    });
    expect(screen.queryByTestId('power-countdown-modal')).not.toBeInTheDocument();
  });

  it('jumps from Sidebar Quota Mini-Gauge to QuotaPanel, saves quota settings, and triggers Ignore Quota & Resume', async () => {
    const spy = vi.spyOn(dispatchMod, 'sendIpcCommand').mockReturnValue(true);
    const user = userEvent.setup();
    render(<App autoConnect={false} />);

    // Sidebar mini-gauge shows live percentage and jumps directly to QuotaPanel
    const gauge = screen.getByTestId('quota-mini-gauge');
    expect(gauge).toHaveTextContent('80%');
    await user.click(gauge);

    const quotaPanel = screen.getByTestId('quota-panel');
    expect(quotaPanel).toBeInTheDocument();
    expect(quotaPanel).toHaveTextContent('400 MB');
    expect(quotaPanel).toHaveTextContent('100 MB');
    expect(quotaPanel).toHaveTextContent('15m 00s');

    // Configure & save -> update_settings + get_quota_status
    fireEvent.change(screen.getByTestId('quota-limit-mb'), {
      target: { value: '2048' },
    });
    fireEvent.change(screen.getByTestId('quota-window-hours'), {
      target: { value: '4' },
    });
    await user.click(screen.getByTestId('quota-save-btn'));

    expect(spy).toHaveBeenCalledWith(
      expect.objectContaining({
        type: 'update_settings',
        settings: expect.objectContaining({
          download_quota: {
            enabled: true,
            limit_mb: 2048,
            window_hours: 4,
          },
        }),
      }),
    );
    expect(spy).toHaveBeenCalledWith({ type: 'get_quota_status' });

    // One-click Ignore Quota & Resume on QuotaPaused task
    const pausedRow = screen.getByTestId('quota-paused-row-t-quota');
    expect(pausedRow).toHaveTextContent('big-archive.tar.gz');
    await user.click(screen.getByTestId('quota-ignore-resume-t-quota'));
    expect(spy).toHaveBeenCalledWith({
      type: 'update_task_properties',
      task_id: 't-quota',
      ignore_quota: true,
    });
  });
});
