import { useEffect, useRef } from 'react';
import { useGSAP } from '@gsap/react';
import gsap from 'gsap';
import {
  CheckCircle2,
  ExternalLink,
  FileUp,
  FolderOpen,
  GripVertical,
  ShieldAlert,
  ShieldCheck,
  X,
} from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { useI18n } from '@/i18n';
import { sendIpcCommand } from '@/ipc/dispatch';
import { formatBytes } from '@/lib/format';
import {
  buildLocalFileUrl,
  guessMimeTypeFromFilename,
} from '@/lib/linkExtract';
import {
  closeCurrentWindow,
  openFileWithSystem,
  setWindowTitle,
  startFileDrag,
} from '@/lib/tauriBridge';
import { useTasksStore } from '@/stores/tasks';
import { shouldReduceMotion, useUiStore } from '@/stores/ui';

gsap.registerPlugin(useGSAP);

export interface CompleteWindowProps {
  taskId: string;
  standalone?: boolean;
  onClose?: () => void;
}

export function CompleteWindow({
  taskId,
  standalone = false,
  onClose,
}: CompleteWindowProps) {
  const { t } = useI18n();
  const rootRef = useRef<HTMLDivElement>(null);
  const task = useTasksStore((s) => s.byId[taskId]);
  const reducedMotion = useUiStore((s) => s.reducedMotion);
  const showCompleteWindow = useUiStore((s) => s.showCompleteWindow);
  const setShowCompleteWindow = useUiStore((s) => s.setShowCompleteWindow);

  useEffect(() => {
    if (!standalone || !task) return;
    void setWindowTitle(`${t.windows.completeTitle} — ${task.filename}`);
  }, [standalone, task, t]);

  useGSAP(
    () => {
      if (!rootRef.current || shouldReduceMotion(reducedMotion)) return;
      gsap.fromTo(
        rootRef.current,
        { opacity: 0.85, y: 8, scale: 0.99 },
        {
          opacity: 1,
          y: 0,
          scale: 1,
          duration: 0.18,
          ease: 'power2.out',
          clearProps: 'transform,opacity',
        },
      );
    },
    { scope: rootRef, dependencies: [taskId, reducedMotion] },
  );

  const handleClose = () => {
    onClose?.();
    if (standalone) {
      void closeCurrentWindow();
    }
  };

  if (!task) {
    return (
      <div
        data-testid="complete-window-empty"
        className="flex h-full w-full flex-col items-center justify-center gap-3 bg-[var(--bg-surface)] p-6 text-[12.5px] text-[var(--fg-secondary)]"
      >
        <span>{t.windows.completeNotFound}</span>
        <Button variant="outline" size="xs" onClick={handleClose}>
          {t.windows.closeWindow}
        </Button>
      </div>
    );
  }

  const finalSize = task.total_bytes ?? task.downloaded_bytes;
  const checksumStatus = (task.checksum_status ?? '').toLowerCase();
  const checksumBadge = (() => {
    if (checksumStatus === 'verified' || checksumStatus === 'match') {
      return {
        variant: 'success' as const,
        icon: <ShieldCheck className="h-3 w-3" />,
        label: t.inspector.checksumVerified,
      };
    }
    if (checksumStatus === 'mismatch') {
      return {
        variant: 'danger' as const,
        icon: <ShieldAlert className="h-3 w-3" />,
        label: t.inspector.checksumMismatch,
      };
    }
    if (task.actual_checksum) {
      return {
        variant: 'accent' as const,
        icon: <ShieldCheck className="h-3 w-3" />,
        label: t.inspector.checksumComputed,
      };
    }
    return {
      variant: 'neutral' as const,
      icon: null,
      label: t.windows.checksumUnverified,
    };
  })();

  const handleDragStart = (e: React.DragEvent<HTMLDivElement>) => {
    const fileUrl = buildLocalFileUrl(task.output_path);
    const mime = guessMimeTypeFromFilename(task.filename);
    if (e.dataTransfer) {
      e.dataTransfer.effectAllowed = 'copyMove';
      e.dataTransfer.setData('DownloadURL', `${mime}:${task.filename}:${fileUrl}`);
      e.dataTransfer.setData('text/uri-list', fileUrl);
      e.dataTransfer.setData('text/plain', task.output_path);
    }
    void startFileDrag(task.output_path);
  };

  return (
    <div
      ref={rootRef}
      data-testid="complete-window"
      className="flex h-full w-full flex-col overflow-hidden bg-[var(--bg-surface)] text-[var(--fg-primary)]"
    >
      {/* Header */}
      <div className="flex shrink-0 items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-4 py-2.5">
        <div className="flex items-center gap-2">
          <CheckCircle2 className="h-4.5 w-4.5 shrink-0 text-[var(--status-success)]" />
          <div>
            <h1 className="text-[13.5px] font-semibold leading-tight">
              {t.windows.completeTitle}
            </h1>
            <p className="text-[11px] text-[var(--fg-muted)]">{t.windows.completeSubtitle}</p>
          </div>
        </div>
        {onClose && (
          <Button
            variant="ghost"
            size="icon"
            aria-label={t.windows.closeWindow}
            onClick={handleClose}
          >
            <X className="h-4 w-4" />
          </Button>
        )}
      </div>

      {/* Body */}
      <div className="min-h-0 flex-1 space-y-3 overflow-y-auto p-4 text-[12px]">
        <div className="space-y-2 rounded-[var(--radius-panel)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span
              className="truncate text-[13px] font-semibold text-[var(--fg-primary)]"
              title={task.filename}
            >
              {task.filename}
            </span>
            <div className="flex items-center gap-1.5">
              <Badge variant="neutral" className="num">
                {formatBytes(finalSize)}
              </Badge>
              {task.category && <Badge variant="neutral">{task.category}</Badge>}
              <Badge variant={checksumBadge.variant} className="gap-1">
                {checksumBadge.icon}
                {checksumBadge.label}
              </Badge>
            </div>
          </div>

          <div
            className="break-all rounded-[var(--radius-control)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-[11px] text-[var(--fg-secondary)] select-text"
            title={task.output_path}
          >
            {task.output_path}
          </div>
        </div>

        {/* Draggable File Handle Chip */}
        <div
          draggable
          data-testid="complete-file-drag-handle"
          onDragStart={handleDragStart}
          title={t.windows.dragHandleHint}
          className="flex items-center justify-between gap-2 rounded-[var(--radius-panel)] border border-dashed border-[var(--accent-brand)]/60 bg-[var(--accent-soft)] px-3 py-2 text-[var(--accent-brand)] transition-colors hover:border-[var(--accent-brand)] cursor-grab active:cursor-grabbing"
        >
          <div className="flex min-w-0 items-center gap-2">
            <GripVertical className="h-4 w-4 shrink-0 opacity-75" />
            <FileUp className="h-4 w-4 shrink-0" />
            <div className="min-w-0">
              <div className="truncate text-[12px] font-semibold">{task.filename}</div>
              <div className="truncate text-[10.5px] opacity-85">
                {t.windows.dragHandleHint}
              </div>
            </div>
          </div>
          <span className="shrink-0 rounded bg-[var(--bg-surface)]/80 px-1.5 py-0.5 text-[10px] font-medium">
            {t.windows.dragHandleTitle}
          </span>
        </div>

        {/* Quick Actions */}
        <div className="flex flex-wrap items-center gap-2">
          <Button
            variant="primary"
            size="sm"
            onClick={() =>
              sendIpcCommand({ type: 'open_task_file', task_id: task.task_id })
            }
          >
            <ExternalLink className="h-3.5 w-3.5" />
            {t.windows.openFile}
          </Button>
          <Button
            variant="secondary"
            size="sm"
            onClick={() => void openFileWithSystem(task.output_path)}
          >
            {t.windows.openWith}
          </Button>
          <Button
            variant="outline"
            size="sm"
            onClick={() =>
              sendIpcCommand({ type: 'reveal_task_in_folder', task_id: task.task_id })
            }
          >
            <FolderOpen className="h-3.5 w-3.5" />
            {t.windows.revealInFolder}
          </Button>
        </div>
      </div>

      {/* Footer */}
      <div className="flex shrink-0 items-center justify-between gap-2 border-t border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-4 py-2">
        <label className="flex items-center gap-2 text-[11.5px] text-[var(--fg-secondary)] cursor-pointer">
          <input
            type="checkbox"
            checked={showCompleteWindow}
            onChange={(e) => setShowCompleteWindow(e.target.checked)}
            className="h-3.5 w-3.5 rounded accent-[var(--accent-brand)] cursor-pointer"
          />
          <span>{t.windows.showCompleteWindowLabel}</span>
        </label>
        <Button variant="ghost" size="xs" onClick={handleClose}>
          {t.windows.closeWindow}
        </Button>
      </div>
    </div>
  );
}
