import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { App } from '@/App';
import * as dispatchMod from '@/ipc/dispatch';
import type { TaskStatusDto } from '@/ipc/types';
import { formatLocalTimestamp } from '@/lib/format';
import { useCategoriesStore } from '@/stores/categories';
import { useDialogsStore } from '@/stores/dialogs';
import { useQueuesStore } from '@/stores/queues';
import { useTasksStore } from '@/stores/tasks';
import { loadPersistedUi, UI_STORAGE_KEY, useUiStore } from '@/stores/ui';

function makeTask(id: string, overrides: Partial<TaskStatusDto> = {}): TaskStatusDto {
  return {
    task_id: id,
    url: `https://cdn.example.com/${id}.iso`,
    filename: `${id}.iso`,
    output_path: `/downloads/${id}.iso`,
    category: 'Programs',
    queue_id: 'main',
    queue_order: 0,
    task_kind: 'file',
    downloaded_bytes: 500_000,
    total_bytes: 1_000_000,
    speed_bps: 250_000,
    active_workers: 4,
    total_splits: 2,
    status: 'downloading',
    completion_action: 'none',
    created_at: 1700000100,
    last_attempt_at: 1700000500,
    retry_count: 1,
    ignore_quota: false,
    force_sync_without_validator: false,
    is_live_recording: false,
    recorded_duration_secs: 0,
    referer: 'https://releases.example.com/page',
    description: 'ISO release build',
    awaiting_address_refresh: false,
    headers: {},
    segments: [],
    ...overrides,
  };
}

function seedState() {
  useCategoriesStore.getState().setCategories([
    {
      id: 'cat-vid',
      name: 'Video',
      extensions: ['mp4'],
      domain_patterns: [],
      save_dir: '/downloads/video',
      sort_order: 1,
    },
    {
      id: 'cat-docs',
      name: 'Documents',
      extensions: ['pdf'],
      domain_patterns: [],
      save_dir: '/downloads/docs',
      sort_order: 2,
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
      queue_id: 'sync-1',
      name: 'Mirror Sync',
      queue_type: 'sync',
      max_concurrent: 2,
      running: false,
      sync_interval_mins: 30,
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
  ]);
  useTasksStore.getState().setTaskList([
    makeTask('t1', {
      filename: 'alpha.iso',
      status: 'downloading',
      created_at: 1700000100,
    }),
    makeTask('t2', {
      filename: 'beta.pdf',
      category: 'Documents',
      status: 'completed',
      downloaded_bytes: 2_000_000,
      total_bytes: 2_000_000,
      speed_bps: 0,
      active_workers: 0,
      total_splits: 0,
      created_at: 1700000200,
    }),
  ]);
}

describe('Customizable Task Table, Toolbar Customization, and Multi-Select Context Menu', () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    useTasksStore.getState().reset();
    useQueuesStore.getState().reset();
    useCategoriesStore.getState().reset();
    useDialogsStore.getState().reset();
    useUiStore.getState().reset();
    useUiStore.getState().setReducedMotion(true);
    seedState();
  });

  it('persists column visibility, drag-to-resize width, column reorder, reset, and formats timestamps in local timezone', async () => {
    const user = userEvent.setup();
    render(<App autoConnect={false} />);

    // Verify local-timezone created_at rendering
    const expectedLocalTime = formatLocalTimestamp(1700000100);
    expect(screen.getByTestId('task-row-t1')).toHaveTextContent(expectedLocalTime);

    // Open Columns popover and reveal hidden columns (save_path, referer, description, last_attempt_at)
    await user.click(screen.getByRole('button', { name: '自定义列' }));
    const popover = screen.getByTestId('columns-popover');

    await user.click(within(popover).getByLabelText('保存路径'));
    await user.click(within(popover).getByLabelText('来源页 Referer'));
    await user.click(within(popover).getByLabelText('说明'));
    await user.click(within(popover).getByLabelText('上次尝试'));

    expect(screen.getByTestId('col-header-save_path')).toBeInTheDocument();
    expect(screen.getByTestId('col-header-referer')).toBeInTheDocument();
    expect(screen.getByTestId('task-row-t1')).toHaveTextContent('ISO release build');
    expect(screen.getByTestId('task-row-t1')).toHaveTextContent(
      formatLocalTimestamp(1700000500),
    );

    // Drag-to-resize filename column width by +60px
    const initialWidth = useUiStore
      .getState()
      .tableColumns.find((c) => c.id === 'filename')!.width;
    const resizeHandle = screen.getByTestId('col-resize-filename');
    fireEvent.mouseDown(resizeHandle, { clientX: 200 });
    fireEvent.mouseMove(window, { clientX: 260 });
    fireEvent.mouseUp(window);

    const resizedWidth = useUiStore
      .getState()
      .tableColumns.find((c) => c.id === 'filename')!.width;
    expect(resizedWidth).toBe(initialWidth + 60);

    // Reorder column via popover Move Up button
    await user.click(within(popover).getByRole('button', { name: '上移 分类' }));
    expect(useUiStore.getState().tableColumns[0].id).toBe('category');

    // Verify persisted state reloads cleanly from localStorage
    const reloaded = loadPersistedUi();
    expect(reloaded.tableColumns[0].id).toBe('category');
    expect(reloaded.tableColumns.find((c) => c.id === 'filename')?.width).toBe(
      initialWidth + 60,
    );
    expect(reloaded.tableColumns.find((c) => c.id === 'referer')?.visible).toBe(true);

    // Reset columns restores defaults
    await user.click(within(popover).getByRole('button', { name: '重置默认列' }));
    expect(useUiStore.getState().tableColumns[0].id).toBe('filename');
    expect(useUiStore.getState().tableColumns.find((c) => c.id === 'referer')?.visible).toBe(
      false,
    );
  });

  it('customizes toolbar button visibility & order, persists to localStorage, and resets', async () => {
    const user = userEvent.setup();
    render(<App autoConnect={false} />);

    expect(screen.getByTestId('toolbar-btn-grabber')).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: '自定义工具栏' }));
    const panel = screen.getByTestId('toolbar-customizer');

    // Toggle grabber off
    await user.click(within(panel).getByLabelText('抓站'));
    expect(screen.queryByTestId('toolbar-btn-grabber')).not.toBeInTheDocument();

    // Move stream button up above add_url
    await user.click(within(panel).getByRole('button', { name: '上移 流媒体' }));
    expect(useUiStore.getState().toolbarButtons[0].id).toBe('add_media');

    const stored = JSON.parse(window.localStorage.getItem(UI_STORAGE_KEY) || '{}');
    expect(stored.toolbarButtons[0].id).toBe('add_media');

    // Reset to defaults
    await user.click(within(panel).getByRole('button', { name: '恢复默认工具栏' }));
    expect(useUiStore.getState().toolbarButtons[0].id).toBe('add_url');
    expect(screen.getByTestId('toolbar-btn-grabber')).toBeInTheDocument();
  });

  it('handles context menu actions: clear completed, batch save dir, delete with disk checkbox, and blocks completed tasks from Download Queues', async () => {
    const sendSpy = vi.spyOn(dispatchMod, 'sendIpcCommand').mockReturnValue(true);
    const user = userEvent.setup();
    render(<App autoConnect={false} />);

    // Right-click on completed task t2
    const rowT2 = screen.getByTestId('task-row-t2');
    fireEvent.contextMenu(rowT2, { clientX: 120, clientY: 160 });

    const menu = screen.getByTestId('task-context-menu');
    expect(menu).toBeInTheDocument();

    // Open Move to Queue submenu -> Download Queue must be disabled for completed task, Sync Queue enabled!
    await user.click(within(menu).getByRole('menuitem', { name: '移动到队列' }));
    const queueSub = screen.getByTestId('submenu-queue');
    const mainQueueBtn = within(queueSub).getByRole('menuitem', { name: /Main Queue/ });
    const syncQueueBtn = within(queueSub).getByRole('menuitem', { name: /Mirror Sync/ });
    expect(mainQueueBtn).toBeDisabled();
    expect(syncQueueBtn).not.toBeDisabled();

    await user.click(syncQueueBtn);
    expect(sendSpy).toHaveBeenCalledWith({
      type: 'move_task',
      task_id: 't2',
      queue_id: 'sync-1',
    });

    // Clear Completed Records sends safe clear_completed_tasks (delete_files: false)
    fireEvent.contextMenu(rowT2, { clientX: 120, clientY: 160 });
    await user.click(screen.getByRole('menuitem', { name: '清除已完成记录' }));
    expect(sendSpy).toHaveBeenCalledWith({
      type: 'clear_completed_tasks',
      delete_files: false,
    });

    // Ctrl+A selects all, then right-click -> Batch Change Save Directory
    fireEvent.keyDown(window, { key: 'a', ctrlKey: true });
    expect(useTasksStore.getState().selectedIds).toHaveLength(2);

    fireEvent.contextMenu(rowT2, { clientX: 100, clientY: 100 });
    await user.click(screen.getByRole('menuitem', { name: '批量修改保存目录…' }));

    const batchDialog = screen.getByTestId('batch-savedir-dialog');
    const dirInput = within(batchDialog).getByLabelText('目标保存目录');
    await user.clear(dirInput);
    await user.type(dirInput, '/mnt/archive');
    await user.click(within(batchDialog).getByRole('button', { name: '确认' }));
    expect(sendSpy).toHaveBeenCalledWith({
      type: 'batch_change_save_dir',
      task_ids: expect.arrayContaining(['t1', 't2']),
      target_dir: '/mnt/archive',
    });

    // Press Delete key -> opens delete confirmation with explicit local-files checkbox
    fireEvent.keyDown(window, { key: 'Delete' });
    const delDialog = screen.getByTestId('delete-tasks-dialog');
    const diskCheckbox = within(delDialog).getByRole('checkbox');
    expect(diskCheckbox).not.toBeChecked();
    await user.click(diskCheckbox);
    await user.click(within(delDialog).getByRole('button', { name: /确认删除/ }));

    expect(sendSpy).toHaveBeenCalledWith({
      type: 'delete_task',
      task_id: 't1',
      delete_file: true,
    });
    expect(sendSpy).toHaveBeenCalledWith({
      type: 'delete_task',
      task_id: 't2',
      delete_file: true,
    });
  });
});
