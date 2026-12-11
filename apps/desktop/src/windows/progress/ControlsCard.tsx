import { Radio, Square } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { useI18n } from '@/i18n';
import { sendIpcCommand } from '@/ipc/dispatch';
import type { TaskCompletionAction, TaskStatusDto } from '@/ipc/types';
import { formatBytes, formatDuration } from '@/lib/format';
import { useUiStore } from '@/stores/ui';

export function LiveRecordingBanner({ task }: { task: TaskStatusDto }) {
  const { t } = useI18n();
  return (
    <section
      data-testid="progress-live-banner"
      className="rounded-[var(--radius-panel)] border border-[var(--status-danger)]/60 bg-red-500/8 p-3"
    >
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2 font-semibold text-[var(--status-danger)]">
          <Radio className="h-4 w-4 shrink-0" />
          <span>{t.inspector.liveTitle}</span>
        </div>
        <Button
          variant="destructive"
          size="xs"
          onClick={() =>
            sendIpcCommand({ type: 'stop_live_recording', task_id: task.task_id })
          }
        >
          <Square className="h-3 w-3 fill-current" />
          {t.inspector.stopAndSave}
        </Button>
      </div>
      <div className="mt-2 grid grid-cols-2 gap-2">
        <div className="rounded-[var(--radius-control)] bg-[var(--bg-surface)] px-2.5 py-1.5">
          <div className="text-[10.5px] text-[var(--fg-muted)]">
            {t.inspector.liveElapsed}
          </div>
          <div className="num font-semibold">
            {formatDuration(task.recorded_duration_secs)}
          </div>
        </div>
        <div className="rounded-[var(--radius-control)] bg-[var(--bg-surface)] px-2.5 py-1.5">
          <div className="text-[10.5px] text-[var(--fg-muted)]">
            {t.inspector.liveRecorded}
          </div>
          <div className="num font-semibold">{formatBytes(task.downloaded_bytes)}</div>
        </div>
      </div>
    </section>
  );
}

export interface ProgressControlsCardProps {
  task: TaskStatusDto;
  limitEnabled: boolean;
  limitKbps: string;
  onChangeLimitEnabled: (enabled: boolean) => void;
  onChangeLimitKbps: (val: string) => void;
  onApplyLimit: (enabled: boolean, val: string) => void;
}

export function ProgressControlsCard({
  task,
  limitEnabled,
  limitKbps,
  onChangeLimitEnabled,
  onChangeLimitKbps,
  onApplyLimit,
}: ProgressControlsCardProps) {
  const { t } = useI18n();
  const startProgressMinimized = useUiStore((s) => s.startProgressMinimized);
  const setStartProgressMinimized = useUiStore((s) => s.setStartProgressMinimized);

  return (
    <section className="space-y-2 rounded-[var(--radius-panel)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <label className="flex items-center gap-2 text-[var(--fg-secondary)] cursor-pointer">
          <input
            type="checkbox"
            checked={limitEnabled}
            onChange={(e) => {
              const next = e.target.checked;
              onChangeLimitEnabled(next);
              onApplyLimit(next, limitKbps);
            }}
            className="h-3.5 w-3.5 rounded accent-[var(--accent-brand)] cursor-pointer"
          />
          <span>{t.inspector.speedLimitLabel}</span>
        </label>
        <div className="flex items-center gap-1">
          <Input
            type="number"
            min={0}
            disabled={!limitEnabled}
            value={limitKbps}
            aria-label={t.inspector.speedLimitLabel}
            onChange={(e) => onChangeLimitKbps(e.target.value)}
            className="num h-7 w-20 px-2 text-right text-[12px]"
          />
          <Button
            variant="secondary"
            size="xs"
            disabled={!limitEnabled}
            onClick={() => onApplyLimit(limitEnabled, limitKbps)}
          >
            {t.inspector.applyLimit}
          </Button>
        </div>
      </div>

      <div className="flex flex-wrap items-center justify-between gap-2">
        <label
          htmlFor={`prog-complete-act-${task.task_id}`}
          className="text-[var(--fg-secondary)]"
        >
          {t.inspector.completionActionLabel}
        </label>
        <select
          id={`prog-complete-act-${task.task_id}`}
          value={task.completion_action}
          onChange={(e) =>
            sendIpcCommand({
              type: 'set_task_completion_action',
              task_id: task.task_id,
              action: e.target.value as TaskCompletionAction,
            })
          }
          className="h-7 rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 text-[12px] text-[var(--fg-primary)]"
        >
          <option value="none">{t.inspector.actionNone}</option>
          <option value="open_file">{t.inspector.actionOpenFile}</option>
          <option value="reveal_in_folder">{t.inspector.actionRevealFolder}</option>
          <option value="exit_app">{t.inspector.actionExitApp}</option>
          <option value="sleep">{t.inspector.actionSleep}</option>
          <option value="shutdown">{t.inspector.actionShutdown}</option>
        </select>
      </div>

      <label className="flex items-center gap-2 pt-0.5 text-[11.5px] text-[var(--fg-secondary)] cursor-pointer">
        <input
          type="checkbox"
          checked={startProgressMinimized}
          onChange={(e) => setStartProgressMinimized(e.target.checked)}
          className="h-3.5 w-3.5 rounded accent-[var(--accent-brand)] cursor-pointer"
        />
        <span>{t.windows.startMinimized}</span>
      </label>
    </section>
  );
}
