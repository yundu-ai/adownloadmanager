import { useMemo, useState } from 'react';
import {
  ArrowDown,
  ArrowUp,
  GripVertical,
  Info,
  ListOrdered,
} from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { translateTaskStatus, useI18n } from '@/i18n';
import { sendIpcCommand } from '@/ipc/dispatch';
import type { QueueDto, TaskStatusDto } from '@/ipc/types';
import {
  computeTaskProgress,
  formatBytes,
  formatLocalTimestamp,
  isCompletedTaskStatus,
} from '@/lib/format';
import { cn } from '@/lib/utils';
import { useQueuesStore } from '@/stores/queues';
import { useTasksStore } from '@/stores/tasks';

export interface FilesTabProps {
  queue: QueueDto;
}

const QUEUE_REORDER_MIME = 'application/x-adm-queue-task-id';

function reorderIds(ids: string[], fromId: string, toId: string): string[] {
  const fromIdx = ids.indexOf(fromId);
  const toIdx = ids.indexOf(toId);
  if (fromIdx === -1 || toIdx === -1 || fromIdx === toIdx) return ids;
  const next = [...ids];
  const [moved] = next.splice(fromIdx, 1);
  next.splice(toIdx, 0, moved);
  return next;
}

export function FilesTab({ queue }: FilesTabProps) {
  const { t } = useI18n();
  const s = t.scheduler;
  const isSync = queue.queue_type === 'sync';

  const [draggedId, setDraggedId] = useState<string | null>(null);
  const [dropTargetId, setDropTargetId] = useState<string | null>(null);

  const queues = useQueuesStore((state) => state.queues);
  const optimisticReorderQueueTasks = useTasksStore(
    (state) => state.optimisticReorderQueueTasks,
  );
  const patchTaskFlags = useTasksStore((state) => state.patchTaskFlags);

  const tasksById = useTasksStore((state) => state.byId);
  const taskOrder = useTasksStore((state) => state.order);

  const tasks = useMemo(() => {
    const list: TaskStatusDto[] = [];
    for (const id of taskOrder) {
      const item = tasksById[id];
      if (item && item.queue_id === queue.queue_id) {
        list.push(item);
      }
    }
    list.sort((a, b) => {
      if (a.queue_order !== b.queue_order) return a.queue_order - b.queue_order;
      if (a.created_at !== b.created_at) return a.created_at - b.created_at;
      return a.task_id.localeCompare(b.task_id);
    });
    return list;
  }, [queue.queue_id, taskOrder, tasksById]);

  const otherQueues = useMemo(
    () => queues.filter((q) => q.queue_id !== queue.queue_id),
    [queues, queue.queue_id],
  );

  const orderedIds = useMemo(() => tasks.map((task) => task.task_id), [tasks]);

  const commitOrder = (nextIds: string[]) => {
    optimisticReorderQueueTasks(queue.queue_id, nextIds);
    sendIpcCommand({
      type: 'reorder_queue_tasks',
      queue_id: queue.queue_id,
      task_ids: nextIds,
    });
  };

  const handleMoveDelta = (taskId: string, delta: -1 | 1) => {
    const idx = orderedIds.indexOf(taskId);
    const targetIdx = idx + delta;
    if (idx === -1 || targetIdx < 0 || targetIdx >= orderedIds.length) return;
    const next = [...orderedIds];
    [next[idx], next[targetIdx]] = [next[targetIdx], next[idx]];
    commitOrder(next);
  };

  const handleMoveToQueue = (task: TaskStatusDto, targetQueueId: string) => {
    if (!targetQueueId || targetQueueId === queue.queue_id) return;
    const targetQueue = queues.find((q) => q.queue_id === targetQueueId);
    if (!targetQueue) return;
    if (isCompletedTaskStatus(task.status) && targetQueue.queue_type === 'download') {
      return;
    }
    sendIpcCommand({
      type: 'move_task',
      task_id: task.task_id,
      queue_id: targetQueueId,
    });
    patchTaskFlags(task.task_id, { queue_id: targetQueueId });
  };

  const handleToggleForceSync = (task: TaskStatusDto, next: boolean) => {
    sendIpcCommand({
      type: 'update_task_properties',
      task_id: task.task_id,
      force_sync_without_validator: next,
    });
    patchTaskFlags(task.task_id, { force_sync_without_validator: next });
  };

  if (tasks.length === 0) {
    return (
      <div className="flex h-full flex-col items-center justify-center px-6 text-center">
        <div className="mb-3 flex h-10 w-10 items-center justify-center rounded-full border border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--fg-muted)]">
          <ListOrdered className="h-4.5 w-4.5" />
        </div>
        <div className="text-[13.5px] font-semibold text-[var(--fg-primary)]">
          {s.filesEmptyTitle}
        </div>
        <p className="mt-1 max-w-sm text-[12px] text-[var(--fg-muted)]">
          {s.filesEmptyHint}
        </p>
      </div>
    );
  }

  const anyCompleted = tasks.some((item) => isCompletedTaskStatus(item.status));

  return (
    <div className="h-full overflow-y-auto px-6 py-4">
      <div className="max-w-4xl space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2 text-[12px] text-[var(--fg-secondary)]">
          <span>{s.filesReorderHint}</span>
          {anyCompleted && (
            <span className="inline-flex items-center gap-1 text-[11.5px] text-[var(--status-warning)]">
              <Info className="h-3.5 w-3.5 shrink-0" />
              {s.completedSyncOnlyHint}
            </span>
          )}
        </div>

        <div className="divide-y divide-[var(--border-subtle)] rounded-[var(--radius-panel)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)]">
          {tasks.map((task, idx) => {
            const completed = isCompletedTaskStatus(task.status);
            const pct = computeTaskProgress(
              task.downloaded_bytes,
              task.total_bytes,
              task.status,
            );
            const isDropTarget = dropTargetId === task.task_id && draggedId !== task.task_id;

            return (
              <div
                key={task.task_id}
                data-testid={`queue-file-row-${task.task_id}`}
                draggable
                onDragStart={(e) => {
                  setDraggedId(task.task_id);
                  e.dataTransfer.effectAllowed = 'move';
                  e.dataTransfer.setData(QUEUE_REORDER_MIME, task.task_id);
                  e.dataTransfer.setData('text/plain', task.task_id);
                }}
                onDragOver={(e) => {
                  e.preventDefault();
                  if (dropTargetId !== task.task_id) {
                    setDropTargetId(task.task_id);
                  }
                }}
                onDragLeave={() => {
                  if (dropTargetId === task.task_id) setDropTargetId(null);
                }}
                onDrop={(e) => {
                  e.preventDefault();
                  const fromId =
                    e.dataTransfer.getData(QUEUE_REORDER_MIME) ||
                    e.dataTransfer.getData('text/plain') ||
                    draggedId;
                  if (fromId && fromId !== task.task_id) {
                    commitOrder(reorderIds(orderedIds, fromId, task.task_id));
                  }
                  setDraggedId(null);
                  setDropTargetId(null);
                }}
                onDragEnd={() => {
                  setDraggedId(null);
                  setDropTargetId(null);
                }}
                className={cn(
                  'px-3.5 py-2.5 transition-colors',
                  isDropTarget && 'bg-[var(--accent-soft)] ring-1 ring-inset ring-[var(--accent-brand)]',
                  draggedId === task.task_id && 'opacity-60',
                )}
              >
                <div className="flex flex-wrap items-center gap-2.5">
                  <GripVertical
                    className="h-4 w-4 shrink-0 cursor-grab text-[var(--fg-muted)]"
                    aria-hidden="true"
                  />
                  <span className="num w-6 shrink-0 text-[11.5px] text-[var(--fg-muted)]">
                    #{idx + 1}
                  </span>

                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-2">
                      <span
                        className="truncate text-[12.5px] font-medium text-[var(--fg-primary)]"
                        title={task.filename}
                      >
                        {task.filename}
                      </span>
                      <Badge variant={completed ? 'success' : 'neutral'}>
                        {translateTaskStatus(task.status, t)}
                      </Badge>
                    </div>
                    <div className="num mt-0.5 text-[11px] text-[var(--fg-muted)]">
                      {formatBytes(task.downloaded_bytes)}
                      {task.total_bytes != null
                        ? ` / ${formatBytes(task.total_bytes)} (${pct.toFixed(0)}%)`
                        : ''}
                    </div>
                  </div>

                  {/* Move to another queue */}
                  {otherQueues.length > 0 && (
                    <select
                      data-testid={`queue-file-move-${task.task_id}`}
                      aria-label={`${s.moveToQueueLabel} ${task.filename}`}
                      value=""
                      onChange={(e) => handleMoveToQueue(task, e.target.value)}
                      className="h-7 max-w-44 rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 text-[11.5px] text-[var(--fg-secondary)] focus:border-[var(--accent-brand)] focus:outline-none"
                    >
                      <option value="" disabled>
                        {s.stayInQueue}
                      </option>
                      {otherQueues.map((q) => {
                        const blocked = completed && q.queue_type === 'download';
                        return (
                          <option
                            key={q.queue_id}
                            value={q.queue_id}
                            disabled={blocked}
                          >
                            {q.name} ({q.queue_type === 'sync' ? t.nav.syncQueueBadge : t.nav.downloadQueueBadge})
                          </option>
                        );
                      })}
                    </select>
                  )}

                  {/* Accessible Up / Down order controls */}
                  <div className="flex items-center gap-0.5">
                    <button
                      type="button"
                      data-testid={`queue-file-up-${task.task_id}`}
                      aria-label={`${s.moveUp} ${task.filename}`}
                      title={s.moveUp}
                      disabled={idx === 0}
                      onClick={() => handleMoveDelta(task.task_id, -1)}
                      className="flex h-7 w-7 items-center justify-center rounded border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--fg-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--fg-primary)] disabled:opacity-35 disabled:pointer-events-none cursor-pointer"
                    >
                      <ArrowUp className="h-3.5 w-3.5" />
                    </button>
                    <button
                      type="button"
                      data-testid={`queue-file-down-${task.task_id}`}
                      aria-label={`${s.moveDown} ${task.filename}`}
                      title={s.moveDown}
                      disabled={idx === tasks.length - 1}
                      onClick={() => handleMoveDelta(task.task_id, 1)}
                      className="flex h-7 w-7 items-center justify-center rounded border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--fg-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--fg-primary)] disabled:opacity-35 disabled:pointer-events-none cursor-pointer"
                    >
                      <ArrowDown className="h-3.5 w-3.5" />
                    </button>
                  </div>
                </div>

                {/* Sync Queue per-task metadata + Force Sync toggle */}
                {isSync && (
                  <div className="mt-2 ml-12 flex flex-wrap items-center justify-between gap-3 border-t border-[var(--border-subtle)]/70 pt-2 text-[11.5px]">
                    <div className="flex flex-wrap items-center gap-4 text-[var(--fg-muted)]">
                      <span>
                        {s.lastAttemptCol}:{' '}
                        <span className="num text-[var(--fg-secondary)]">
                          {formatLocalTimestamp(task.last_attempt_at)}
                        </span>
                      </span>
                      <span>
                        {s.serverLastModifiedCol}:{' '}
                        <span className="num text-[var(--fg-secondary)]">
                          {task.server_last_modified || '—'}
                        </span>
                      </span>
                    </div>

                    <label className="flex items-center gap-1.5 text-[var(--fg-primary)] cursor-pointer">
                      <input
                        type="checkbox"
                        data-testid={`queue-file-force-sync-${task.task_id}`}
                        checked={task.force_sync_without_validator}
                        onChange={(e) => handleToggleForceSync(task, e.target.checked)}
                        className="h-3.5 w-3.5 rounded accent-emerald-600"
                      />
                      <span>{s.forceSyncWithoutValidator}</span>
                    </label>
                  </div>
                )}
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
}
