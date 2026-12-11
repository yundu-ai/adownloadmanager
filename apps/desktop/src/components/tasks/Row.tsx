import React from 'react';
import { Radio, RefreshCw } from 'lucide-react';
import { Badge, type BadgeProps } from '@/components/ui/badge';
import { translateTaskStatus, useI18n } from '@/i18n';
import { sendIpcCommand } from '@/ipc/dispatch';
import type { QueueDto } from '@/ipc/types';
import {
  computeTaskProgress,
  formatBytes,
  formatDuration,
  formatEta,
  formatLocalTimestamp,
  formatSpeed,
  isActiveTaskStatus,
  isCompletedTaskStatus,
} from '@/lib/format';
import { launchProgressWindow } from '@/stores/windows';
import { clearActiveDraggedTaskIds, writeTaskDragPayload } from '@/lib/taskDrag';
import { cn } from '@/lib/utils';
import type { TaskColumnConfig } from '@/stores/tablePrefs';
import { useTasksStore } from '@/stores/tasks';

export interface TaskRowProps {
  taskId: string;
  queueMap: Map<string, QueueDto>;
  visibleColumns: TaskColumnConfig[];
  visibleOrder: string[];
  onContextMenuRequest: (x: number, y: number, taskId: string) => void;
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
  queueMap,
  visibleColumns,
  visibleOrder,
  onContextMenuRequest,
}: TaskRowProps) {
  const { t } = useI18n();
  // Fine-grained subscription: only this row re-renders when its own TaskProgress arrives.
  const task = useTasksStore((s) => s.byId[taskId]);
  const selected = useTasksStore((s) => s.selectedIds.includes(taskId));
  const selectOnly = useTasksStore((s) => s.selectOnly);
  const toggleSelect = useTasksStore((s) => s.toggleSelect);
  const selectRange = useTasksStore((s) => s.selectRange);
  const setActiveInspector = useTasksStore((s) => s.setActiveInspector);

  if (!task) return null;

  const queue = queueMap.get(task.queue_id);

  const pct = computeTaskProgress(task.downloaded_bytes, task.total_bytes, task.status);
  const active = isActiveTaskStatus(task.status);
  const completed = isCompletedTaskStatus(task.status);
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

  const handleRowDoubleClick = () => {
    if (completed) {
      sendIpcCommand({ type: 'open_task_file', task_id: taskId });
    } else {
      setActiveInspector(taskId);
      void launchProgressWindow(taskId);
    }
  };

  const handleContextMenu = (e: React.MouseEvent<HTMLTableRowElement>) => {
    e.preventDefault();
    onContextMenuRequest(e.clientX, e.clientY, taskId);
  };

  const handleDragStart = (e: React.DragEvent<HTMLTableRowElement>) => {
    const currentSelected = useTasksStore.getState().selectedIds;
    const draggedIds =
      currentSelected.includes(taskId) && currentSelected.length > 0
        ? currentSelected
        : [taskId];
    writeTaskDragPayload(e.dataTransfer, draggedIds);
  };

  const handleDragEnd = () => {
    clearActiveDraggedTaskIds();
  };

  const renderCell = (col: TaskColumnConfig) => {
    switch (col.id) {
      case 'filename':
        return (
          <td key={col.id} className="truncate px-3">
            <div className="flex min-w-0 items-center gap-1.5">
              <span
                className="truncate font-medium text-[var(--fg-primary)]"
                title={task.filename}
              >
                {task.filename}
              </span>
              {task.is_live_recording && (
                <Badge variant="danger" className="shrink-0 px-1.5 py-0 text-[10px]">
                  <Radio className="h-2.5 w-2.5" />
                  {t.table.liveTag} {formatDuration(task.recorded_duration_secs)}
                </Badge>
              )}
              {task.awaiting_address_refresh && (
                <Badge variant="warning" className="shrink-0 px-1.5 py-0 text-[10px]">
                  <RefreshCw className="h-2.5 w-2.5" />
                  {t.table.refreshingTag}
                </Badge>
              )}
            </div>
          </td>
        );

      case 'category':
        return (
          <td key={col.id} className="truncate px-3 text-[var(--fg-secondary)]">
            <span className="truncate" title={task.category}>
              {task.category || '—'}
            </span>
          </td>
        );

      case 'queue': {
        const isSync = queue?.queue_type === 'sync';
        const qName = queue?.name ?? task.queue_id;
        return (
          <td key={col.id} className="truncate px-3">
            <div className="flex min-w-0 items-center gap-1.5">
              <Badge
                variant={isSync ? 'accent' : 'neutral'}
                className="shrink-0 px-1.5 py-0 text-[10px]"
              >
                {isSync ? t.nav.syncQueueBadge : t.nav.downloadQueueBadge}
              </Badge>
              <span
                className="truncate text-[12px] text-[var(--fg-secondary)]"
                title={qName}
              >
                {qName}
              </span>
            </div>
          </td>
        );
      }

      case 'size':
        return (
          <td
            key={col.id}
            className="num truncate px-3 text-right text-[12px] text-[var(--fg-secondary)]"
          >
            {completed && task.total_bytes != null
              ? formatBytes(task.total_bytes)
              : task.total_bytes != null
                ? `${formatBytes(task.downloaded_bytes)} / ${formatBytes(task.total_bytes)}`
                : formatBytes(task.downloaded_bytes)}
          </td>
        );

      case 'progress':
        return (
          <td key={col.id} className="px-3">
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
              <span className="num w-9 shrink-0 text-right text-[11.5px] text-[var(--fg-secondary)]">
                {task.is_live_recording ? 'REC' : `${pct.toFixed(0)}%`}
              </span>
            </div>
          </td>
        );

      case 'speed':
        return (
          <td key={col.id} className="num truncate px-3 text-right text-[12px]">
            {active ? (
              <span className="font-medium text-[var(--fg-primary)]">
                {formatSpeed(task.speed_bps)}
                {(task.active_workers > 0 || task.total_splits > 0) && (
                  <span className="ml-1 text-[10.5px] font-normal text-[var(--fg-muted)]">
                    {task.active_workers}w/{task.total_splits}s
                  </span>
                )}
              </span>
            ) : (
              <span className="text-[var(--fg-muted)]">—</span>
            )}
          </td>
        );

      case 'eta':
        return (
          <td
            key={col.id}
            className="num truncate px-3 text-right text-[12px] text-[var(--fg-secondary)]"
          >
            {active ? formatEta(task.downloaded_bytes, task.total_bytes, task.speed_bps) : '—'}
          </td>
        );

      case 'status':
        return (
          <td key={col.id} className="truncate px-3 text-right">
            <Badge variant={resolveStatusVariant(task.status)}>{statusLabel}</Badge>
          </td>
        );

      case 'created_at':
        return (
          <td
            key={col.id}
            className="num truncate px-3 text-right text-[11.5px] text-[var(--fg-secondary)]"
          >
            {formatLocalTimestamp(task.created_at)}
          </td>
        );

      case 'last_attempt_at':
        return (
          <td
            key={col.id}
            className="num truncate px-3 text-right text-[11.5px] text-[var(--fg-secondary)]"
          >
            {formatLocalTimestamp(task.last_attempt_at)}
          </td>
        );

      case 'save_path':
        return (
          <td
            key={col.id}
            className="truncate px-3 text-[11.5px] text-[var(--fg-secondary)]"
            title={task.output_path}
          >
            {task.output_path || '—'}
          </td>
        );

      case 'referer':
        return (
          <td
            key={col.id}
            className="truncate px-3 text-[11.5px] text-[var(--fg-secondary)]"
            title={task.referer ?? ''}
          >
            {task.referer || '—'}
          </td>
        );

      case 'description':
        return (
          <td
            key={col.id}
            className="truncate px-3 text-[11.5px] text-[var(--fg-secondary)]"
            title={task.description ?? ''}
          >
            {task.description || '—'}
          </td>
        );
    }
  };

  return (
    <tr
      data-testid={`task-row-${task.task_id}`}
      data-selected={String(selected)}
      draggable
      onDragStart={handleDragStart}
      onDragEnd={handleDragEnd}
      onClick={handleRowClick}
      onDoubleClick={handleRowDoubleClick}
      onContextMenu={handleContextMenu}
      style={{ height: 'var(--row-height)' }}
      className={cn(
        'border-b border-[var(--border-subtle)] transition-colors cursor-default',
        selected ? 'bg-[var(--accent-soft)]' : 'hover:bg-[var(--bg-hover)]',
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
      {visibleColumns.map((col) => renderCell(col))}
    </tr>
  );
});
