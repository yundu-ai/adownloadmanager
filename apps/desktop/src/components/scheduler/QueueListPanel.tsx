import { useMemo, useState } from 'react';
import {
  Clock,
  Gauge,
  ListOrdered,
  Play,
  Plus,
  RefreshCw,
  Square,
  Trash2,
} from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { useI18n } from '@/i18n';
import { sendIpcCommand } from '@/ipc/dispatch';
import { formatBytes, isActiveTaskStatus, isQueuedTaskStatus } from '@/lib/format';
import { cn } from '@/lib/utils';
import { useQueuesStore } from '@/stores/queues';
import { useTasksStore } from '@/stores/tasks';
import { useUiStore } from '@/stores/ui';
import { NewQueueForm } from './NewQueueForm';

export interface QueueListPanelProps {
  selectedQueueId: string | null;
  onSelectQueue: (queueId: string) => void;
}

interface QueueCounters {
  active: number;
  queued: number;
  total: number;
}

export function QueueListPanel({
  selectedQueueId,
  onSelectQueue,
}: QueueListPanelProps) {
  const { t } = useI18n();
  const s = t.scheduler;
  const [creating, setCreating] = useState(false);

  const queues = useQueuesStore((sStore) => sStore.queues);
  const quota = useQueuesStore((sStore) => sStore.quota);
  const schedulerTab = useUiStore((u) => u.schedulerTab);
  const setSchedulerTab = useUiStore((u) => u.setSchedulerTab);

  const tasksById = useTasksStore((state) => state.byId);
  const taskOrder = useTasksStore((state) => state.order);

  const countersByQueue = useMemo(() => {
    const map: Record<string, QueueCounters> = {};
    for (const id of taskOrder) {
      const task = tasksById[id];
      if (!task) continue;
      const entry = (map[task.queue_id] ??= { active: 0, queued: 0, total: 0 });
      entry.total += 1;
      if (isActiveTaskStatus(task.status)) entry.active += 1;
      else if (isQueuedTaskStatus(task.status)) entry.queued += 1;
    }
    return map;
  }, [taskOrder, tasksById]);

  const quotaPct = useMemo(() => {
    if (!quota.enabled || quota.limit_bytes <= 0) return 0;
    return Math.min(100, Math.round((quota.used_bytes / quota.limit_bytes) * 100));
  }, [quota.enabled, quota.limit_bytes, quota.used_bytes]);

  return (
    <aside
      data-testid="queue-list-panel"
      className="flex h-full w-[280px] shrink-0 flex-col border-r border-[var(--border-subtle)] bg-[var(--bg-canvas)]"
    >
      {/* Header */}
      <div className="flex h-12 shrink-0 items-center justify-between border-b border-[var(--border-subtle)] px-3.5">
        <div className="flex items-center gap-2">
          <h2 className="text-[13px] font-semibold text-[var(--fg-primary)]">
            {s.queuesHeading}
          </h2>
          <span className="num rounded-full bg-[var(--bg-muted)] px-1.5 py-0.5 text-[10.5px] text-[var(--fg-secondary)]">
            {queues.length}
          </span>
        </div>
        <Button
          variant="primary"
          size="xs"
          data-testid="new-queue-btn"
          onClick={() => setCreating((open) => !open)}
        >
          <Plus className="h-3.5 w-3.5" />
          <span>{s.newQueue}</span>
        </Button>
      </div>

      {creating && <NewQueueForm onClose={() => setCreating(false)} />}

      {/* Queue items */}
      <div className="min-h-0 flex-1 space-y-1 overflow-y-auto p-2">
        {queues.map((q) => {
          const isSync = q.queue_type === 'sync';
          const isMain = q.queue_id === 'main';
          const isSelected = selectedQueueId === q.queue_id;
          const hasSchedule =
            q.schedule.start_enabled ||
            q.schedule.stop_enabled ||
            q.schedule.start_on_startup;
          const counts = countersByQueue[q.queue_id] ?? {
            active: 0,
            queued: 0,
            total: 0,
          };

          return (
            <div
              key={q.queue_id}
              data-testid={`queue-item-${q.queue_id}`}
              role="button"
              tabIndex={0}
              onClick={() => {
                onSelectQueue(q.queue_id);
                if (schedulerTab === 'quota') {
                  setSchedulerTab('schedule');
                }
              }}
              onKeyDown={(e) => {
                if (e.key === 'Enter' || e.key === ' ') {
                  e.preventDefault();
                  onSelectQueue(q.queue_id);
                  if (schedulerTab === 'quota') {
                    setSchedulerTab('schedule');
                  }
                }
              }}
              className={cn(
                'group rounded-[var(--radius-panel)] border px-2.5 py-2.5 transition-colors cursor-pointer',
                isSelected && schedulerTab !== 'quota'
                  ? 'border-[var(--accent-brand)] bg-[var(--bg-surface)] shadow-xs'
                  : 'border-transparent bg-transparent hover:border-[var(--border-subtle)] hover:bg-[var(--bg-surface)]/75',
              )}
            >
              <div className="flex items-start justify-between gap-2">
                <div className="flex min-w-0 items-center gap-2">
                  <div
                    className={cn(
                      'flex h-7 w-7 shrink-0 items-center justify-center rounded-[7px]',
                      isSync
                        ? 'bg-emerald-500/12 text-[var(--status-success)]'
                        : 'bg-[var(--bg-muted)] text-[var(--fg-secondary)]',
                    )}
                  >
                    {isSync ? (
                      <RefreshCw className="h-3.5 w-3.5" />
                    ) : (
                      <ListOrdered className="h-3.5 w-3.5" />
                    )}
                  </div>
                  <div className="min-w-0">
                    <div className="flex items-center gap-1.5">
                      <span className="truncate text-[12.5px] font-semibold text-[var(--fg-primary)]">
                        {q.name}
                      </span>
                      {hasSchedule && (
                        <span
                          title={
                            q.schedule.start_enabled && q.schedule.start_time
                              ? `${s.startTimeLabel} ${q.schedule.start_time}`
                              : t.nav.scheduledTooltip
                          }
                          className="inline-flex shrink-0 items-center gap-0.5 rounded bg-[var(--accent-soft)] px-1 py-0.5 text-[10px] text-[var(--accent-brand)]"
                        >
                          <Clock className="h-2.5 w-2.5" />
                          {q.schedule.start_enabled && q.schedule.start_time ? (
                            <span className="num">{q.schedule.start_time}</span>
                          ) : null}
                        </span>
                      )}
                    </div>
                    <div className="mt-0.5 flex items-center gap-1.5">
                      <Badge
                        variant={isSync ? 'success' : 'neutral'}
                        className="px-1.5 py-0 text-[10px]"
                      >
                        {isSync ? s.typeSync : s.typeDownload}
                      </Badge>
                      <span className="inline-flex items-center gap-1 text-[11px] text-[var(--fg-muted)]">
                        <span
                          className={cn(
                            'h-1.5 w-1.5 rounded-full',
                            q.running ? 'bg-emerald-500' : 'bg-[var(--fg-muted)]/50',
                          )}
                        />
                        {q.running ? s.running : s.idle}
                      </span>
                    </div>
                  </div>
                </div>
              </div>

              {/* Bottom row: live task counters + quick actions */}
              <div className="mt-2 flex items-center justify-between border-t border-[var(--border-subtle)]/70 pt-1.5 text-[11px] text-[var(--fg-muted)]">
                <span className="num">
                  {counts.active} {s.activeUnit} / {counts.queued} {s.queuedUnit}
                  {counts.total > 0 ? ` (${counts.total})` : ''}
                </span>
                <div
                  className="flex items-center gap-0.5"
                  onClick={(e) => e.stopPropagation()}
                >
                  {isSync && (
                    <button
                      type="button"
                      title={s.syncNow}
                      aria-label={`${s.syncNow} ${q.name}`}
                      onClick={() =>
                        sendIpcCommand({
                          type: 'trigger_sync_queue',
                          queue_id: q.queue_id,
                        })
                      }
                      className="flex h-6 w-6 items-center justify-center rounded hover:bg-[var(--bg-muted)] hover:text-[var(--status-success)] cursor-pointer"
                    >
                      <RefreshCw className="h-3 w-3" />
                    </button>
                  )}
                  <button
                    type="button"
                    title={q.running ? s.stopQueue : s.startQueue}
                    aria-label={`${q.running ? s.stopQueue : s.startQueue} ${q.name}`}
                    onClick={() =>
                      sendIpcCommand({
                        type: q.running ? 'stop_queue' : 'start_queue',
                        queue_id: q.queue_id,
                      })
                    }
                    className="flex h-6 w-6 items-center justify-center rounded hover:bg-[var(--bg-muted)] hover:text-[var(--accent-brand)] cursor-pointer"
                  >
                    {q.running ? (
                      <Square className="h-3 w-3 fill-current" />
                    ) : (
                      <Play className="h-3 w-3 fill-current" />
                    )}
                  </button>
                  {!isMain && (
                    <button
                      type="button"
                      title={s.deleteQueue}
                      aria-label={`${s.deleteQueue} ${q.name}`}
                      onClick={() =>
                        sendIpcCommand({
                          type: 'delete_queue',
                          queue_id: q.queue_id,
                        })
                      }
                      className="flex h-6 w-6 items-center justify-center rounded hover:bg-red-500/10 hover:text-[var(--status-danger)] cursor-pointer"
                    >
                      <Trash2 className="h-3 w-3" />
                    </button>
                  )}
                </div>
              </div>
            </div>
          );
        })}
      </div>

      {/* Bottom Quota Quick-Jump Footer */}
      <div className="shrink-0 border-t border-[var(--border-subtle)] p-2.5">
        <button
          type="button"
          onClick={() => setSchedulerTab('quota')}
          className={cn(
            'w-full rounded-[var(--radius-control)] border px-2.5 py-2 text-left transition-colors cursor-pointer',
            schedulerTab === 'quota'
              ? 'border-[var(--accent-brand)] bg-[var(--accent-soft)]'
              : 'border-[var(--border-subtle)] bg-[var(--bg-surface)] hover:bg-[var(--bg-hover)]',
          )}
        >
          <div className="flex items-center justify-between text-[11.5px] font-medium">
            <span className="flex items-center gap-1.5 text-[var(--fg-primary)]">
              <Gauge className="h-3.5 w-3.5 text-[var(--accent-brand)]" />
              {t.quota.title}
            </span>
            <span className="num text-[11px] text-[var(--fg-secondary)]">
              {quota.enabled ? `${quotaPct}%` : t.quota.disabled}
            </span>
          </div>
          {quota.enabled && (
            <div className="mt-1.5 flex items-center justify-between text-[10.5px] text-[var(--fg-muted)]">
              <span className="num">
                {formatBytes(quota.used_bytes)} / {formatBytes(quota.limit_bytes)}
              </span>
              {quota.quota_paused_task_ids.length > 0 && (
                <span className="font-medium text-[var(--status-warning)]">
                  {quota.quota_paused_task_ids.length} {t.quota.pausedPill}
                </span>
              )}
            </div>
          )}
        </button>
      </div>
    </aside>
  );
}
