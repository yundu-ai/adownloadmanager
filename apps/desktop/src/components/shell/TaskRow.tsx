import React from 'react';
import { Radio } from 'lucide-react';
import { Badge, type BadgeProps } from '@/components/ui/badge';
import { translateTaskStatus, useI18n } from '@/i18n';
import {
  computeTaskProgress,
  formatBytes,
  formatDuration,
  formatEta,
  formatSpeed,
  isActiveTaskStatus,
  isCompletedTaskStatus,
} from '@/lib/format';
import { cn } from '@/lib/utils';
import { useTasksStore } from '@/stores/tasks';

interface TaskRowProps {
  taskId: string;
  queueName: string;
  visibleOrder: string[];
}

function resolveStatusVariant(status: string): BadgeProps['variant'] {
  const s = status.toLowerCase();
  if (s.startsWith('recording')) return 'danger';
  if (isActiveTaskStatus(s)) return 'accent';
  if (isCompletedTaskStatus(s)) return 'success';
  if (s === 'quota_paused' || s === 'conflict') return 'warning';
  if (s.startsWith('failed')) return 'danger';
  return 'neutral';
}

function resolveProgressBarColor(status: string): string {
  const s = status.toLowerCase();
  if (s.startsWith('recording') || s.startsWith('failed')) return 'bg-[var(--status-danger)]';
  if (isCompletedTaskStatus(s)) return 'bg-[var(--status-success)]';
  if (s === 'quota_paused' || s === 'conflict') return 'bg-[var(--status-warning)]';
  return 'bg-[var(--accent-brand)]';
}

export const TaskRow = React.memo(function TaskRow({
  taskId,
  queueName,
  visibleOrder,
}: TaskRowProps) {
  const { t } = useI18n();
  // Fine-grained subscription: only this row re-renders when its own TaskProgress arrives.
  const task = useTasksStore((s) => s.byId[taskId]);
  const selected = useTasksStore((s) => s.selectedIds.includes(taskId));
  const selectOnly = useTasksStore((s) => s.selectOnly);
  const toggleSelect = useTasksStore((s) => s.toggleSelect);
  const selectRange = useTasksStore((s) => s.selectRange);

  if (!task) return null;

  const pct = computeTaskProgress(task.downloaded_bytes, task.total_bytes, task.status);
  const active = isActiveTaskStatus(task.status);
  const statusLabel = translateTaskStatus(task.status, t);

  const handleRowClick = (e: React.MouseEvent<HTMLTableRowElement>) => {
    if (e.shiftKey) {
      selectRange(taskId, visibleOrder);
    } else if (e.metaKey || e.ctrlKey) {
      toggleSelect(taskId);
    } else {
      selectOnly(taskId);
    }
  };

  return (
    <tr
      data-testid={`task-row-${task.task_id}`}
      data-selected={String(selected)}
      onClick={handleRowClick}
      style={{ height: 'var(--row-height)' }}
      className={cn(
        'border-b border-[var(--border-subtle)] transition-colors cursor-default',
        selected
          ? 'bg-[var(--accent-soft)]'
          : 'hover:bg-[var(--bg-hover)]',
      )}
    >
      <td className="w-9 px-3 text-center">
        <input
          type="checkbox"
          checked={selected}
          aria-label={`Select ${task.filename}`}
          onClick={(e) => e.stopPropagation()}
          onChange={() => toggleSelect(taskId)}
          className="h-3.5 w-3.5 rounded accent-[var(--accent-brand)] cursor-pointer"
        />
      </td>

      <td className="max-w-[260px] px-3">
        <div className="flex items-center gap-2 min-w-0">
          <span className="truncate font-medium text-[var(--fg-primary)]" title={task.filename}>
            {task.filename}
          </span>
          {task.is_live_recording && (
            <Badge variant="danger" className="shrink-0 px-1.5 py-0 text-[10px]">
              <Radio className="h-2.5 w-2.5" />
              {t.table.liveTag} {formatDuration(task.recorded_duration_secs)}
            </Badge>
          )}
        </div>
      </td>

      <td className="hidden px-3 text-[var(--fg-secondary)] md:table-cell">
        <span className="truncate">{task.category || '—'}</span>
      </td>

      <td className="hidden px-3 text-[var(--fg-secondary)] lg:table-cell">
        <span className="truncate text-[12px]">{queueName}</span>
      </td>

      <td className="num px-3 text-right text-[12px] text-[var(--fg-secondary)] whitespace-nowrap">
        {task.total_bytes != null
          ? formatBytes(task.total_bytes)
          : formatBytes(task.downloaded_bytes)}
      </td>

      <td className="w-40 px-3">
        <div className="flex items-center gap-2">
          <div className="h-1.5 flex-1 overflow-hidden rounded-full bg-[var(--bg-muted)]">
            <div
              className={cn(
                'h-full rounded-full transition-[width] duration-150',
                resolveProgressBarColor(task.status),
              )}
              style={{ width: `${pct}%` }}
            />
          </div>
          <span className="num w-9 text-right text-[11.5px] text-[var(--fg-secondary)]">
            {task.is_live_recording ? 'REC' : `${pct.toFixed(0)}%`}
          </span>
        </div>
      </td>

      <td className="num px-3 text-right text-[12px] whitespace-nowrap">
        <span className={active ? 'font-medium text-[var(--fg-primary)]' : 'text-[var(--fg-muted)]'}>
          {active ? formatSpeed(task.speed_bps) : '—'}
        </span>
      </td>

      <td className="num hidden px-3 text-right text-[12px] text-[var(--fg-secondary)] whitespace-nowrap xl:table-cell">
        {active ? formatEta(task.downloaded_bytes, task.total_bytes, task.speed_bps) : '—'}
      </td>

      <td className="px-3 text-right whitespace-nowrap">
        <Badge variant={resolveStatusVariant(task.status)}>{statusLabel}</Badge>
      </td>
    </tr>
  );
});
