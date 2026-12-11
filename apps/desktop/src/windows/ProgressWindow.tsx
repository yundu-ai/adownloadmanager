import { useEffect, useRef, useState } from 'react';
import { useGSAP } from '@gsap/react';
import gsap from 'gsap';
import {
  ChevronDown,
  ChevronRight,
  FolderOpen,
  Maximize2,
  Minimize2,
  Pause,
  Pin,
  PinOff,
  Play,
  X,
} from 'lucide-react';
import { ConnectionTable } from '@/components/inspector/ConnectionTable';
import { SegmentBar } from '@/components/inspector/SegmentBar';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { translateTaskStatus, useI18n } from '@/i18n';
import { sendIpcCommand } from '@/ipc/dispatch';
import {
  computeTaskProgress,
  formatBytes,
  formatEta,
  formatSpeed,
  isActiveTaskStatus,
  isCompletedTaskStatus,
} from '@/lib/format';
import {
  closeCurrentWindow,
  setAlwaysOnTop,
  setWindowTitle,
} from '@/lib/tauriBridge';
import { cn } from '@/lib/utils';
import { useTasksStore } from '@/stores/tasks';
import { shouldReduceMotion, useUiStore } from '@/stores/ui';
import { LiveRecordingBanner, ProgressControlsCard } from './progress/ControlsCard';

gsap.registerPlugin(useGSAP);

export interface ProgressWindowProps {
  taskId: string;
  standalone?: boolean;
  minimized?: boolean;
  onToggleMinimize?: () => void;
  onClose?: () => void;
}

export function ProgressWindow({
  taskId,
  standalone = false,
  minimized = false,
  onToggleMinimize,
  onClose,
}: ProgressWindowProps) {
  const { t } = useI18n();
  const rootRef = useRef<HTMLDivElement>(null);
  const task = useTasksStore((s) => s.byId[taskId]);
  const reducedMotion = useUiStore((s) => s.reducedMotion);

  const [alwaysOnTop, setAlwaysOnTopState] = useState(false);
  const [detailsOpen, setDetailsOpen] = useState(true);
  const [limitEnabled, setLimitEnabled] = useState(false);
  const [limitKbps, setLimitKbps] = useState('512');

  useEffect(() => {
    if (!task) return;
    const hasLimit = Boolean(task.speed_limit_bps && task.speed_limit_bps > 0);
    setLimitEnabled(hasLimit);
    setLimitKbps(
      hasLimit && task.speed_limit_bps
        ? String(Math.max(1, Math.round(task.speed_limit_bps / 1024)))
        : '512',
    );
  }, [task?.task_id, task?.speed_limit_bps]);

  const pct = task
    ? computeTaskProgress(task.downloaded_bytes, task.total_bytes, task.status)
    : 0;
  const isLive = Boolean(
    task && (task.is_live_recording || task.status.toLowerCase().startsWith('recording')),
  );

  // Dynamically update native window title (`{pct}% — {filename}` or `LIVE — {filename}`).
  useEffect(() => {
    if (!task || !standalone) return;
    const title = isLive
      ? `LIVE — ${task.filename}`
      : `${Math.round(pct)}% — ${task.filename}`;
    void setWindowTitle(title);
  }, [standalone, task?.filename, isLive, Math.round(pct)]);

  useGSAP(
    () => {
      if (!rootRef.current || shouldReduceMotion(reducedMotion)) return;
      gsap.fromTo(
        rootRef.current,
        { opacity: 0.86, y: 6 },
        { opacity: 1, y: 0, duration: 0.16, ease: 'power2.out', clearProps: 'transform,opacity' },
      );
    },
    { scope: rootRef, dependencies: [taskId, minimized, reducedMotion] },
  );

  const handleClose = () => {
    onClose?.();
    if (standalone) {
      void closeCurrentWindow();
    }
  };

  const handleToggleAlwaysOnTop = () => {
    const next = !alwaysOnTop;
    setAlwaysOnTopState(next);
    void setAlwaysOnTop(next);
  };

  const applySpeedLimit = (nextEnabled: boolean, rawKbps: string) => {
    if (!task) return;
    const parsed = Math.max(0, Math.floor(Number(rawKbps) || 0));
    sendIpcCommand({
      type: 'set_task_speed_limit',
      task_id: task.task_id,
      rate_bps: nextEnabled && parsed > 0 ? parsed * 1024 : null,
    });
  };

  if (!task) {
    return (
      <div
        data-testid="progress-window-empty"
        className="flex h-full w-full flex-col items-center justify-center gap-3 bg-[var(--bg-surface)] p-6 text-[12.5px] text-[var(--fg-secondary)]"
      >
        <span>{t.windows.progressNotFound}</span>
        <Button variant="outline" size="xs" onClick={handleClose}>
          {t.windows.closeWindow}
        </Button>
      </div>
    );
  }

  const active = isActiveTaskStatus(task.status);
  const completed = isCompletedTaskStatus(task.status);
  const resumable = !isLive && task.total_bytes != null && task.total_bytes > 0;

  if (!standalone && minimized) {
    return (
      <div
        ref={rootRef}
        data-testid="progress-window-minimized"
        className="flex items-center gap-2.5 rounded-full border border-[var(--border-strong)] bg-[var(--bg-elevated)] px-3.5 py-2 text-[12px] shadow-xl"
      >
        <span className="num font-semibold text-[var(--accent-brand)]">
          {isLive ? 'LIVE' : `${Math.round(pct)}%`}
        </span>
        <span className="max-w-44 truncate font-medium text-[var(--fg-primary)]">
          {task.filename}
        </span>
        <span className="num text-[11px] text-[var(--fg-muted)]">
          {formatSpeed(task.speed_bps)}
        </span>
        {onToggleMinimize && (
          <Button
            variant="ghost"
            size="icon"
            aria-label={t.windows.expandWindow}
            title={t.windows.expandWindow}
            onClick={onToggleMinimize}
          >
            <Maximize2 className="h-3.5 w-3.5" />
          </Button>
        )}
        <Button variant="ghost" size="icon" aria-label={t.windows.closeWindow} onClick={handleClose}>
          <X className="h-3.5 w-3.5" />
        </Button>
      </div>
    );
  }

  return (
    <div
      ref={rootRef}
      data-testid="progress-window"
      className="flex h-full w-full flex-col overflow-hidden bg-[var(--bg-surface)] text-[var(--fg-primary)]"
    >
      <div className="flex shrink-0 items-start justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-4 py-2.5">
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-2">
            <h1 className="truncate text-[13.5px] font-semibold" title={task.filename}>
              {task.filename}
            </h1>
            <Badge variant={isLive ? 'danger' : completed ? 'success' : 'accent'}>
              {translateTaskStatus(task.status, t)}
            </Badge>
            <Badge variant={resumable ? 'success' : 'neutral'} className="text-[10px]">
              {resumable ? t.windows.resumableYes : t.windows.resumableUnknown}
            </Badge>
          </div>
          <div className="mt-0.5 truncate text-[11px] text-[var(--fg-muted)]" title={task.url}>
            {task.url}
          </div>
        </div>

        <div className="flex shrink-0 items-center gap-1">
          <Button
            variant={alwaysOnTop ? 'primary' : 'ghost'}
            size="icon"
            aria-label={alwaysOnTop ? t.windows.unpinTop : t.windows.pinTop}
            title={alwaysOnTop ? t.windows.unpinTop : t.windows.pinTop}
            onClick={handleToggleAlwaysOnTop}
          >
            {alwaysOnTop ? <PinOff className="h-3.5 w-3.5" /> : <Pin className="h-3.5 w-3.5" />}
          </Button>
          {onToggleMinimize && !standalone && (
            <Button
              variant="ghost"
              size="icon"
              aria-label={t.windows.minimizeWindow}
              title={t.windows.minimizeWindow}
              onClick={onToggleMinimize}
            >
              <Minimize2 className="h-3.5 w-3.5" />
            </Button>
          )}
          {onClose && (
            <Button variant="ghost" size="icon" aria-label={t.windows.closeWindow} onClick={handleClose}>
              <X className="h-4 w-4" />
            </Button>
          )}
        </div>
      </div>

      <div className="min-h-0 flex-1 space-y-3 overflow-y-auto p-4 text-[12px]">
        {isLive && <LiveRecordingBanner task={task} />}

        <section className="space-y-2 rounded-[var(--radius-panel)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3">
          <div className="flex items-center justify-between">
            <span className="font-medium text-[var(--fg-secondary)]">
              {t.windows.progressTitle}
            </span>
            <span className="num text-[13px] font-semibold text-[var(--accent-brand)]">
              {isLive ? 'LIVE' : `${pct.toFixed(1)}%`}
            </span>
          </div>

          <div className="h-2.5 w-full overflow-hidden rounded-full bg-[var(--bg-muted)]">
            <div
              className={cn(
                'h-full rounded-full transition-[width] duration-150',
                isLive
                  ? 'bg-[var(--status-danger)]'
                  : completed
                    ? 'bg-[var(--status-success)]'
                    : 'bg-[var(--accent-brand)]',
              )}
              style={{ width: `${isLive ? 100 : pct}%` }}
            />
          </div>

          <div className="grid grid-cols-3 gap-2 pt-1 text-[11.5px]">
            <div>
              <div className="text-[10.5px] text-[var(--fg-muted)]">{t.windows.speedLabel}</div>
              <div className="num font-semibold">{formatSpeed(task.speed_bps)}</div>
            </div>
            <div>
              <div className="text-[10.5px] text-[var(--fg-muted)]">{t.windows.etaLabel}</div>
              <div className="num font-semibold">
                {active ? formatEta(task.downloaded_bytes, task.total_bytes, task.speed_bps) : '—'}
              </div>
            </div>
            <div>
              <div className="text-[10.5px] text-[var(--fg-muted)]">{t.windows.sizeLabel}</div>
              <div className="num font-semibold">
                {task.total_bytes != null
                  ? `${formatBytes(task.downloaded_bytes)} / ${formatBytes(task.total_bytes)}`
                  : formatBytes(task.downloaded_bytes)}
              </div>
            </div>
          </div>
        </section>

        <SegmentBar task={task} />

        <ProgressControlsCard
          task={task}
          limitEnabled={limitEnabled}
          limitKbps={limitKbps}
          onChangeLimitEnabled={setLimitEnabled}
          onChangeLimitKbps={setLimitKbps}
          onApplyLimit={applySpeedLimit}
        />

        <div className="space-y-2">
          <Button
            variant="ghost"
            size="xs"
            aria-expanded={detailsOpen}
            onClick={() => setDetailsOpen((open) => !open)}
            className="px-1.5 text-[var(--fg-secondary)]"
          >
            {detailsOpen ? (
              <ChevronDown className="h-3.5 w-3.5" />
            ) : (
              <ChevronRight className="h-3.5 w-3.5" />
            )}
            <span>{detailsOpen ? t.windows.hideDetails : t.windows.showDetails}</span>
          </Button>
          {detailsOpen && <ConnectionTable segments={task.segments} />}
        </div>
      </div>

      <div className="flex shrink-0 items-center justify-between gap-2 border-t border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-4 py-2.5">
        <div className="flex items-center gap-2">
          {active ? (
            <Button
              variant="secondary"
              size="sm"
              onClick={() => sendIpcCommand({ type: 'cancel_task', task_id: task.task_id })}
            >
              <Pause className="h-3.5 w-3.5" />
              {t.windows.pauseTask}
            </Button>
          ) : !completed ? (
            <Button
              variant="primary"
              size="sm"
              onClick={() => sendIpcCommand({ type: 'resume_task', task_id: task.task_id })}
            >
              <Play className="h-3.5 w-3.5" />
              {t.windows.resumeTask}
            </Button>
          ) : (
            <>
              <Button
                variant="primary"
                size="sm"
                onClick={() => sendIpcCommand({ type: 'open_task_file', task_id: task.task_id })}
              >
                <FolderOpen className="h-3.5 w-3.5" />
                {t.windows.openFile}
              </Button>
              <Button
                variant="secondary"
                size="sm"
                onClick={() => sendIpcCommand({ type: 'reveal_task_in_folder', task_id: task.task_id })}
              >
                {t.windows.revealInFolder}
              </Button>
            </>
          )}
        </div>

        <Button
          variant="ghost"
          size="sm"
          onClick={() => {
            if (active) {
              sendIpcCommand({ type: 'cancel_task', task_id: task.task_id });
            }
            handleClose();
          }}
        >
          {active ? t.windows.cancelTask : t.windows.closeWindow}
        </Button>
      </div>
    </div>
  );
}
