import { useEffect, useMemo, useRef } from 'react';
import { useGSAP } from '@gsap/react';
import gsap from 'gsap';
import {
  CalendarClock,
  Gauge,
  ListOrdered,
  Play,
  RefreshCw,
  Square,
  Trash2,
} from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { useI18n } from '@/i18n';
import { sendIpcCommand } from '@/ipc/dispatch';
import { cn } from '@/lib/utils';
import { useQueuesStore } from '@/stores/queues';
import { useTasksStore } from '@/stores/tasks';
import { shouldReduceMotion, useUiStore, type SchedulerTab } from '@/stores/ui';
import { FilesTab } from './FilesTab';
import { QueueListPanel } from './QueueListPanel';
import { QuotaPanel } from './QuotaPanel';
import { ScheduleTab } from './ScheduleTab';

gsap.registerPlugin(useGSAP);

export function SchedulerWorkbench() {
  const { t } = useI18n();
  const s = t.scheduler;
  const panelRef = useRef<HTMLDivElement>(null);

  const queues = useQueuesStore((state) => state.queues);
  const quotaPausedCount = useQueuesStore(
    (state) => state.quota.quota_paused_task_ids.length,
  );
  const tasksById = useTasksStore((state) => state.byId);
  const taskOrder = useTasksStore((state) => state.order);

  const schedulerTab = useUiStore((u) => u.schedulerTab);
  const setSchedulerTab = useUiStore((u) => u.setSchedulerTab);
  const selectedQueueId = useUiStore((u) => u.selectedSchedulerQueueId);
  const setSelectedQueueId = useUiStore((u) => u.setSelectedSchedulerQueueId);
  const reducedMotion = useUiStore((u) => u.reducedMotion);

  // Ensure a valid queue is always selected when queues exist.
  const activeQueue = useMemo(() => {
    if (queues.length === 0) return null;
    if (selectedQueueId) {
      const found = queues.find((q) => q.queue_id === selectedQueueId);
      if (found) return found;
    }
    return queues.find((q) => q.queue_id === 'main') ?? queues[0];
  }, [queues, selectedQueueId]);

  useEffect(() => {
    if (activeQueue && activeQueue.queue_id !== selectedQueueId) {
      setSelectedQueueId(activeQueue.queue_id);
    }
  }, [activeQueue, selectedQueueId, setSelectedQueueId]);

  const activeQueueTaskCount = useMemo(() => {
    if (!activeQueue) return 0;
    let count = 0;
    for (const id of taskOrder) {
      if (tasksById[id]?.queue_id === activeQueue.queue_id) count += 1;
    }
    return count;
  }, [activeQueue, taskOrder, tasksById]);

  useGSAP(
    () => {
      if (!panelRef.current || shouldReduceMotion(reducedMotion)) return;
      gsap.fromTo(
        panelRef.current,
        { opacity: 0.78, y: 4 },
        { opacity: 1, y: 0, duration: 0.14, ease: 'power1.out', clearProps: 'transform,opacity' },
      );
    },
    {
      scope: panelRef,
      dependencies: [schedulerTab, activeQueue?.queue_id, reducedMotion],
    },
  );

  const tabs: Array<{ id: SchedulerTab; label: string; count?: number; warn?: boolean }> = [
    { id: 'schedule', label: s.tabSchedule },
    { id: 'files', label: s.tabFiles, count: activeQueueTaskCount },
    {
      id: 'quota',
      label: s.tabQuota,
      count: quotaPausedCount > 0 ? quotaPausedCount : undefined,
      warn: quotaPausedCount > 0,
    },
  ];

  const isMain = activeQueue?.queue_id === 'main';
  const isSync = activeQueue?.queue_type === 'sync';

  return (
    <div
      data-testid="scheduler-workbench"
      className="flex h-full min-h-0 min-w-0 overflow-hidden bg-[var(--bg-surface)]"
    >
      <QueueListPanel
        selectedQueueId={activeQueue?.queue_id ?? null}
        onSelectQueue={setSelectedQueueId}
      />

      <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
        {/* Right Pane Header */}
        <header className="flex shrink-0 flex-wrap items-center justify-between gap-3 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-6 py-3">
          {schedulerTab === 'quota' || !activeQueue ? (
            <div className="flex items-center gap-2.5">
              <Gauge className="h-4.5 w-4.5 text-[var(--accent-brand)]" />
              <h1 className="text-[15px] font-semibold text-[var(--fg-primary)]">
                {s.quotaHeading}
              </h1>
            </div>
          ) : (
            <div className="flex min-w-0 items-center gap-2.5">
              {isSync ? (
                <RefreshCw className="h-4.5 w-4.5 shrink-0 text-[var(--status-success)]" />
              ) : (
                <CalendarClock className="h-4.5 w-4.5 shrink-0 text-[var(--accent-brand)]" />
              )}
              <h1 className="truncate text-[15px] font-semibold text-[var(--fg-primary)]">
                {activeQueue.name}
              </h1>
              <Badge variant={isSync ? 'success' : 'neutral'}>
                {isSync ? s.typeSync : s.typeDownload}
              </Badge>
              <span className="inline-flex items-center gap-1 text-[11.5px] text-[var(--fg-secondary)]">
                <span
                  className={cn(
                    'h-2 w-2 rounded-full',
                    activeQueue.running ? 'bg-emerald-500' : 'bg-[var(--fg-muted)]/50',
                  )}
                />
                {activeQueue.running ? s.running : s.idle}
              </span>
            </div>
          )}

          {activeQueue && schedulerTab !== 'quota' && (
            <div className="flex items-center gap-1.5">
              {isSync && (
                <Button
                  variant="outline"
                  size="xs"
                  onClick={() =>
                    sendIpcCommand({
                      type: 'trigger_sync_queue',
                      queue_id: activeQueue.queue_id,
                    })
                  }
                >
                  <RefreshCw className="h-3 w-3 text-[var(--status-success)]" />
                  <span>{s.syncNow}</span>
                </Button>
              )}
              <Button
                variant={activeQueue.running ? 'secondary' : 'primary'}
                size="xs"
                onClick={() =>
                  sendIpcCommand({
                    type: activeQueue.running ? 'stop_queue' : 'start_queue',
                    queue_id: activeQueue.queue_id,
                  })
                }
              >
                {activeQueue.running ? (
                  <Square className="h-3 w-3 fill-current" />
                ) : (
                  <Play className="h-3 w-3 fill-current" />
                )}
                <span>{activeQueue.running ? s.stopQueue : s.startQueue}</span>
              </Button>
              <Button
                variant="outline"
                size="xs"
                data-testid="queue-delete-btn"
                disabled={isMain}
                title={isMain ? s.mainProtectedHint : s.deleteQueue}
                onClick={() =>
                  sendIpcCommand({
                    type: 'delete_queue',
                    queue_id: activeQueue.queue_id,
                  })
                }
                className="hover:border-[var(--status-danger)] hover:text-[var(--status-danger)]"
              >
                <Trash2 className="h-3 w-3" />
                <span>{s.deleteQueue}</span>
              </Button>
            </div>
          )}
        </header>

        {/* Sub-Navigation Tabs */}
        <div
          role="tablist"
          className="flex shrink-0 items-center gap-1 border-b border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-6 pt-1.5"
        >
          {tabs.map((tab) => {
            const active = schedulerTab === tab.id;
            return (
              <button
                key={tab.id}
                type="button"
                role="tab"
                aria-selected={active}
                data-testid={`scheduler-tab-${tab.id}`}
                onClick={() => setSchedulerTab(tab.id)}
                className={cn(
                  'relative -mb-px inline-flex items-center gap-1.5 border-b-2 px-3 py-2 text-[12.5px] font-medium transition-colors cursor-pointer',
                  active
                    ? 'border-[var(--accent-brand)] text-[var(--accent-brand)]'
                    : 'border-transparent text-[var(--fg-secondary)] hover:text-[var(--fg-primary)]',
                )}
              >
                <span>{tab.label}</span>
                {tab.count !== undefined && (
                  <span
                    className={cn(
                      'num rounded-full px-1.5 py-0 text-[10.5px]',
                      tab.warn
                        ? 'bg-amber-500/15 text-[var(--status-warning)]'
                        : 'bg-[var(--bg-muted)] text-[var(--fg-secondary)]',
                    )}
                  >
                    {tab.count}
                  </span>
                )}
              </button>
            );
          })}
        </div>

        {/* Active Tab Body */}
        <div ref={panelRef} className="min-h-0 flex-1 overflow-hidden">
          {schedulerTab === 'quota' ? (
            <QuotaPanel />
          ) : !activeQueue ? (
            <div className="flex h-full items-center justify-center text-[13px] text-[var(--fg-muted)]">
              <ListOrdered className="mr-2 h-4 w-4" />
              0 {t.views.queuesCount}
            </div>
          ) : schedulerTab === 'files' ? (
            <FilesTab queue={activeQueue} />
          ) : (
            <ScheduleTab queue={activeQueue} />
          )}
        </div>
      </div>
    </div>
  );
}
