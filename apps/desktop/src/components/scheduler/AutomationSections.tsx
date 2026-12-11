import {
  AlertTriangle,
  FolderOpen,
  Info,
  Power,
  RefreshCw,
  RotateCcw,
  Sun,
} from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { useI18n } from '@/i18n';
import { sendIpcCommand } from '@/ipc/dispatch';
import type { QueueCompletionAction } from '@/ipc/types';
import { formatDuration } from '@/lib/format';
import { isTauriRuntime, pickOpenFile } from '@/lib/tauriBridge';
import { cn } from '@/lib/utils';
import { useQueuesStore } from '@/stores/queues';
import { useSettingsStore } from '@/stores/settings';

export interface AutomationDraftSlice {
  retry_interval_secs: number;
  max_retries: number;
  sync_interval_mins: number;
  completion_command: string;
  completion_action: QueueCompletionAction;
  force_shutdown: boolean;
  wake_from_sleep: boolean;
}

export interface AutomationSectionsProps {
  queueId: string;
  isSync: boolean;
  draft: AutomationDraftSlice;
  onPatch: (patch: Partial<AutomationDraftSlice>) => void;
}

const SYNC_INTERVAL_PRESETS = [15, 30, 60, 360, 1440];

function detectPlatformOs(): 'windows' | 'macos' | 'linux' {
  if (typeof navigator === 'undefined') return 'linux';
  const raw = `${navigator.platform ?? ''} ${navigator.userAgent ?? ''}`.toLowerCase();
  if (raw.includes('win')) return 'windows';
  if (raw.includes('mac') || raw.includes('darwin')) return 'macos';
  return 'linux';
}

export function AutomationSections({
  queueId,
  isSync,
  draft,
  onPatch,
}: AutomationSectionsProps) {
  const { t } = useI18n();
  const s = t.scheduler;

  const diagnostics = useSettingsStore((state) => state.diagnostics);
  const latestSyncEvent = useQueuesStore(
    (state) => state.syncEvents.find((ev) => ev.queue_id === queueId) ?? null,
  );

  const platformOs = detectPlatformOs();
  const platformWakeNote =
    platformOs === 'windows'
      ? s.wakeWindowsNote
      : platformOs === 'macos'
        ? s.wakeMacNote
        : s.wakeLinuxNote;

  const handleBrowseScript = async () => {
    const picked = await pickOpenFile({ title: s.completionCommandLabel });
    if (picked) {
      onPatch({ completion_command: picked });
    }
  };

  return (
    <>
      {/* Sync Queue Automation OR Download Queue Retry Policy */}
      {isSync ? (
        <section className="space-y-3 border-t border-[var(--border-subtle)] pt-5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <RefreshCw className="h-4 w-4 text-[var(--status-success)]" />
              <h3 className="text-[13px] font-semibold text-[var(--fg-primary)]">
                {s.sectionSync}
              </h3>
            </div>
            <Button
              variant="secondary"
              size="sm"
              data-testid="queue-sync-now-btn"
              onClick={() =>
                sendIpcCommand({
                  type: 'trigger_sync_queue',
                  queue_id: queueId,
                })
              }
            >
              <RefreshCw className="h-3.5 w-3.5 text-[var(--status-success)]" />
              <span>{s.syncNow}</span>
            </Button>
          </div>

          <div className="space-y-2">
            <div className="flex flex-wrap items-center gap-3">
              <label
                htmlFor="queue-sync-interval"
                className="text-[12px] font-medium text-[var(--fg-secondary)]"
              >
                {s.syncIntervalLabel}
              </label>
              <Input
                id="queue-sync-interval"
                data-testid="queue-sync-interval"
                type="number"
                min={1}
                max={10080}
                value={draft.sync_interval_mins}
                onChange={(e) => onPatch({ sync_interval_mins: Number(e.target.value) })}
                className="num w-28"
              />
              <span className="num text-[12px] text-[var(--fg-muted)]">
                ≈ {formatDuration(Math.max(1, draft.sync_interval_mins) * 60)}
              </span>
            </div>

            <div className="flex flex-wrap gap-1.5">
              {SYNC_INTERVAL_PRESETS.map((mins) => (
                <button
                  key={mins}
                  type="button"
                  onClick={() => onPatch({ sync_interval_mins: mins })}
                  className={cn(
                    'num rounded border px-2 py-0.5 text-[11px] transition-colors cursor-pointer',
                    draft.sync_interval_mins === mins
                      ? 'border-emerald-500/60 bg-emerald-500/12 text-[var(--status-success)]'
                      : 'border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--fg-secondary)] hover:bg-[var(--bg-hover)]',
                  )}
                >
                  {mins >= 60 ? `${mins / 60}h` : `${mins}m`}
                </button>
              ))}
            </div>
            <p className="text-[11.5px] text-[var(--fg-muted)]">{s.syncIntervalHelper}</p>

            {latestSyncEvent && (
              <div className="flex items-center gap-2 rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-[11.5px]">
                <Badge variant="success">{latestSyncEvent.outcome}</Badge>
                <span className="text-[var(--fg-secondary)]">
                  {s.syncLastEvent}: {latestSyncEvent.message}
                </span>
              </div>
            )}
          </div>
        </section>
      ) : (
        <section className="space-y-3 border-t border-[var(--border-subtle)] pt-5">
          <div className="flex items-center gap-2">
            <RotateCcw className="h-4 w-4 text-[var(--accent-brand)]" />
            <h3 className="text-[13px] font-semibold text-[var(--fg-primary)]">
              {s.sectionRetry}
            </h3>
          </div>

          <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
            <div className="space-y-1">
              <label
                htmlFor="queue-retry-interval"
                className="block text-[12px] font-medium text-[var(--fg-secondary)]"
              >
                {s.retryIntervalLabel}
              </label>
              <Input
                id="queue-retry-interval"
                data-testid="queue-retry-interval"
                type="number"
                min={1}
                max={86400}
                value={draft.retry_interval_secs}
                onChange={(e) => onPatch({ retry_interval_secs: Number(e.target.value) })}
                className="num"
              />
            </div>
            <div className="space-y-1">
              <label
                htmlFor="queue-max-retries"
                className="block text-[12px] font-medium text-[var(--fg-secondary)]"
              >
                {s.maxRetriesLabel}
              </label>
              <Input
                id="queue-max-retries"
                data-testid="queue-max-retries"
                type="number"
                min={0}
                max={100}
                value={draft.max_retries}
                onChange={(e) => onPatch({ max_retries: Number(e.target.value) })}
                className="num"
              />
            </div>
          </div>
          <p className="text-[11.5px] text-[var(--fg-muted)]">
            {draft.max_retries === 0 ? s.retryDisabledHint : s.retryPolicyHint}
          </p>
        </section>
      )}

      {/* Post-Queue Completion & Power Action */}
      <section className="space-y-3 border-t border-[var(--border-subtle)] pt-5">
        <div className="flex items-center gap-2">
          <Power className="h-4 w-4 text-[var(--accent-brand)]" />
          <h3 className="text-[13px] font-semibold text-[var(--fg-primary)]">
            {s.sectionCompletion}
          </h3>
        </div>

        <div className="space-y-1">
          <label
            htmlFor="queue-completion-command"
            className="block text-[12px] font-medium text-[var(--fg-secondary)]"
          >
            {s.completionCommandLabel}
          </label>
          <div className="flex items-center gap-2">
            <Input
              id="queue-completion-command"
              data-testid="queue-completion-command"
              value={draft.completion_command}
              onChange={(e) => onPatch({ completion_command: e.target.value })}
              placeholder={s.completionCommandPlaceholder}
            />
            {isTauriRuntime() && (
              <Button variant="outline" size="sm" onClick={() => void handleBrowseScript()}>
                <FolderOpen className="h-3.5 w-3.5" />
                <span>{s.browseScript}</span>
              </Button>
            )}
          </div>
        </div>

        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <div className="space-y-1">
            <label
              htmlFor="queue-completion-action"
              className="block text-[12px] font-medium text-[var(--fg-secondary)]"
            >
              {s.powerActionLabel}
            </label>
            <select
              id="queue-completion-action"
              data-testid="queue-completion-action"
              value={draft.completion_action}
              onChange={(e) =>
                onPatch({
                  completion_action: e.target.value as QueueCompletionAction,
                })
              }
              className="h-8 w-full rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-[12.5px] text-[var(--fg-primary)] focus:border-[var(--accent-brand)] focus:outline-none"
            >
              <option value="none">{s.powerNone}</option>
              <option value="exit_app">{s.powerExitApp}</option>
              <option value="sleep">{s.powerSleep}</option>
              <option value="shutdown">{s.powerShutdown}</option>
            </select>
          </div>

          <div className="flex items-end pb-1">
            <label className="flex items-center gap-2 text-[12.5px] text-[var(--fg-primary)] cursor-pointer">
              <input
                type="checkbox"
                data-testid="queue-force-shutdown"
                checked={draft.force_shutdown}
                onChange={(e) => onPatch({ force_shutdown: e.target.checked })}
                className="h-3.5 w-3.5 rounded accent-[var(--status-warning)]"
              />
              <span>{s.forceShutdownLabel}</span>
            </label>
          </div>
        </div>

        {(draft.completion_action === 'shutdown' ||
          draft.completion_action === 'sleep' ||
          draft.force_shutdown) && (
          <div className="flex items-start gap-2 rounded-[var(--radius-control)] border border-amber-500/30 bg-amber-500/10 px-3 py-2 text-[11.5px] text-[var(--status-warning)]">
            <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
            <span>{s.forceShutdownWarn}</span>
          </div>
        )}
      </section>

      {/* Wake from Sleep */}
      <section className="space-y-2.5 border-t border-[var(--border-subtle)] pt-5">
        <div className="flex items-center gap-2">
          <Sun className="h-4 w-4 text-[var(--accent-brand)]" />
          <h3 className="text-[13px] font-semibold text-[var(--fg-primary)]">
            {s.sectionWake}
          </h3>
        </div>

        <label className="flex items-center gap-2.5 text-[12.5px] font-medium text-[var(--fg-primary)] cursor-pointer">
          <input
            type="checkbox"
            data-testid="queue-wake-from-sleep"
            checked={draft.wake_from_sleep}
            onChange={(e) => onPatch({ wake_from_sleep: e.target.checked })}
            className="h-3.5 w-3.5 rounded accent-[var(--accent-brand)]"
          />
          <span>{s.wakeFromSleepLabel}</span>
        </label>

        <div
          data-testid="wake-timer-note"
          className="flex items-start gap-2 rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-[11.5px] text-[var(--fg-secondary)]"
        >
          <Info className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--fg-muted)]" />
          <div className="space-y-1">
            <div>{platformWakeNote}</div>
            {diagnostics?.wake_timer_note && (
              <div className="text-[11px] text-[var(--fg-muted)]">
                {diagnostics.wake_timer_note}
              </div>
            )}
          </div>
        </div>
      </section>
    </>
  );
}
