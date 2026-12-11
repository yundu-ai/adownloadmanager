import { useEffect, useMemo, useState } from 'react';
import { Check, Gauge, Play, RefreshCw, ShieldAlert } from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { useI18n } from '@/i18n';
import { sendIpcCommand } from '@/ipc/dispatch';
import { formatBytes, formatDuration } from '@/lib/format';
import { cn } from '@/lib/utils';
import { useQueuesStore } from '@/stores/queues';
import { useSettingsStore } from '@/stores/settings';
import { useTasksStore } from '@/stores/tasks';

const LIMIT_PRESETS_MB = [500, 1024, 2048, 5120];
const WINDOW_PRESETS_HOURS = [1, 4, 12, 24];

export function QuotaPanel() {
  const { t } = useI18n();
  const s = t.scheduler;

  const settings = useSettingsStore((state) => state.settings);
  const quota = useQueuesStore((state) => state.quota);
  const queues = useQueuesStore((state) => state.queues);
  const patchTaskFlags = useTasksStore((state) => state.patchTaskFlags);

  const [enabled, setEnabled] = useState(
    settings?.download_quota.enabled ?? quota.enabled,
  );
  const [limitMb, setLimitMb] = useState(
    settings?.download_quota.limit_mb ??
      (quota.limit_bytes > 0 ? Math.round(quota.limit_bytes / (1024 * 1024)) : 500),
  );
  const [windowHours, setWindowHours] = useState(
    settings?.download_quota.window_hours ??
      Math.max(1, Math.round((quota.window_secs || 3600) / 3600)),
  );
  const [savedNotice, setSavedNotice] = useState(false);

  useEffect(() => {
    if (!settings?.download_quota) return;
    setEnabled(settings.download_quota.enabled);
    setLimitMb(settings.download_quota.limit_mb);
    setWindowHours(settings.download_quota.window_hours);
  }, [
    settings?.download_quota.enabled,
    settings?.download_quota.limit_mb,
    settings?.download_quota.window_hours,
  ]);

  const queueNames = useMemo(() => {
    const map = new Map<string, string>();
    for (const q of queues) map.set(q.queue_id, q.name);
    return map;
  }, [queues]);

  const tasksById = useTasksStore((state) => state.byId);
  const taskOrder = useTasksStore((state) => state.order);

  const pausedTasks = useMemo(() => {
    const idSet = new Set<string>(quota.quota_paused_task_ids);
    for (const id of taskOrder) {
      const item = tasksById[id];
      if (item && item.status.toLowerCase() === 'quota_paused') {
        idSet.add(id);
      }
    }
    return Array.from(idSet).map((id) => ({
      taskId: id,
      task: tasksById[id] ?? null,
    }));
  }, [quota.quota_paused_task_ids, taskOrder, tasksById]);

  const usedPct =
    quota.enabled && quota.limit_bytes > 0
      ? Math.min(100, Math.round((quota.used_bytes / quota.limit_bytes) * 100))
      : 0;

  const handleSave = (e: React.FormEvent) => {
    e.preventDefault();
    if (!settings) return;
    const cleanLimit = Math.max(1, Math.round(Number(limitMb) || 1));
    const cleanHours = Math.max(1, Math.round(Number(windowHours) || 1));
    sendIpcCommand({
      type: 'update_settings',
      settings: {
        ...settings,
        download_quota: {
          enabled,
          limit_mb: cleanLimit,
          window_hours: cleanHours,
        },
      },
    });
    sendIpcCommand({ type: 'get_quota_status' });
    setSavedNotice(true);
  };

  const handleIgnoreAndResume = (taskId: string) => {
    sendIpcCommand({
      type: 'update_task_properties',
      task_id: taskId,
      ignore_quota: true,
    });
    patchTaskFlags(taskId, { ignore_quota: true });
  };

  return (
    <div
      data-testid="quota-panel"
      className="h-full overflow-y-auto px-6 py-5"
    >
      <div className="max-w-3xl space-y-6">
        {/* Header */}
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div>
            <div className="flex items-center gap-2">
              <Gauge className="h-4.5 w-4.5 text-[var(--accent-brand)]" />
              <h2 className="text-[15px] font-semibold text-[var(--fg-primary)]">
                {s.quotaHeading}
              </h2>
              {quota.enabled ? (
                <Badge variant={pausedTasks.length > 0 ? 'warning' : 'accent'}>
                  {usedPct}%
                </Badge>
              ) : (
                <Badge variant="neutral">{t.quota.disabled}</Badge>
              )}
            </div>
            <p className="mt-1 max-w-2xl text-[12.5px] text-[var(--fg-secondary)]">
              {s.quotaSubtitle}
            </p>
          </div>
          <Button
            variant="outline"
            size="sm"
            onClick={() => sendIpcCommand({ type: 'get_quota_status' })}
          >
            <RefreshCw className="h-3.5 w-3.5" />
            <span>{s.quotaRefresh}</span>
          </Button>
        </div>

        {/* Real-time Gauge & Stats */}
        <section className="space-y-4 rounded-[var(--radius-panel)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-4">
          <div className="space-y-2">
            <div className="flex items-center justify-between text-[12px]">
              <span className="font-medium text-[var(--fg-primary)]">
                {s.quotaUsedLabel}
              </span>
              <span className="num font-semibold text-[var(--fg-primary)]">
                {formatBytes(quota.used_bytes)} / {formatBytes(quota.limit_bytes)} ({usedPct}%)
              </span>
            </div>
            <div className="h-2.5 w-full overflow-hidden rounded-full bg-[var(--bg-muted)]">
              <div
                className={cn(
                  'h-full rounded-full transition-[width] duration-300',
                  pausedTasks.length > 0 || usedPct >= 95
                    ? 'bg-[var(--status-warning)]'
                    : 'bg-[var(--accent-brand)]',
                )}
                style={{ width: `${usedPct}%` }}
              />
            </div>
          </div>

          <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
            <div className="rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2.5">
              <div className="text-[11.5px] text-[var(--fg-muted)]">{s.quotaUsedLabel}</div>
              <div className="num mt-1 text-[15px] font-semibold text-[var(--fg-primary)]">
                {formatBytes(quota.used_bytes)}
              </div>
              <div className="num text-[11px] text-[var(--fg-muted)]">
                / {formatBytes(quota.limit_bytes)}
              </div>
            </div>

            <div className="rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2.5">
              <div className="text-[11.5px] text-[var(--fg-muted)]">{s.quotaRemainingLabel}</div>
              <div className="num mt-1 text-[15px] font-semibold text-[var(--status-success)]">
                {formatBytes(quota.remaining_bytes)}
              </div>
              <div className="num text-[11px] text-[var(--fg-muted)]">
                {s.quotaWindowSpan}: {formatDuration(quota.window_secs)}
              </div>
            </div>

            <div className="rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2.5">
              <div className="text-[11.5px] text-[var(--fg-muted)]">{s.quotaResetLabel}</div>
              <div className="num mt-1 text-[15px] font-semibold text-[var(--fg-primary)]">
                {quota.reset_in_secs > 0
                  ? formatDuration(quota.reset_in_secs)
                  : s.quotaWindowClear}
              </div>
              <div className="text-[11px] text-[var(--fg-muted)]">
                {pausedTasks.length > 0
                  ? `${pausedTasks.length} ${t.quota.pausedPill}`
                  : '—'}
              </div>
            </div>
          </div>
        </section>

        {/* Configuration Form */}
        <form
          onSubmit={handleSave}
          className="space-y-4 border-t border-[var(--border-subtle)] pt-5"
        >
          <label className="flex items-center gap-2.5 text-[13px] font-medium text-[var(--fg-primary)] cursor-pointer">
            <input
              type="checkbox"
              data-testid="quota-enabled-toggle"
              checked={enabled}
              onChange={(e) => {
                setEnabled(e.target.checked);
                setSavedNotice(false);
              }}
              className="h-4 w-4 rounded accent-[var(--accent-brand)]"
            />
            <span>{s.quotaEnableLabel}</span>
          </label>

          <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
            <div className="space-y-1.5">
              <label
                htmlFor="quota-limit-mb"
                className="block text-[12px] font-medium text-[var(--fg-secondary)]"
              >
                {s.quotaLimitMbLabel}
              </label>
              <Input
                id="quota-limit-mb"
                data-testid="quota-limit-mb"
                type="number"
                min={1}
                value={limitMb}
                onChange={(e) => {
                  setLimitMb(Number(e.target.value));
                  setSavedNotice(false);
                }}
                className="num"
              />
              <div className="flex flex-wrap gap-1.5 pt-0.5">
                {LIMIT_PRESETS_MB.map((mb) => (
                  <button
                    key={mb}
                    type="button"
                    onClick={() => {
                      setLimitMb(mb);
                      setSavedNotice(false);
                    }}
                    className={cn(
                      'num rounded border px-2 py-0.5 text-[11px] transition-colors cursor-pointer',
                      limitMb === mb
                        ? 'border-[var(--accent-brand)] bg-[var(--accent-soft)] text-[var(--accent-brand)]'
                        : 'border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--fg-secondary)] hover:bg-[var(--bg-hover)]',
                    )}
                  >
                    {mb >= 1024 ? `${mb / 1024} GB` : `${mb} MB`}
                  </button>
                ))}
              </div>
            </div>

            <div className="space-y-1.5">
              <label
                htmlFor="quota-window-hours"
                className="block text-[12px] font-medium text-[var(--fg-secondary)]"
              >
                {s.quotaWindowHoursLabel}
              </label>
              <Input
                id="quota-window-hours"
                data-testid="quota-window-hours"
                type="number"
                min={1}
                max={168}
                value={windowHours}
                onChange={(e) => {
                  setWindowHours(Number(e.target.value));
                  setSavedNotice(false);
                }}
                className="num"
              />
              <div className="flex flex-wrap gap-1.5 pt-0.5">
                {WINDOW_PRESETS_HOURS.map((hr) => (
                  <button
                    key={hr}
                    type="button"
                    onClick={() => {
                      setWindowHours(hr);
                      setSavedNotice(false);
                    }}
                    className={cn(
                      'num rounded border px-2 py-0.5 text-[11px] transition-colors cursor-pointer',
                      windowHours === hr
                        ? 'border-[var(--accent-brand)] bg-[var(--accent-soft)] text-[var(--accent-brand)]'
                        : 'border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--fg-secondary)] hover:bg-[var(--bg-hover)]',
                    )}
                  >
                    {hr}h
                  </button>
                ))}
              </div>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-3">
            <Button
              type="submit"
              variant="primary"
              size="sm"
              disabled={!settings}
              data-testid="quota-save-btn"
            >
              {s.quotaSaveBtn}
            </Button>
            {!settings && (
              <span className="text-[12px] text-[var(--fg-muted)]">
                {s.quotaSettingsUnavailable}
              </span>
            )}
            {savedNotice && (
              <span className="inline-flex items-center gap-1 text-[12px] text-[var(--status-success)]">
                <Check className="h-3.5 w-3.5" />
                {s.quotaSavedHint}
              </span>
            )}
          </div>
        </form>

        {/* QuotaPaused Tasks List */}
        <section className="space-y-3 border-t border-[var(--border-subtle)] pt-5">
          <div className="flex items-center gap-2">
            <ShieldAlert className="h-4 w-4 text-[var(--status-warning)]" />
            <h3 className="text-[13.5px] font-semibold text-[var(--fg-primary)]">
              {s.quotaPausedHeading}
            </h3>
            <span className="num rounded-full bg-[var(--bg-muted)] px-2 py-0.5 text-[11px] text-[var(--fg-secondary)]">
              {pausedTasks.length}
            </span>
          </div>

          {pausedTasks.length === 0 ? (
            <div className="rounded-[var(--radius-control)] border border-dashed border-[var(--border-subtle)] px-4 py-4 text-[12.5px] text-[var(--fg-muted)]">
              {s.quotaPausedEmpty}
            </div>
          ) : (
            <div className="divide-y divide-[var(--border-subtle)] rounded-[var(--radius-panel)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)]">
              {pausedTasks.map(({ taskId, task }) => (
                <div
                  key={taskId}
                  data-testid={`quota-paused-row-${taskId}`}
                  className="flex flex-wrap items-center justify-between gap-3 px-3.5 py-2.5"
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-2">
                      <span className="truncate text-[12.5px] font-medium text-[var(--fg-primary)]">
                        {task?.filename ?? taskId}
                      </span>
                      <Badge variant="warning">{t.status.quota_paused}</Badge>
                    </div>
                    {task && (
                      <div className="num mt-0.5 text-[11px] text-[var(--fg-muted)]">
                        {formatBytes(task.downloaded_bytes)}
                        {task.total_bytes != null
                          ? ` / ${formatBytes(task.total_bytes)}`
                          : ''}
                        {' · '}
                        {queueNames.get(task.queue_id) ?? task.queue_id}
                      </div>
                    )}
                  </div>
                  <Button
                    variant="secondary"
                    size="xs"
                    data-testid={`quota-ignore-resume-${taskId}`}
                    onClick={() => handleIgnoreAndResume(taskId)}
                  >
                    <Play className="h-3 w-3" />
                    <span>{s.quotaIgnoreAndResume}</span>
                  </Button>
                </div>
              ))}
            </div>
          )}
        </section>
      </div>
    </div>
  );
}
