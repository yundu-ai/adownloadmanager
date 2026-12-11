import { useState } from 'react';
import { Clock, ListOrdered, Play, RefreshCw, Square } from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { useI18n } from '@/i18n';
import { sendIpcCommand } from '@/ipc/dispatch';
import type { QueueDto } from '@/ipc/types';
import { isCompletedTaskStatus } from '@/lib/format';
import {
  clearActiveDraggedTaskIds,
  hasTaskDragPayload,
  peekActiveDraggedTaskIds,
  readTaskDragPayload,
} from '@/lib/taskDrag';
import { cn } from '@/lib/utils';
import { useQueuesStore } from '@/stores/queues';
import { useTasksStore } from '@/stores/tasks';
import { useUiStore } from '@/stores/ui';

export function QueueNavList() {
  const { t } = useI18n();
  const s = t.scheduler;
  const [dragOverId, setDragOverId] = useState<string | null>(null);
  const [dragBlockedId, setDragBlockedId] = useState<string | null>(null);

  const activeView = useUiStore((u) => u.activeView);
  const setActiveView = useUiStore((u) => u.setActiveView);
  const setActionBanner = useUiStore((u) => u.setActionBanner);
  const queueFilter = useTasksStore((st) => st.queueFilter);
  const setQueueFilter = useTasksStore((st) => st.setQueueFilter);
  const patchTaskFlags = useTasksStore((st) => st.patchTaskFlags);
  const queues = useQueuesStore((q) => q.queues);

  if (queues.length === 0) return null;

  const isDragBlockedForQueue = (q: QueueDto): boolean => {
    if (q.queue_type !== 'download') return false;
    const ids = peekActiveDraggedTaskIds();
    if (ids.length === 0) return false;
    const byId = useTasksStore.getState().byId;
    return ids.every((id) => {
      const task = byId[id];
      return task ? isCompletedTaskStatus(task.status) : false;
    });
  };

  const handleDropOnQueue = (e: React.DragEvent, q: QueueDto) => {
    e.preventDefault();
    setDragOverId(null);
    setDragBlockedId(null);

    const draggedIds = readTaskDragPayload(e.dataTransfer);
    clearActiveDraggedTaskIds();
    if (draggedIds.length === 0) return;

    const byId = useTasksStore.getState().byId;
    const tasks = draggedIds
      .map((id) => byId[id])
      .filter((item): item is NonNullable<typeof item> => Boolean(item));
    if (tasks.length === 0) return;

    if (q.queue_type === 'download') {
      const completed = tasks.filter((task) => isCompletedTaskStatus(task.status));
      const unfinished = tasks.filter((task) => !isCompletedTaskStatus(task.status));

      for (const task of unfinished) {
        sendIpcCommand({
          type: 'move_task',
          task_id: task.task_id,
          queue_id: q.queue_id,
        });
        patchTaskFlags(task.task_id, { queue_id: q.queue_id });
      }

      if (completed.length > 0 && unfinished.length === 0) {
        setActionBanner(s.dndBlockedCompleted, 'warning');
      } else if (completed.length > 0) {
        setActionBanner(s.dndPartialMoved, 'warning');
      } else if (unfinished.length > 0) {
        setActionBanner(
          `${unfinished.length > 1 ? s.dndMovedMulti : s.dndMovedSingle} ${q.name}`,
          'success',
        );
      }
      return;
    }

    // Sync Queue accepts both completed and unfinished tasks.
    for (const task of tasks) {
      sendIpcCommand({
        type: 'move_task',
        task_id: task.task_id,
        queue_id: q.queue_id,
      });
      patchTaskFlags(task.task_id, { queue_id: q.queue_id });
    }
    setActionBanner(
      `${tasks.length > 1 ? s.dndMovedMulti : s.dndMovedSingle} ${q.name}`,
      'success',
    );
  };

  return (
    <div className="rail-label">
      <div className="mb-1 px-2 text-[11.5px] font-medium text-[var(--fg-muted)]">
        {t.nav.queuesSection}
      </div>
      <div className="space-y-0.5">
        {queues.map((q) => {
          const isSync = q.queue_type === 'sync';
          const hasSchedule =
            q.schedule.start_enabled ||
            q.schedule.stop_enabled ||
            q.schedule.start_on_startup;
          const active = activeView === 'tasks' && queueFilter === q.queue_id;
          const isOver = dragOverId === q.queue_id;
          const isBlocked = dragBlockedId === q.queue_id;

          return (
            <div
              key={q.queue_id}
              data-testid={`sidebar-queue-${q.queue_id}`}
              data-drag-over={String(isOver)}
              onDragOver={(e) => {
                if (!hasTaskDragPayload(e.dataTransfer)) return;
                e.preventDefault();
                const blocked = isDragBlockedForQueue(q);
                e.dataTransfer.dropEffect = blocked ? 'none' : 'move';
                if (dragOverId !== q.queue_id) setDragOverId(q.queue_id);
                setDragBlockedId(blocked ? q.queue_id : null);
              }}
              onDragLeave={(e) => {
                if (!e.currentTarget.contains(e.relatedTarget as Node | null)) {
                  if (dragOverId === q.queue_id) setDragOverId(null);
                  if (dragBlockedId === q.queue_id) setDragBlockedId(null);
                }
              }}
              onDrop={(e) => handleDropOnQueue(e, q)}
              className={cn(
                'group flex items-center gap-1.5 rounded-[var(--radius-control)] border px-2 py-1 text-[12.5px] transition-colors',
                isOver && isBlocked
                  ? 'border-[var(--status-warning)] bg-amber-500/12 text-[var(--status-warning)]'
                  : isOver
                    ? 'border-[var(--accent-brand)] bg-[var(--accent-soft)] text-[var(--accent-brand)]'
                    : active
                      ? 'border-transparent bg-[var(--accent-soft)] text-[var(--accent-brand)]'
                      : 'border-transparent text-[var(--fg-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--fg-primary)]',
              )}
            >
              <button
                type="button"
                onClick={() => {
                  setActiveView('tasks');
                  setQueueFilter(q.queue_id);
                }}
                className="flex min-w-0 flex-1 items-center gap-2 text-left cursor-pointer"
              >
                {isSync ? (
                  <RefreshCw className="h-3.5 w-3.5 shrink-0 text-emerald-500" />
                ) : (
                  <ListOrdered className="h-3.5 w-3.5 shrink-0 opacity-80" />
                )}
                <span className="truncate">{q.name}</span>
                <Badge
                  variant={isSync ? 'success' : 'neutral'}
                  className="px-1.5 py-0 text-[10px]"
                >
                  {isSync ? t.nav.syncQueueBadge : t.nav.downloadQueueBadge}
                </Badge>
                {hasSchedule && (
                  <span title={t.nav.scheduledTooltip}>
                    <Clock className="h-3 w-3 shrink-0 text-[var(--fg-muted)]" />
                  </span>
                )}
              </button>
              <button
                type="button"
                title={q.running ? t.nav.stopQueue : t.nav.startQueue}
                aria-label={`${q.running ? t.nav.stopQueue : t.nav.startQueue} ${q.name}`}
                onClick={() =>
                  sendIpcCommand({
                    type: q.running ? 'stop_queue' : 'start_queue',
                    queue_id: q.queue_id,
                  })
                }
                className="flex h-5 w-5 shrink-0 items-center justify-center rounded hover:bg-[var(--bg-muted)] cursor-pointer"
              >
                {q.running ? (
                  <Square className="h-2.5 w-2.5 fill-current text-[var(--accent-brand)]" />
                ) : (
                  <Play className="h-2.5 w-2.5 fill-current text-[var(--fg-muted)]" />
                )}
              </button>
            </div>
          );
        })}
      </div>
    </div>
  );
}
