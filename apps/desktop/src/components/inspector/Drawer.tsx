import { useEffect, useRef, useState } from 'react';
import { useGSAP } from '@gsap/react';
import gsap from 'gsap';
import {
  AlertTriangle,
  Check,
  Copy,
  ExternalLink,
  Radio,
  SlidersHorizontal,
  Square,
  X,
} from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { translateTaskStatus, useI18n } from '@/i18n';
import { sendIpcCommand } from '@/ipc/dispatch';
import type { TaskCompletionAction } from '@/ipc/types';
import { formatBytes, formatDuration, formatLocalTimestamp } from '@/lib/format';
import { openChildWindow } from '@/lib/tauriBridge';
import { useDialogsStore } from '@/stores/dialogs';
import { useQueuesStore } from '@/stores/queues';
import { useTasksStore } from '@/stores/tasks';
import { shouldReduceMotion, useUiStore } from '@/stores/ui';
import { ChecksumPanel } from './ChecksumPanel';
import { ConnectionTable } from './ConnectionTable';
import { SegmentBar } from './SegmentBar';
import { ZipPreviewPanel } from './ZipPreviewPanel';

gsap.registerPlugin(useGSAP);

export function InspectorDrawer() {
  const { t } = useI18n();
  const scopeRef = useRef<HTMLElement>(null);
  const activeInspectorId = useTasksStore((s) => s.activeInspectorId);
  const task = useTasksStore((s) =>
    s.activeInspectorId ? s.byId[s.activeInspectorId] : undefined,
  );
  const setActiveInspector = useTasksStore((s) => s.setActiveInspector);
  const openTaskProperties = useDialogsStore((s) => s.openTaskProperties);
  const queues = useQueuesStore((s) => s.queues);
  const reducedMotion = useUiStore((s) => s.reducedMotion);

  const [limitEnabled, setLimitEnabled] = useState(false);
  const [limitKbps, setLimitKbps] = useState('512');
  const [copiedUrl, setCopiedUrl] = useState(false);

  useEffect(() => {
    if (!task) return;
    const hasLimit = Boolean(task.speed_limit_bps && task.speed_limit_bps > 0);
    setLimitEnabled(hasLimit);
    setLimitKbps(
      hasLimit && task.speed_limit_bps
        ? String(Math.max(1, Math.round(task.speed_limit_bps / 1024)))
        : '512',
    );
    setCopiedUrl(false);
  }, [task?.task_id, task?.speed_limit_bps]);

  useGSAP(
    () => {
      if (!scopeRef.current || !task || shouldReduceMotion(reducedMotion)) return;
      gsap.fromTo(
        scopeRef.current,
        { x: 24, opacity: 0 },
        {
          x: 0,
          opacity: 1,
          duration: 0.2,
          ease: 'power2.out',
          clearProps: 'transform,opacity',
        },
      );
    },
    { scope: scopeRef, dependencies: [activeInspectorId, reducedMotion] },
  );

  if (!task) return null;

  const isConflict = task.status.toLowerCase() === 'conflict';
  const isLive =
    task.is_live_recording || task.status.toLowerCase().startsWith('recording');
  const queueName =
    queues.find((q) => q.queue_id === task.queue_id)?.name ?? task.queue_id;

  const applySpeedLimit = (nextEnabled: boolean, rawKbps: string) => {
    const parsed = Math.max(0, Math.floor(Number(rawKbps) || 0));
    sendIpcCommand({
      type: 'set_task_speed_limit',
      task_id: task.task_id,
      rate_bps: nextEnabled && parsed > 0 ? parsed * 1024 : null,
    });
  };

  return (
    <aside
      ref={scopeRef}
      data-testid="inspector-drawer"
      aria-label={t.inspector.title}
      className="flex h-full w-92 shrink-0 flex-col border-l border-[var(--border-subtle)] bg-[var(--bg-surface)] xl:w-102"
    >
      {/* Header */}
      <div className="flex shrink-0 items-start justify-between gap-2 border-b border-[var(--border-subtle)] px-4 py-3">
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-2">
            <h2
              className="truncate text-[13.5px] font-semibold text-[var(--fg-primary)]"
              title={task.filename}
            >
              {task.filename}
            </h2>
          </div>
          <div className="mt-1 flex items-center gap-2">
            <Badge variant={isLive ? 'danger' : isConflict ? 'warning' : 'accent'}>
              {translateTaskStatus(task.status, t)}
            </Badge>
            <span className="num text-[11px] text-[var(--fg-muted)]">
              {task.total_bytes != null
                ? `${formatBytes(task.downloaded_bytes)} / ${formatBytes(task.total_bytes)}`
                : formatBytes(task.downloaded_bytes)}
            </span>
          </div>
        </div>

        <div className="flex shrink-0 items-center gap-1">
          <Button
            variant="ghost"
            size="icon"
            title={t.inspector.editProperties}
            aria-label={t.inspector.editProperties}
            onClick={() => openTaskProperties(task.task_id)}
          >
            <SlidersHorizontal className="h-3.5 w-3.5" />
          </Button>
          <Button
            variant="ghost"
            size="icon"
            title={t.inspector.openProgressWindow}
            aria-label={t.inspector.openProgressWindow}
            onClick={() => void openChildWindow('progress', task.task_id)}
          >
            <ExternalLink className="h-3.5 w-3.5" />
          </Button>
          <Button
            variant="ghost"
            size="icon"
            title={t.inspector.close}
            aria-label={t.inspector.close}
            onClick={() => setActiveInspector(null)}
          >
            <X className="h-4 w-4" />
          </Button>
        </div>
      </div>

      {/* Scrollable Body */}
      <div className="min-h-0 flex-1 space-y-3 overflow-y-auto p-3.5">
        {/* Inline Conflict Resolution */}
        {isConflict && (
          <section
            data-testid="inspector-conflict-banner"
            className="rounded-[var(--radius-panel)] border border-[var(--status-warning)] bg-amber-500/10 p-3"
          >
            <div className="flex items-center gap-1.5 text-[12px] font-semibold text-[var(--status-warning)]">
              <AlertTriangle className="h-4 w-4 shrink-0" />
              <span>{t.inspector.conflictTitle}</span>
            </div>
            <p className="mt-1 text-[11.5px] text-[var(--fg-secondary)]">
              {t.inspector.conflictDesc}
            </p>
            <div className="mt-2.5 flex flex-wrap gap-1.5">
              <Button
                variant="primary"
                size="xs"
                onClick={() =>
                  sendIpcCommand({
                    type: 'resolve_conflict',
                    task_id: task.task_id,
                    policy: 'auto_rename',
                  })
                }
              >
                {t.inspector.conflictAutoRename}
              </Button>
              <Button
                variant="destructive"
                size="xs"
                onClick={() =>
                  sendIpcCommand({
                    type: 'resolve_conflict',
                    task_id: task.task_id,
                    policy: 'overwrite',
                  })
                }
              >
                {t.inspector.conflictOverwrite}
              </Button>
              <Button
                variant="outline"
                size="xs"
                onClick={() =>
                  sendIpcCommand({
                    type: 'resolve_conflict',
                    task_id: task.task_id,
                    policy: 'skip',
                  })
                }
              >
                {t.inspector.conflictSkip}
              </Button>
            </div>
          </section>
        )}

        {/* Live Recording Prominent Controls */}
        {isLive && (
          <section
            data-testid="inspector-live-recording"
            className="rounded-[var(--radius-panel)] border border-[var(--status-danger)]/60 bg-red-500/8 p-3"
          >
            <div className="flex items-center justify-between gap-2">
              <div className="flex items-center gap-2 text-[12.5px] font-semibold text-[var(--status-danger)]">
                <Radio className="h-4 w-4 shrink-0" />
                <span>{t.inspector.liveTitle}</span>
              </div>
              <Button
                variant="destructive"
                size="xs"
                onClick={() =>
                  sendIpcCommand({
                    type: 'stop_live_recording',
                    task_id: task.task_id,
                  })
                }
              >
                <Square className="h-3 w-3 fill-current" />
                {t.inspector.stopAndSave}
              </Button>
            </div>
            <div className="mt-2 grid grid-cols-2 gap-2 text-[11.5px]">
              <div className="rounded-[var(--radius-control)] bg-[var(--bg-surface)] px-2.5 py-1.5">
                <div className="text-[10.5px] text-[var(--fg-muted)]">
                  {t.inspector.liveElapsed}
                </div>
                <div className="num font-semibold text-[var(--fg-primary)]">
                  {formatDuration(task.recorded_duration_secs)}
                </div>
              </div>
              <div className="rounded-[var(--radius-control)] bg-[var(--bg-surface)] px-2.5 py-1.5">
                <div className="text-[10.5px] text-[var(--fg-muted)]">
                  {t.inspector.liveRecorded}
                </div>
                <div className="num font-semibold text-[var(--fg-primary)]">
                  {formatBytes(task.downloaded_bytes)}
                </div>
              </div>
            </div>
          </section>
        )}

        {/* Dynamic Segment Visualizer */}
        <SegmentBar task={task} />

        {/* Live Connection Table */}
        <ConnectionTable segments={task.segments} />

        {/* Quick Controls */}
        <section
          data-testid="inspector-quick-controls"
          className="space-y-2.5 rounded-[var(--radius-panel)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3"
        >
          <div className="text-[12px] font-semibold text-[var(--fg-primary)]">
            {t.inspector.controlsTitle}
          </div>

          <div className="flex items-center justify-between gap-2">
            <label className="flex items-center gap-2 text-[12px] text-[var(--fg-secondary)] cursor-pointer">
              <input
                type="checkbox"
                checked={limitEnabled}
                onChange={(e) => {
                  const next = e.target.checked;
                  setLimitEnabled(next);
                  applySpeedLimit(next, limitKbps);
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
                onChange={(e) => setLimitKbps(e.target.value)}
                className="num h-7 w-20 px-2 text-right text-[12px]"
              />
              <Button
                variant="secondary"
                size="xs"
                disabled={!limitEnabled}
                onClick={() => applySpeedLimit(limitEnabled, limitKbps)}
              >
                {t.inspector.applyLimit}
              </Button>
            </div>
          </div>

          <label className="flex items-center justify-between gap-2 text-[12px] text-[var(--fg-secondary)] cursor-pointer">
            <span>{t.inspector.ignoreQuotaLabel}</span>
            <input
              type="checkbox"
              checked={task.ignore_quota}
              onChange={(e) =>
                sendIpcCommand({
                  type: 'update_task_properties',
                  task_id: task.task_id,
                  ignore_quota: e.target.checked,
                })
              }
              className="h-3.5 w-3.5 rounded accent-[var(--accent-brand)] cursor-pointer"
            />
          </label>

          <div className="flex items-center justify-between gap-2">
            <label
              htmlFor="inspector-completion-action"
              className="text-[12px] text-[var(--fg-secondary)]"
            >
              {t.inspector.completionActionLabel}
            </label>
            <select
              id="inspector-completion-action"
              value={task.completion_action}
              onChange={(e) =>
                sendIpcCommand({
                  type: 'set_task_completion_action',
                  task_id: task.task_id,
                  action: e.target.value as TaskCompletionAction,
                })
              }
              className="h-7 rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 text-[12px] text-[var(--fg-primary)] focus:border-[var(--accent-brand)] focus:outline-none"
            >
              <option value="none">{t.inspector.actionNone}</option>
              <option value="open_file">{t.inspector.actionOpenFile}</option>
              <option value="reveal_in_folder">{t.inspector.actionRevealFolder}</option>
              <option value="exit_app">{t.inspector.actionExitApp}</option>
              <option value="sleep">{t.inspector.actionSleep}</option>
              <option value="shutdown">{t.inspector.actionShutdown}</option>
            </select>
          </div>
        </section>

        {/* Checksum Verification */}
        <ChecksumPanel task={task} />

        {/* Remote ZIP Preview */}
        <ZipPreviewPanel task={task} />

        {/* Metadata */}
        <section
          data-testid="inspector-metadata"
          className="space-y-2 rounded-[var(--radius-panel)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3 text-[11.5px]"
        >
          <div className="text-[12px] font-semibold text-[var(--fg-primary)]">
            {t.inspector.metadataTitle}
          </div>

          <div>
            <div className="mb-0.5 flex items-center justify-between text-[10.5px] text-[var(--fg-muted)]">
              <span>{t.inspector.urlLabel}</span>
              <button
                type="button"
                onClick={() => {
                  void navigator.clipboard?.writeText(task.url);
                  setCopiedUrl(true);
                  setTimeout(() => setCopiedUrl(false), 1500);
                }}
                className="inline-flex items-center gap-1 text-[var(--accent-brand)] hover:underline cursor-pointer"
              >
                {copiedUrl ? <Check className="h-3 w-3" /> : <Copy className="h-3 w-3" />}
                {copiedUrl ? t.inspector.copied : t.inspector.copyUrl}
              </button>
            </div>
            <div className="break-all rounded-[var(--radius-control)] bg-[var(--bg-surface)] px-2 py-1 text-[11px] text-[var(--fg-primary)] select-text">
              {task.url}
            </div>
          </div>

          <dl className="grid grid-cols-[88px_1fr] gap-x-2 gap-y-1.5">
            <dt className="text-[var(--fg-muted)]">{t.inspector.savePathLabel}</dt>
            <dd className="break-all text-[var(--fg-primary)] select-text">
              {task.output_path || '—'}
            </dd>
            <dt className="text-[var(--fg-muted)]">{t.inspector.categoryLabel}</dt>
            <dd className="text-[var(--fg-primary)]">{task.category || '—'}</dd>
            <dt className="text-[var(--fg-muted)]">{t.inspector.queueLabel}</dt>
            <dd className="text-[var(--fg-primary)]">{queueName}</dd>
            <dt className="text-[var(--fg-muted)]">{t.inspector.refererLabel}</dt>
            <dd className="break-all text-[var(--fg-secondary)] select-text">
              {task.referer || '—'}
            </dd>
            <dt className="text-[var(--fg-muted)]">{t.inspector.descriptionLabel}</dt>
            <dd className="text-[var(--fg-secondary)]">{task.description || '—'}</dd>
            <dt className="text-[var(--fg-muted)]">{t.inspector.createdAtLabel}</dt>
            <dd className="num text-[var(--fg-secondary)]">
              {formatLocalTimestamp(task.created_at)}
            </dd>
            <dt className="text-[var(--fg-muted)]">{t.inspector.lastAttemptLabel}</dt>
            <dd className="num text-[var(--fg-secondary)]">
              {formatLocalTimestamp(task.last_attempt_at)}
            </dd>
            <dt className="text-[var(--fg-muted)]">{t.inspector.retryCountLabel}</dt>
            <dd className="num text-[var(--fg-secondary)]">{task.retry_count}</dd>
          </dl>
        </section>
      </div>
    </aside>
  );
}
