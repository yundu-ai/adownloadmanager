import { beforeEach, describe, expect, it } from 'vitest';
import type { TaskStatusDto } from '@/ipc/types';
import {
  computeTaskStatusCounts,
  selectFilteredTaskIds,
  useTasksStore,
} from './tasks';

function makeTask(id: string, overrides: Partial<TaskStatusDto> = {}): TaskStatusDto {
  return {
    task_id: id,
    url: `https://cdn.example.com/${id}`,
    filename: `${id}.bin`,
    output_path: `/dl/${id}.bin`,
    category: 'General',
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
    created_at: 100,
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

describe('tasksStore', () => {
  beforeEach(() => {
    useTasksStore.getState().reset();
    useTasksStore.getState().setTaskList([
      makeTask('t1', {
        filename: 'ubuntu-24.iso',
        category: 'Programs',
        queue_id: 'main',
        status: 'downloading',
        downloaded_bytes: 500,
        total_bytes: 1000,
        speed_bps: 5_000_000,
        created_at: 300,
      }),
      makeTask('t2', {
        filename: 'lecture.mp4',
        category: 'Video',
        queue_id: 'sync-docs',
        status: 'completed',
        downloaded_bytes: 2000,
        total_bytes: 2000,
        created_at: 200,
      }),
      makeTask('t3', {
        filename: 'archive.zip',
        category: 'Compressed',
        queue_id: 'main',
        status: 'quota_paused',
        downloaded_bytes: 200,
        total_bytes: 4000,
        created_at: 400,
      }),
      makeTask('t4', {
        filename: 'notes.pdf',
        category: 'Documents',
        queue_id: 'main',
        status: 'queued',
        downloaded_bytes: 0,
        total_bytes: 500,
        created_at: 100,
      }),
    ]);
  });

  it('computes accurate live status counts', () => {
    const { byId, order } = useTasksStore.getState();
    expect(computeTaskStatusCounts(byId, order)).toEqual({
      all: 4,
      downloading: 1,
      queued: 1,
      completed: 1,
      paused_failed: 1,
    });
  });

  it('filters by status, category, queue, and search keyword', () => {
    const store = useTasksStore.getState();

    store.setStatusFilter('downloading');
    expect(selectFilteredTaskIds(useTasksStore.getState())).toEqual(['t1']);

    store.setStatusFilter('paused_failed');
    expect(selectFilteredTaskIds(useTasksStore.getState())).toEqual(['t3']);

    store.setCategoryFilter('Video');
    expect(selectFilteredTaskIds(useTasksStore.getState())).toEqual(['t2']);

    store.setQueueFilter('sync-docs');
    expect(selectFilteredTaskIds(useTasksStore.getState())).toEqual(['t2']);

    store.setStatusFilter('all');
    store.setSearchQuery('ubuntu');
    expect(selectFilteredTaskIds(useTasksStore.getState())).toEqual(['t1']);
  });

  it('sorts by filename, size, and speed with toggle direction', () => {
    const store = useTasksStore.getState();
    store.setSort('filename');
    expect(selectFilteredTaskIds(useTasksStore.getState())).toEqual([
      't3',
      't2',
      't4',
      't1',
    ]);

    store.setSort('filename'); // toggles desc
    expect(selectFilteredTaskIds(useTasksStore.getState())).toEqual([
      't1',
      't4',
      't2',
      't3',
    ]);

    store.setSort('size'); // desc default
    expect(selectFilteredTaskIds(useTasksStore.getState())).toEqual([
      't3',
      't2',
      't1',
      't4',
    ]);
  });

  it('supports multi-select, range select, and fine-grained progress patching', () => {
    const store = useTasksStore.getState();
    const visible = ['t3', 't1', 't2', 't4'];

    store.selectOnly('t3');
    expect(useTasksStore.getState().selectedIds).toEqual(['t3']);

    store.selectRange('t2', visible);
    expect(useTasksStore.getState().selectedIds).toEqual(['t3', 't1', 't2']);

    store.toggleSelect('t1');
    expect(useTasksStore.getState().selectedIds).toEqual(['t3', 't2']);

    const untouchedRef = useTasksStore.getState().byId['t2'];
    const unknown = store.patchTaskProgress({
      task_id: 't1',
      downloaded_bytes: 900,
      total_bytes: 1000,
      speed_bps: 8_000_000,
      active_workers: 4,
      total_splits: 2,
      status: 'downloading',
      is_live_recording: false,
      recorded_duration_secs: 0,
      segments: [],
    });
    expect(unknown).toBe(false);
    expect(useTasksStore.getState().byId['t1'].downloaded_bytes).toBe(900);
    expect(useTasksStore.getState().byId['t2']).toBe(untouchedRef);

    // Unknown task returns true to trigger a full TaskList refresh
    const needsRefresh = store.patchTaskProgress({
      task_id: 'missing',
      downloaded_bytes: 10,
      total_bytes: 100,
      speed_bps: 10,
      active_workers: 1,
      total_splits: 0,
      status: 'downloading',
      is_live_recording: false,
      recorded_duration_secs: 0,
      segments: [],
    });
    expect(needsRefresh).toBe(true);
  });
});
