import { useEffect, useRef, useState } from 'react';
import { ArrowDown, ArrowUp, GripVertical, RotateCcw } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { useI18n } from '@/i18n';
import type { TaskColumnId } from '@/stores/tablePrefs';
import { useUiStore } from '@/stores/ui';
import { getColumnLabel } from './columns';

export interface ColumnsPopoverProps {
  anchor?: { x: number; y: number } | null;
  onClose: () => void;
}

export function ColumnsPopover({ anchor, onClose }: ColumnsPopoverProps) {
  const { t } = useI18n();
  const panelRef = useRef<HTMLDivElement>(null);
  const [draggedId, setDraggedId] = useState<TaskColumnId | null>(null);

  const tableColumns = useUiStore((s) => s.tableColumns);
  const toggleColumnVisibility = useUiStore((s) => s.toggleColumnVisibility);
  const reorderColumns = useUiStore((s) => s.reorderColumns);
  const moveColumn = useUiStore((s) => s.moveColumn);
  const resetColumns = useUiStore((s) => s.resetColumns);

  const visibleCount = tableColumns.filter((c) => c.visible).length;

  useEffect(() => {
    const onMouseDown = (event: MouseEvent) => {
      if (panelRef.current && !panelRef.current.contains(event.target as Node)) {
        onClose();
      }
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.stopPropagation();
        onClose();
      }
    };
    window.addEventListener('mousedown', onMouseDown);
    window.addEventListener('keydown', onKeyDown);
    return () => {
      window.removeEventListener('mousedown', onMouseDown);
      window.removeEventListener('keydown', onKeyDown);
    };
  }, [onClose]);

  const positionStyle = anchor
    ? {
        position: 'fixed' as const,
        left: Math.min(anchor.x, Math.max(12, (typeof window !== 'undefined' ? window.innerWidth : 1024) - 284)),
        top: Math.min(anchor.y, Math.max(12, (typeof window !== 'undefined' ? window.innerHeight : 768) - 410)),
      }
    : undefined;

  return (
    <div
      ref={panelRef}
      role="dialog"
      aria-label={t.table.columnsTitle}
      data-testid="columns-popover"
      style={positionStyle}
      className={
        anchor
          ? 'z-50 w-68 rounded-[var(--radius-panel)] border border-[var(--border-strong)] bg-[var(--bg-elevated)] shadow-lg'
          : 'absolute right-4 top-10 z-40 w-68 rounded-[var(--radius-panel)] border border-[var(--border-strong)] bg-[var(--bg-elevated)] shadow-lg'
      }
    >
      <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-3 py-2">
        <span className="text-[12px] font-semibold text-[var(--fg-primary)]">
          {t.table.columnsTitle}
        </span>
        <Button
          variant="ghost"
          size="xs"
          onClick={resetColumns}
          className="h-6 px-1.5 text-[11px]"
        >
          <RotateCcw className="h-3 w-3" />
          {t.table.resetColumns}
        </Button>
      </div>

      <div className="max-h-80 overflow-y-auto p-1.5">
        {tableColumns.map((col, idx) => {
          const label = getColumnLabel(col.id, t);
          const disableUncheck = col.visible && visibleCount <= 1;
          return (
            <div
              key={col.id}
              draggable
              onDragStart={(e) => {
                setDraggedId(col.id);
                e.dataTransfer.effectAllowed = 'move';
                e.dataTransfer.setData('text/plain', col.id);
              }}
              onDragOver={(e) => {
                e.preventDefault();
                e.dataTransfer.dropEffect = 'move';
              }}
              onDrop={(e) => {
                e.preventDefault();
                const from = (e.dataTransfer.getData('text/plain') || draggedId) as TaskColumnId | null;
                if (from && from !== col.id) {
                  reorderColumns(from, col.id);
                }
                setDraggedId(null);
              }}
              onDragEnd={() => setDraggedId(null)}
              className="flex items-center justify-between gap-1.5 rounded-[var(--radius-control)] px-2 py-1 text-[12px] hover:bg-[var(--bg-hover)]"
            >
              <label className="flex min-w-0 flex-1 items-center gap-2 cursor-pointer">
                <GripVertical className="h-3.5 w-3.5 shrink-0 text-[var(--fg-muted)] cursor-grab" />
                <input
                  type="checkbox"
                  checked={col.visible}
                  disabled={disableUncheck}
                  onChange={() => toggleColumnVisibility(col.id)}
                  className="h-3.5 w-3.5 rounded accent-[var(--accent-brand)] cursor-pointer"
                />
                <span className="truncate text-[var(--fg-primary)]">{label}</span>
              </label>

              <div className="flex items-center gap-0.5">
                <span className="num mr-1 text-[10.5px] text-[var(--fg-muted)]">
                  {col.width}px
                </span>
                <button
                  type="button"
                  aria-label={`${t.topbar.moveUp} ${label}`}
                  disabled={idx === 0}
                  onClick={() => moveColumn(col.id, -1)}
                  className="flex h-5 w-5 items-center justify-center rounded text-[var(--fg-muted)] hover:bg-[var(--bg-muted)] hover:text-[var(--fg-primary)] disabled:opacity-30 cursor-pointer"
                >
                  <ArrowUp className="h-3 w-3" />
                </button>
                <button
                  type="button"
                  aria-label={`${t.topbar.moveDown} ${label}`}
                  disabled={idx === tableColumns.length - 1}
                  onClick={() => moveColumn(col.id, 1)}
                  className="flex h-5 w-5 items-center justify-center rounded text-[var(--fg-muted)] hover:bg-[var(--bg-muted)] hover:text-[var(--fg-primary)] disabled:opacity-30 cursor-pointer"
                >
                  <ArrowDown className="h-3 w-3" />
                </button>
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}
