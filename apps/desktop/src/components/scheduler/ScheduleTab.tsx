import { useEffect, useState } from 'react';
import { Calendar, Check, Clock } from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { useI18n } from '@/i18n';
import { sendIpcCommand } from '@/ipc/dispatch';
import type { QueueDto } from '@/ipc/types';
import { cn } from '@/lib/utils';
import {
  AutomationSections,
  type AutomationDraftSlice,
} from './AutomationSections';

export interface ScheduleTabProps {
  queue: QueueDto;
}

interface QueueDraft extends AutomationDraftSlice {
  name: string;
  max_concurrent: number;
  start_enabled: boolean;
  start_time: string;
  stop_enabled: boolean;
  stop_time: string;
  recurring: boolean;
  days_mask: number;
  one_time_date: string;
  start_on_startup: boolean;
}

function buildDraft(q: QueueDto): QueueDraft {
  return {
    name: q.name,
    max_concurrent: q.max_concurrent,
    start_enabled: q.schedule.start_enabled,
    start_time: q.schedule.start_time || '02:00',
    stop_enabled: q.schedule.stop_enabled,
    stop_time: q.schedule.stop_time || '06:00',
    recurring: q.schedule.recurring,
    days_mask: q.schedule.days_mask || 0x7f,
    one_time_date: q.schedule.one_time_date ?? '',
    start_on_startup: q.schedule.start_on_startup,
    retry_interval_secs: q.retry_interval_secs,
    max_retries: q.max_retries,
    sync_interval_mins: q.sync_interval_mins,
    completion_command: q.completion_command ?? '',
    completion_action: q.completion_action,
    force_shutdown: q.force_shutdown,
    wake_from_sleep: q.schedule.wake_from_sleep,
  };
}

export function ScheduleTab({ queue }: ScheduleTabProps) {
  const { t } = useI18n();
  const s = t.scheduler;
  const isMain = queue.queue_id === 'main';
  const isSync = queue.queue_type === 'sync';

  const [draft, setDraft] = useState<QueueDraft>(() => buildDraft(queue));
  const [savedFeedback, setSavedFeedback] = useState(false);

  useEffect(() => {
    setDraft(buildDraft(queue));
    setSavedFeedback(false);
  }, [queue]);

  const updateDraft = <K extends keyof QueueDraft>(key: K, value: QueueDraft[K]) => {
    setDraft((prev) => ({ ...prev, [key]: value }));
    setSavedFeedback(false);
  };

  const toggleDayBit = (dayIndex: number) => {
    const bit = 1 << dayIndex;
    const nextMask =
      (draft.days_mask & bit) !== 0 ? draft.days_mask & ~bit : draft.days_mask | bit;
    updateDraft('days_mask', nextMask);
  };

  const dayLabels = [
    s.dayMon,
    s.dayTue,
    s.dayWed,
    s.dayThu,
    s.dayFri,
    s.daySat,
    s.daySun,
  ];

  const handleSave = (e: React.FormEvent) => {
    e.preventDefault();
    const clampedConcurrent = Math.max(
      1,
      Math.min(16, Math.round(Number(draft.max_concurrent) || 1)),
    );
    const clampedRetrySecs = Math.max(
      1,
      Math.round(Number(draft.retry_interval_secs) || 30),
    );
    const clampedMaxRetries = Math.max(
      0,
      Math.round(Number(draft.max_retries) || 0),
    );
    const clampedSyncMins = Math.max(
      1,
      Math.round(Number(draft.sync_interval_mins) || 60),
    );

    sendIpcCommand({
      type: 'configure_queue',
      queue_id: queue.queue_id,
      name: isMain ? null : draft.name.trim() || queue.name,
      max_concurrent: clampedConcurrent,
      sync_interval_mins: isSync ? clampedSyncMins : null,
      retry_interval_secs: clampedRetrySecs,
      max_retries: clampedMaxRetries,
      schedule: {
        start_enabled: draft.start_enabled,
        start_time: draft.start_time.trim(),
        stop_enabled: draft.stop_enabled,
        stop_time: draft.stop_time.trim(),
        recurring: draft.recurring,
        days_mask: draft.days_mask,
        start_on_startup: draft.start_on_startup,
        one_time_date: draft.recurring ? null : draft.one_time_date.trim() || null,
        wake_from_sleep: draft.wake_from_sleep,
      },
      completion_action: draft.completion_action,
      completion_command: draft.completion_command.trim(),
      force_shutdown: draft.force_shutdown,
    });
    setSavedFeedback(true);
  };

  return (
    <form onSubmit={handleSave} className="flex h-full min-h-0 flex-col">
      <div className="min-h-0 flex-1 overflow-y-auto px-6 py-5">
        <div className="max-w-3xl space-y-6">
          {/* Identity & Concurrency */}
          <section className="space-y-3">
            <h3 className="text-[13px] font-semibold text-[var(--fg-primary)]">
              {s.sectionIdentity}
            </h3>
            <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
              <div className="space-y-1 sm:col-span-2">
                <div className="flex items-center justify-between">
                  <label
                    htmlFor="queue-name-input"
                    className="text-[12px] font-medium text-[var(--fg-secondary)]"
                  >
                    {s.queueNameLabel}
                  </label>
                  {isMain && (
                    <Badge variant="neutral" className="text-[10px]">
                      {s.mainProtectedBadge}
                    </Badge>
                  )}
                </div>
                <Input
                  id="queue-name-input"
                  data-testid="queue-name-input"
                  disabled={isMain}
                  title={isMain ? s.mainProtectedHint : undefined}
                  value={draft.name}
                  onChange={(e) => updateDraft('name', e.target.value)}
                />
              </div>

              <div className="space-y-1">
                <label
                  htmlFor="queue-max-concurrent-input"
                  className="block text-[12px] font-medium text-[var(--fg-secondary)]"
                >
                  {s.maxConcurrentLabel}
                </label>
                <Input
                  id="queue-max-concurrent-input"
                  data-testid="queue-max-concurrent-input"
                  type="number"
                  min={1}
                  max={16}
                  value={draft.max_concurrent}
                  onChange={(e) => updateDraft('max_concurrent', Number(e.target.value))}
                  className="num"
                />
              </div>
            </div>
          </section>

          {/* Start & Stop Schedule */}
          <section className="space-y-4 border-t border-[var(--border-subtle)] pt-5">
            <div className="flex items-center gap-2">
              <Clock className="h-4 w-4 text-[var(--accent-brand)]" />
              <h3 className="text-[13px] font-semibold text-[var(--fg-primary)]">
                {s.sectionSchedule}
              </h3>
            </div>

            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <div className="flex items-center justify-between gap-3 rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2">
                <label className="flex items-center gap-2 text-[12.5px] font-medium text-[var(--fg-primary)] cursor-pointer">
                  <input
                    type="checkbox"
                    data-testid="queue-start-enabled"
                    checked={draft.start_enabled}
                    onChange={(e) => updateDraft('start_enabled', e.target.checked)}
                    className="h-3.5 w-3.5 rounded accent-[var(--accent-brand)]"
                  />
                  <span>{s.startTimeLabel}</span>
                </label>
                <Input
                  type="time"
                  data-testid="queue-start-time"
                  aria-label={s.startTimeLabel}
                  disabled={!draft.start_enabled}
                  value={draft.start_time}
                  onChange={(e) => updateDraft('start_time', e.target.value)}
                  className="num w-28"
                />
              </div>

              <div className="flex items-center justify-between gap-3 rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2">
                <label className="flex items-center gap-2 text-[12.5px] font-medium text-[var(--fg-primary)] cursor-pointer">
                  <input
                    type="checkbox"
                    data-testid="queue-stop-enabled"
                    checked={draft.stop_enabled}
                    onChange={(e) => updateDraft('stop_enabled', e.target.checked)}
                    className="h-3.5 w-3.5 rounded accent-[var(--accent-brand)]"
                  />
                  <span>{s.stopTimeLabel}</span>
                </label>
                <Input
                  type="time"
                  data-testid="queue-stop-time"
                  aria-label={s.stopTimeLabel}
                  disabled={!draft.stop_enabled}
                  value={draft.stop_time}
                  onChange={(e) => updateDraft('stop_time', e.target.value)}
                  className="num w-28"
                />
              </div>
            </div>

            {/* Cadence: Recurring Weekly vs One-Time Date */}
            <div className="space-y-2.5">
              <div className="flex flex-wrap items-center gap-2">
                <span className="text-[12px] font-medium text-[var(--fg-secondary)]">
                  {s.cadenceLabel}
                </span>
                <div className="inline-flex rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-0.5">
                  <button
                    type="button"
                    data-testid="queue-mode-recurring"
                    onClick={() => updateDraft('recurring', true)}
                    className={cn(
                      'rounded-[5px] px-2.5 py-1 text-[12px] font-medium transition-colors cursor-pointer',
                      draft.recurring
                        ? 'bg-[var(--bg-surface)] text-[var(--fg-primary)] shadow-xs'
                        : 'text-[var(--fg-muted)] hover:text-[var(--fg-primary)]',
                    )}
                  >
                    {s.cadenceRecurring}
                  </button>
                  <button
                    type="button"
                    data-testid="queue-mode-onetime"
                    onClick={() => updateDraft('recurring', false)}
                    className={cn(
                      'rounded-[5px] px-2.5 py-1 text-[12px] font-medium transition-colors cursor-pointer',
                      !draft.recurring
                        ? 'bg-[var(--bg-surface)] text-[var(--fg-primary)] shadow-xs'
                        : 'text-[var(--fg-muted)] hover:text-[var(--fg-primary)]',
                    )}
                  >
                    {s.cadenceOneTime}
                  </button>
                </div>
              </div>

              {draft.recurring ? (
                <div className="flex flex-wrap items-center gap-1.5" aria-label={s.daysLabel}>
                  {dayLabels.map((label, idx) => {
                    const active = (draft.days_mask & (1 << idx)) !== 0;
                    return (
                      <button
                        key={idx}
                        type="button"
                        data-testid={`queue-day-pill-${idx}`}
                        aria-pressed={active}
                        onClick={() => toggleDayBit(idx)}
                        className={cn(
                          'h-8 min-w-10 rounded-[var(--radius-control)] border px-2.5 text-[12px] font-medium transition-colors cursor-pointer',
                          active
                            ? 'border-[var(--accent-brand)] bg-[var(--accent-soft)] text-[var(--accent-brand)]'
                            : 'border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--fg-muted)] hover:text-[var(--fg-primary)]',
                        )}
                      >
                        {label}
                      </button>
                    );
                  })}
                </div>
              ) : (
                <div className="flex items-center gap-3">
                  <Calendar className="h-4 w-4 text-[var(--fg-muted)]" />
                  <label
                    htmlFor="queue-onetime-date"
                    className="text-[12px] text-[var(--fg-secondary)]"
                  >
                    {s.oneTimeDateLabel}
                  </label>
                  <Input
                    id="queue-onetime-date"
                    data-testid="queue-onetime-date"
                    type="date"
                    value={draft.one_time_date}
                    onChange={(e) => updateDraft('one_time_date', e.target.value)}
                    className="num w-44"
                  />
                </div>
              )}
            </div>

            {/* Start on Startup */}
            <label className="flex items-start gap-2.5 rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2.5 cursor-pointer">
              <input
                type="checkbox"
                data-testid="queue-start-on-startup"
                checked={draft.start_on_startup}
                onChange={(e) => updateDraft('start_on_startup', e.target.checked)}
                className="mt-0.5 h-3.5 w-3.5 rounded accent-[var(--accent-brand)]"
              />
              <div>
                <div className="text-[12.5px] font-medium text-[var(--fg-primary)]">
                  {s.startOnStartupLabel}
                </div>
                <div className="text-[11.5px] text-[var(--fg-muted)]">
                  {s.startOnStartupHint}
                </div>
              </div>
            </label>
          </section>

          <AutomationSections
            queueId={queue.queue_id}
            isSync={isSync}
            draft={draft}
            onPatch={(patch) => {
              setDraft((prev) => ({ ...prev, ...patch }));
              setSavedFeedback(false);
            }}
          />
        </div>
      </div>

      {/* Sticky Save Bar */}
      <div className="flex shrink-0 items-center justify-between border-t border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-6 py-2.5">
        <div className="text-[12px]">
          {savedFeedback && (
            <span className="inline-flex items-center gap-1 text-[var(--status-success)]">
              <Check className="h-3.5 w-3.5" />
              {s.savedBanner}
            </span>
          )}
        </div>
        <div className="flex items-center gap-2">
          <Button
            variant="ghost"
            size="sm"
            onClick={() => {
              setDraft(buildDraft(queue));
              setSavedFeedback(false);
            }}
          >
            {s.resetChanges}
          </Button>
          <Button
            type="submit"
            variant="primary"
            size="sm"
            data-testid="queue-save-btn"
          >
            {s.saveChanges}
          </Button>
        </div>
      </div>
    </form>
  );
}
