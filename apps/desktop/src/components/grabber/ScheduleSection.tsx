import { Calendar, Clock } from 'lucide-react';
import { Input } from '@/components/ui/input';
import { useI18n } from '@/i18n';
import type { QueueScheduleDto } from '@/ipc/types';
import { cn } from '@/lib/utils';
import { createDefaultGrabberSchedule } from './helpers';

export interface ScheduleSectionProps {
  schedule: QueueScheduleDto | null | undefined;
  onChange: (schedule: QueueScheduleDto | null) => void;
}

export function ScheduleSection({ schedule, onChange }: ScheduleSectionProps) {
  const { t } = useI18n();
  const g = t.grabber;
  const s = t.scheduler;

  const updateSchedule = (patch: Partial<QueueScheduleDto>) => {
    const base = schedule ?? createDefaultGrabberSchedule();
    onChange({ ...base, ...patch });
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

  const toggleDayBit = (dayIdx: number) => {
    const base = schedule ?? createDefaultGrabberSchedule();
    const bit = 1 << dayIdx;
    const nextMask =
      (base.days_mask & bit) !== 0 ? base.days_mask & ~bit : base.days_mask | bit;
    updateSchedule({ days_mask: nextMask });
  };

  return (
    <section className="space-y-3 border-t border-[var(--border-subtle)] pt-5">
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <Clock className="h-4 w-4 text-[var(--accent-brand)]" />
          <h3 className="text-[13px] font-semibold text-[var(--fg-primary)]">
            {g.scheduleHeading}
          </h3>
        </div>
        <label className="flex items-center gap-2 text-[12px] font-medium text-[var(--fg-primary)] cursor-pointer">
          <input
            type="checkbox"
            data-testid="grabber-schedule-toggle"
            checked={schedule !== null && schedule !== undefined}
            onChange={(e) =>
              onChange(
                e.target.checked
                  ? { ...createDefaultGrabberSchedule(), start_enabled: true }
                  : null,
              )
            }
            className="h-3.5 w-3.5 rounded accent-[var(--accent-brand)]"
          />
          <span>{g.scheduleEnableLabel}</span>
        </label>
      </div>

      {schedule && (
        <div
          data-testid="grabber-schedule-fields"
          className="space-y-3 rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3.5"
        >
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <div className="flex items-center justify-between gap-2">
              <label className="flex items-center gap-2 text-[12px] font-medium cursor-pointer">
                <input
                  type="checkbox"
                  checked={schedule.start_enabled}
                  onChange={(e) => updateSchedule({ start_enabled: e.target.checked })}
                  className="h-3.5 w-3.5 rounded accent-[var(--accent-brand)]"
                />
                <span>{s.startTimeLabel}</span>
              </label>
              <Input
                type="time"
                aria-label={s.startTimeLabel}
                disabled={!schedule.start_enabled}
                value={schedule.start_time}
                onChange={(e) => updateSchedule({ start_time: e.target.value })}
                className="num w-28"
              />
            </div>

            <div className="flex items-center justify-between gap-2">
              <label className="flex items-center gap-2 text-[12px] font-medium cursor-pointer">
                <input
                  type="checkbox"
                  checked={schedule.stop_enabled}
                  onChange={(e) => updateSchedule({ stop_enabled: e.target.checked })}
                  className="h-3.5 w-3.5 rounded accent-[var(--accent-brand)]"
                />
                <span>{s.stopTimeLabel}</span>
              </label>
              <Input
                type="time"
                aria-label={s.stopTimeLabel}
                disabled={!schedule.stop_enabled}
                value={schedule.stop_time}
                onChange={(e) => updateSchedule({ stop_time: e.target.value })}
                className="num w-28"
              />
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <span className="text-[12px] text-[var(--fg-secondary)]">
              {s.cadenceLabel}
            </span>
            <div className="inline-flex rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-0.5">
              <button
                type="button"
                onClick={() => updateSchedule({ recurring: true })}
                className={cn(
                  'rounded-[5px] px-2.5 py-1 text-[11.5px] font-medium cursor-pointer',
                  schedule.recurring
                    ? 'bg-[var(--accent-soft)] text-[var(--accent-brand)]'
                    : 'text-[var(--fg-muted)]',
                )}
              >
                {s.cadenceRecurring}
              </button>
              <button
                type="button"
                onClick={() => updateSchedule({ recurring: false })}
                className={cn(
                  'rounded-[5px] px-2.5 py-1 text-[11.5px] font-medium cursor-pointer',
                  !schedule.recurring
                    ? 'bg-[var(--accent-soft)] text-[var(--accent-brand)]'
                    : 'text-[var(--fg-muted)]',
                )}
              >
                {s.cadenceOneTime}
              </button>
            </div>
          </div>

          {schedule.recurring ? (
            <div className="flex flex-wrap gap-1.5">
              {dayLabels.map((label, idx) => {
                const active = (schedule.days_mask & (1 << idx)) !== 0;
                return (
                  <button
                    key={idx}
                    type="button"
                    aria-pressed={active}
                    onClick={() => toggleDayBit(idx)}
                    className={cn(
                      'h-7 min-w-9 rounded-[var(--radius-control)] border px-2 text-[11.5px] font-medium cursor-pointer',
                      active
                        ? 'border-[var(--accent-brand)] bg-[var(--accent-soft)] text-[var(--accent-brand)]'
                        : 'border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--fg-muted)]',
                    )}
                  >
                    {label}
                  </button>
                );
              })}
            </div>
          ) : (
            <div className="flex items-center gap-2">
              <Calendar className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
              <Input
                type="date"
                aria-label={s.oneTimeDateLabel}
                value={schedule.one_time_date ?? ''}
                onChange={(e) =>
                  updateSchedule({ one_time_date: e.target.value || null })
                }
                className="num w-44"
              />
            </div>
          )}

          <label className="flex items-center gap-2 text-[12px] text-[var(--fg-primary)] cursor-pointer">
            <input
              type="checkbox"
              data-testid="grabber-start-on-startup"
              checked={schedule.start_on_startup}
              onChange={(e) => updateSchedule({ start_on_startup: e.target.checked })}
              className="h-3.5 w-3.5 rounded accent-[var(--accent-brand)]"
            />
            <span>{s.startOnStartupLabel}</span>
          </label>
        </div>
      )}
    </section>
  );
}
