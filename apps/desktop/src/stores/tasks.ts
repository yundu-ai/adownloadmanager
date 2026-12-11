import { create } from 'zustand';
import type { SegmentDto, TaskStatusDto } from '@/ipc/types';
import {
  computeEtaSeconds,
  computeTaskProgress,
  isActiveTaskStatus,
  isCompletedTaskStatus,
  isPausedOrFailedTaskStatus,
  isQueuedTaskStatus,
} from '@/lib/format';
import type { TaskColumnId } from './tablePrefs';

export type TaskStatusFilter =
  | 'all'
  | 'downloading'
  | 'queued'
  | 'completed'
  | 'paused_failed';

export type TaskSortKey = TaskColumnId;

export type SortDirection = 'asc' | 'desc';

export interface TaskProgressPatch {
  task_id: string;
  url?: string;
  filename?: string;
  output_path?: string;
  downloaded_bytes: number;
  total_bytes: number | null;
  speed_bps: number;
  active_workers: number;
  total_splits: number;
  status: string;
  is_live_recording: boolean;
  recorded_duration_secs: number;
  segments: SegmentDto[];
}

export interface TasksState {
  byId: Record<string, TaskStatusDto>;
  order: string[];
  selectedIds: string[];
  activeInspectorId: string | null;
  statusFilter: TaskStatusFilter;
  categoryFilter: string | null;
  queueFilter: string | null;
  searchQuery: string;
  sortBy: TaskSortKey;
  sortDir: SortDirection;
  setTaskList: (tasks: TaskStatusDto[]) => void;
  /** Patch a single task in place for 60fps updates; returns true if the task was unknown and a full refresh is advised. */
  patchTaskProgress: (patch: TaskProgressPatch) => boolean;
  patchTaskChecksum: (taskId: string, actual: string, status: string) => void;
  patchTaskAddressRefresh: (taskId: string, awaiting: boolean) => void;
  patchTaskFlags: (
    taskId: string,
    patch: Partial<Pick<TaskStatusDto, 'ignore_quota' | 'force_sync_without_validator' | 'queue_id'>>,
  ) => void;
  optimisticReorderQueueTasks: (queueId: string, orderedTaskIds: string[]) => void;
  selectOnly: (taskId: string) => void;
  toggleSelect: (taskId: string) => void;
  selectRange: (targetId: string, visibleOrder: string[]) => void;
  selectAll: (ids: string[]) => void;
  clearSelection: () => void;
  setActiveInspector: (taskId: string | null) => void;
  setStatusFilter: (filter: TaskStatusFilter) => void;
  setCategoryFilter: (category: string | null) => void;
  setQueueFilter: (queueId: string | null) => void;
  setSearchQuery: (query: string) => void;
  setSort: (key: TaskSortKey) => void;
  reset: () => void;
}

const initialState = {
  byId: {} as Record<string, TaskStatusDto>,
  order: [] as string[],
  selectedIds: [] as string[],
  activeInspectorId: null as string | null,
  statusFilter: 'all' as TaskStatusFilter,
  categoryFilter: null as string | null,
  queueFilter: null as string | null,
  searchQuery: '',
  sortBy: 'created_at' as TaskSortKey,
  sortDir: 'desc' as SortDirection,
};

const ASC_DEFAULT_KEYS = new Set<TaskSortKey>([
  'filename',
  'category',
  'queue',
  'status',
  'save_path',
  'referer',
  'description',
  'eta',
]);

export const useTasksStore = create<TasksState>((set, get) => ({
  ...initialState,
  setTaskList: (tasks) => {
    const byId: Record<string, TaskStatusDto> = {};
    const order: string[] = [];
    for (const task of tasks) {
      byId[task.task_id] = task;
      order.push(task.task_id);
    }
    set((prev) => {
      const selectedIds = prev.selectedIds.filter((id) => id in byId);
      const activeInspectorId =
        prev.activeInspectorId && prev.activeInspectorId in byId
          ? prev.activeInspectorId
          : null;
      return { byId, order, selectedIds, activeInspectorId };
    });
  },
  patchTaskProgress: (patch) => {
    const existing = get().byId[patch.task_id];
    if (!existing) {
      return true;
    }
    const updated: TaskStatusDto = {
      ...existing,
      url: patch.url || existing.url,
      filename: patch.filename || existing.filename,
      output_path: patch.output_path || existing.output_path,
      downloaded_bytes: patch.downloaded_bytes,
      total_bytes: patch.total_bytes,
      speed_bps: patch.speed_bps,
      active_workers: patch.active_workers,
      total_splits: patch.total_splits,
      status: patch.status,
      is_live_recording: patch.is_live_recording,
      recorded_duration_secs: patch.recorded_duration_secs,
      segments: patch.segments,
    };
    set((prev) => ({
      byId: { ...prev.byId, [patch.task_id]: updated },
    }));
    return false;
  },
  patchTaskChecksum: (taskId, actual, status) => {
    const existing = get().byId[taskId];
    if (!existing) return;
    set((prev) => ({
      byId: {
        ...prev.byId,
        [taskId]: {
          ...existing,
          actual_checksum: actual,
          checksum_status: status,
        },
      },
    }));
  },
  patchTaskAddressRefresh: (taskId, awaiting) => {
    const existing = get().byId[taskId];
    if (!existing) return;
    set((prev) => ({
      byId: {
        ...prev.byId,
        [taskId]: {
          ...existing,
          awaiting_address_refresh: awaiting,
        },
      },
    }));
  },
  patchTaskFlags: (taskId, patch) => {
    const existing = get().byId[taskId];
    if (!existing) return;
    set((prev) => ({
      byId: {
        ...prev.byId,
        [taskId]: {
          ...existing,
          ...patch,
        },
      },
    }));
  },
  optimisticReorderQueueTasks: (queueId, orderedTaskIds) => {
    set((prev) => {
      const nextById = { ...prev.byId };
      orderedTaskIds.forEach((taskId, idx) => {
        const task = nextById[taskId];
        if (task && task.queue_id === queueId) {
          nextById[taskId] = { ...task, queue_order: idx + 1 };
        }
      });
      return { byId: nextById };
    });
  },
  selectOnly: (taskId) =>
    set({ selectedIds: [taskId], activeInspectorId: taskId }),
  toggleSelect: (taskId) =>
    set((prev) => {
      const exists = prev.selectedIds.includes(taskId);
      const next = exists
        ? prev.selectedIds.filter((id) => id !== taskId)
        : [...prev.selectedIds, taskId];
      return {
        selectedIds: next,
        activeInspectorId: next.length === 1 ? next[0] : prev.activeInspectorId,
      };
    }),
  selectRange: (targetId, visibleOrder) =>
    set((prev) => {
      const anchor = prev.selectedIds[prev.selectedIds.length - 1];
      if (!anchor) return { selectedIds: [targetId], activeInspectorId: targetId };
      const a = visibleOrder.indexOf(anchor);
      const b = visibleOrder.indexOf(targetId);
      if (a === -1 || b === -1) return { selectedIds: [targetId] };
      const [start, end] = a < b ? [a, b] : [b, a];
      const slice = visibleOrder.slice(start, end + 1);
      const merged = Array.from(new Set([...prev.selectedIds, ...slice]));
      return { selectedIds: merged };
    }),
  selectAll: (ids) => set({ selectedIds: [...ids] }),
  clearSelection: () => set({ selectedIds: [], activeInspectorId: null }),
  setActiveInspector: (taskId) => set({ activeInspectorId: taskId }),
  setStatusFilter: (statusFilter) =>
    set({ statusFilter, categoryFilter: null, queueFilter: null }),
  setCategoryFilter: (categoryFilter) =>
    set({ categoryFilter, statusFilter: 'all', queueFilter: null }),
  setQueueFilter: (queueFilter) =>
    set({ queueFilter, statusFilter: 'all', categoryFilter: null }),
  setSearchQuery: (searchQuery) => set({ searchQuery }),
  setSort: (key) =>
    set((prev) =>
      prev.sortBy === key
        ? { sortDir: prev.sortDir === 'asc' ? 'desc' : 'asc' }
        : { sortBy: key, sortDir: ASC_DEFAULT_KEYS.has(key) ? 'asc' : 'desc' },
    ),
  reset: () => set(initialState),
}));

export function matchesStatusFilter(status: string, filter: TaskStatusFilter): boolean {
  switch (filter) {
    case 'all':
      return true;
    case 'downloading':
      return isActiveTaskStatus(status);
    case 'queued':
      return isQueuedTaskStatus(status);
    case 'completed':
      return isCompletedTaskStatus(status);
    case 'paused_failed':
      return isPausedOrFailedTaskStatus(status);
  }
}

export interface TaskStatusCounts {
  all: number;
  downloading: number;
  queued: number;
  completed: number;
  paused_failed: number;
}

export function computeTaskStatusCounts(
  byId: Record<string, TaskStatusDto>,
  order: string[],
): TaskStatusCounts {
  const counts: TaskStatusCounts = {
    all: order.length,
    downloading: 0,
    queued: 0,
    completed: 0,
    paused_failed: 0,
  };
  for (const id of order) {
    const t = byId[id];
    if (!t) continue;
    if (isActiveTaskStatus(t.status)) counts.downloading += 1;
    else if (isQueuedTaskStatus(t.status)) counts.queued += 1;
    else if (isCompletedTaskStatus(t.status)) counts.completed += 1;
    else if (isPausedOrFailedTaskStatus(t.status)) counts.paused_failed += 1;
  }
  return counts;
}

function compareNullableStrings(a: string | null | undefined, b: string | null | undefined): number {
  return (a ?? '').localeCompare(b ?? '');
}

export function selectFilteredTaskIds(state: Pick<
  TasksState,
  | 'byId'
  | 'order'
  | 'statusFilter'
  | 'categoryFilter'
  | 'queueFilter'
  | 'searchQuery'
  | 'sortBy'
  | 'sortDir'
>): string[] {
  const q = state.searchQuery.trim().toLowerCase();
  const filtered: TaskStatusDto[] = [];

  for (const id of state.order) {
    const task = state.byId[id];
    if (!task) continue;
    if (!matchesStatusFilter(task.status, state.statusFilter)) continue;
    if (state.categoryFilter && task.category !== state.categoryFilter) continue;
    if (state.queueFilter && task.queue_id !== state.queueFilter) continue;
    if (q) {
      const haystack = `${task.filename}\n${task.url}\n${task.category}\n${task.output_path}\n${task.referer ?? ''}\n${task.description ?? ''}`.toLowerCase();
      if (!haystack.includes(q)) continue;
    }
    filtered.push(task);
  }

  const dir = state.sortDir === 'asc' ? 1 : -1;
  filtered.sort((a, b) => {
    let cmp = 0;
    switch (state.sortBy) {
      case 'filename':
        cmp = a.filename.localeCompare(b.filename);
        break;
      case 'category':
        cmp = a.category.localeCompare(b.category);
        break;
      case 'queue':
        cmp = a.queue_id.localeCompare(b.queue_id);
        break;
      case 'size':
        cmp = (a.total_bytes ?? a.downloaded_bytes) - (b.total_bytes ?? b.downloaded_bytes);
        break;
      case 'progress':
        cmp =
          computeTaskProgress(a.downloaded_bytes, a.total_bytes, a.status) -
          computeTaskProgress(b.downloaded_bytes, b.total_bytes, b.status);
        break;
      case 'speed':
        cmp = a.speed_bps - b.speed_bps;
        break;
      case 'eta': {
        const ea = computeEtaSeconds(a.downloaded_bytes, a.total_bytes, a.speed_bps);
        const eb = computeEtaSeconds(b.downloaded_bytes, b.total_bytes, b.speed_bps);
        cmp = ea === eb ? 0 : ea < eb ? -1 : 1;
        break;
      }
      case 'status':
        cmp = a.status.localeCompare(b.status);
        break;
      case 'last_attempt_at':
        cmp = (a.last_attempt_at ?? 0) - (b.last_attempt_at ?? 0);
        break;
      case 'save_path':
        cmp = a.output_path.localeCompare(b.output_path);
        break;
      case 'referer':
        cmp = compareNullableStrings(a.referer, b.referer);
        break;
      case 'description':
        cmp = compareNullableStrings(a.description, b.description);
        break;
      case 'created_at':
      default:
        cmp = a.created_at - b.created_at;
        break;
    }
    if (cmp !== 0) return cmp * dir;
    return a.task_id.localeCompare(b.task_id);
  });

  return filtered.map((t) => t.task_id);
}

export function computeAggregateProgress(
  byId: Record<string, TaskStatusDto>,
  order: string[],
): {
  activeCount: number;
  totalSpeedBps: number;
  overallProgress: number | null;
  hasError: boolean;
  hasPausedOnly: boolean;
} {
  let activeCount = 0;
  let totalSpeedBps = 0;
  let knownTotal = 0;
  let knownDownloaded = 0;
  let hasError = false;
  let hasPaused = false;

  for (const id of order) {
    const task = byId[id];
    if (!task) continue;
    if (isActiveTaskStatus(task.status)) {
      activeCount += 1;
      totalSpeedBps += task.speed_bps;
      if (task.total_bytes != null && task.total_bytes > 0) {
        knownTotal += task.total_bytes;
        knownDownloaded += Math.min(task.downloaded_bytes, task.total_bytes);
      }
    } else if (task.status.toLowerCase().startsWith('failed')) {
      hasError = true;
    } else if (task.status === 'paused' || task.status === 'quota_paused') {
      hasPaused = true;
    }
  }

  return {
    activeCount,
    totalSpeedBps,
    overallProgress: knownTotal > 0 ? knownDownloaded / knownTotal : null,
    hasError,
    hasPausedOnly: activeCount === 0 && hasPaused,
  };
}
