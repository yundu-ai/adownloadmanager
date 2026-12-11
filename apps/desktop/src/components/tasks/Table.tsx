import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  ArrowDown,
  ArrowDownToLine,
  ArrowUp,
  Columns3,
  Plus,
  RefreshCw,
  SearchX,
  WifiOff,
} from 'lucide-react';
import { useShallow } from 'zustand/react/shallow';
import { Button } from '@/components/ui/button';
import { useI18n } from '@/i18n';
import { getSharedWsClient } from '@/ipc/dispatch';
import type { QueueDto } from '@/ipc/types';
import { cn } from '@/lib/utils';
import { useConnectionStore } from '@/stores/connection';
import { useDialogsStore } from '@/stores/dialogs';
import { useQueuesStore } from '@/stores/queues';
import { TASK_COLUMN_MAP, type TaskColumnId } from '@/stores/tablePrefs';
import { selectFilteredTaskIds, useTasksStore } from '@/stores/tasks';
import { useUiStore } from '@/stores/ui';
import { getColumnLabel } from './columns';
import { ColumnsPopover } from './ColumnsPopover';
import { TaskContextMenu } from './ContextMenu';
import { TaskRow } from './Row';

function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  return (
    tag === 'INPUT' ||
    tag === 'TEXTAREA' ||
    tag === 'SELECT' ||
    target.isContentEditable
  );
}

export function TaskTable() {
  const { t } = useI18n();
  const [columnsMenuOpen, setColumnsMenuOpen] = useState(false);
  const [columnsAnchor, setColumnsAnchor] = useState<{ x: number; y: number } | null>(null);
  const [dragColId, setDragColId] = useState<TaskColumnId | null>(null);
  const [dropColId, setDropColId] = useState<TaskColumnId | null>(null);
  const [contextMenu, setContextMenu] = useState<{ x: number; y: number } | null>(null);

  const statusFilter = useTasksStore((s) => s.statusFilter);
  const categoryFilter = useTasksStore((s) => s.categoryFilter);
  const queueFilter = useTasksStore((s) => s.queueFilter);
  const searchQuery = useTasksStore((s) => s.searchQuery);
  const sortBy = useTasksStore((s) => s.sortBy);
  const sortDir = useTasksStore((s) => s.sortDir);
  const selectedIds = useTasksStore((s) => s.selectedIds);
  const setSort = useTasksStore((s) => s.setSort);
  const selectAll = useTasksStore((s) => s.selectAll);
  const clearSelection = useTasksStore((s) => s.clearSelection);
  const selectOnly = useTasksStore((s) => s.selectOnly);
  const setActiveInspector = useTasksStore((s) => s.setActiveInspector);
  const setSearchQuery = useTasksStore((s) => s.setSearchQuery);
  const setStatusFilter = useTasksStore((s) => s.setStatusFilter);

  const visibleIds = useTasksStore(useShallow((s) => selectFilteredTaskIds(s)));
  const tableColumns = useUiStore((s) => s.tableColumns);
  const setColumnWidth = useUiStore((s) => s.setColumnWidth);
  const reorderColumns = useUiStore((s) => s.reorderColumns);
  const openAddDownload = useDialogsStore((s) => s.openAddDownload);
  const openDeleteConfirm = useDialogsStore((s) => s.openDeleteConfirm);

  const queues = useQueuesStore((s) => s.queues);
  const connStatus = useConnectionStore((s) => s.status);
  const connError = useConnectionStore((s) => s.error);

  const visibleColumns = useMemo(
    () => tableColumns.filter((c) => c.visible),
    [tableColumns],
  );

  const queueMap = useMemo(() => {
    const map = new Map<string, QueueDto>();
    for (const q of queues) {
      map.set(q.queue_id, q);
    }
    return map;
  }, [queues]);

  const contextHeading = useMemo(() => {
    if (categoryFilter) return categoryFilter;
    if (queueFilter) return queueMap.get(queueFilter)?.name ?? queueFilter;
    switch (statusFilter) {
      case 'downloading':
        return t.nav.downloading;
      case 'queued':
        return t.nav.queued;
      case 'completed':
        return t.nav.completed;
      case 'paused_failed':
        return t.nav.pausedFailed;
      default:
        return t.nav.all;
    }
  }, [categoryFilter, queueFilter, queueMap, statusFilter, t]);

  // Keyboard shortcuts: Ctrl/Cmd+A select all, Delete trigger confirm modal, Escape dismiss.
  useEffect(() => {
    const hasOpenDialog = () => {
      const d = useDialogsStore.getState();
      return (
        d.addDownloadOpen ||
        d.addMediaOpen ||
        d.clipboardImportOpen ||
        d.batchIoOpen ||
        d.propertiesTaskId !== null ||
        d.batchSaveDirTaskIds !== null ||
        d.deleteConfirmTaskIds !== null ||
        useQueuesStore.getState().duplicatePrompts.length > 0
      );
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (isEditableTarget(e.target) || hasOpenDialog()) return;
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'a') {
        if (visibleIds.length > 0) {
          e.preventDefault();
          selectAll(visibleIds);
        }
        return;
      }
      if (e.key === 'Delete') {
        const curSelected = useTasksStore.getState().selectedIds;
        if (curSelected.length > 0) {
          e.preventDefault();
          openDeleteConfirm(curSelected);
        }
        return;
      }
      if (e.key === 'Escape') {
        if (contextMenu) {
          setContextMenu(null);
        } else if (columnsMenuOpen) {
          setColumnsMenuOpen(false);
        } else if (useTasksStore.getState().activeInspectorId) {
          setActiveInspector(null);
        }
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [columnsMenuOpen, contextMenu, openDeleteConfirm, selectAll, setActiveInspector, visibleIds]);

  const handleRowContextMenu = useCallback(
    (x: number, y: number, taskId: string) => {
      const currentSelected = useTasksStore.getState().selectedIds;
      if (!currentSelected.includes(taskId)) {
        selectOnly(taskId);
      }
      setColumnsMenuOpen(false);
      setContextMenu({ x, y });
    },
    [selectOnly],
  );

  const startResize = (
    e: React.MouseEvent<HTMLDivElement>,
    colId: TaskColumnId,
    startWidth: number,
  ) => {
    e.preventDefault();
    e.stopPropagation();
    const startX = e.clientX;
    const onMouseMove = (moveEvent: MouseEvent) => {
      setColumnWidth(colId, startWidth + (moveEvent.clientX - startX));
    };
    const onMouseUp = () => {
      window.removeEventListener('mousemove', onMouseMove);
      window.removeEventListener('mouseup', onMouseUp);
    };
    window.addEventListener('mousemove', onMouseMove);
    window.addEventListener('mouseup', onMouseUp);
  };

  const allSelected = visibleIds.length > 0 && selectedIds.length === visibleIds.length;
  const totalWidth = 36 + visibleColumns.reduce((acc, col) => acc + col.width, 0);

  return (
    <div className="relative flex h-full min-h-0 flex-1 flex-col bg-[var(--bg-surface)]">
      {/* Sub-header context strip */}
      <div className="flex h-10 shrink-0 items-center justify-between border-b border-[var(--border-subtle)] px-4">
        <div className="flex items-center gap-2.5">
          <h1 className="text-[13.5px] font-semibold text-[var(--fg-primary)]">
            {contextHeading}
          </h1>
          <span className="num rounded-full bg-[var(--bg-muted)] px-2 py-0.5 text-[11px] text-[var(--fg-secondary)]">
            {visibleIds.length}
          </span>
          {selectedIds.length > 0 && (
            <span className="text-[12px] text-[var(--accent-brand)]">
              {t.table.selectedCount} {selectedIds.length} {t.table.itemsUnit}
            </span>
          )}
        </div>

        <div className="flex items-center gap-2">
          {(connStatus === 'disconnected' || connStatus === 'error') && (
            <div className="flex items-center gap-2 text-[12px] text-[var(--status-warning)]">
              <WifiOff className="h-3.5 w-3.5" />
              <span>{connError || t.connection.disconnected}</span>
              <Button
                variant="outline"
                size="xs"
                onClick={() => {
                  void getSharedWsClient().connect();
                }}
              >
                <RefreshCw className="h-3 w-3" />
                {t.connection.reconnect}
              </Button>
            </div>
          )}

          <Button
            variant="ghost"
            size="xs"
            aria-label={t.table.columnsButton}
            onClick={() => {
              setColumnsAnchor(null);
              setColumnsMenuOpen((open) => !open);
            }}
          >
            <Columns3 className="h-3.5 w-3.5" />
            <span>{t.table.columnsButton}</span>
          </Button>
        </div>
      </div>

      {columnsMenuOpen && (
        <ColumnsPopover
          anchor={columnsAnchor}
          onClose={() => {
            setColumnsMenuOpen(false);
            setColumnsAnchor(null);
          }}
        />
      )}

      {/* Scrollable table or empty state */}
      {visibleIds.length === 0 ? (
        <div className="flex flex-1 flex-col items-center justify-center px-6 text-center">
          <div className="mb-3 flex h-11 w-11 items-center justify-center rounded-full border border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--fg-muted)]">
            {searchQuery ? (
              <SearchX className="h-5 w-5" />
            ) : (
              <ArrowDownToLine className="h-5 w-5" />
            )}
          </div>
          <h2 className="text-[14px] font-semibold text-[var(--fg-primary)]">
            {searchQuery ? t.table.emptySearchTitle : t.table.emptyTitle}
          </h2>
          <p className="mt-1 max-w-sm text-[12.5px] text-[var(--fg-secondary)]">
            {searchQuery ? t.table.emptySearchDescription : t.table.emptyDescription}
          </p>
          <div className="mt-4">
            {searchQuery ? (
              <Button
                variant="secondary"
                size="sm"
                onClick={() => {
                  setSearchQuery('');
                  setStatusFilter('all');
                }}
              >
                {t.table.clearFilter}
              </Button>
            ) : (
              <Button variant="primary" size="sm" onClick={() => openAddDownload()}>
                <Plus className="h-3.5 w-3.5" />
                {t.table.emptyAction}
              </Button>
            )}
          </div>
        </div>
      ) : (
        <div className="min-h-0 flex-1 overflow-auto">
          <table
            className="w-full table-fixed border-collapse text-left"
            style={{ minWidth: `${totalWidth}px` }}
          >
            <colgroup>
              <col style={{ width: '36px' }} />
              {visibleColumns.map((col) => (
                <col key={col.id} style={{ width: `${col.width}px` }} />
              ))}
            </colgroup>
            <thead
              className="sticky top-0 z-10 border-b border-[var(--border-subtle)] bg-[var(--bg-canvas)]"
              onContextMenu={(e) => {
                e.preventDefault();
                setContextMenu(null);
                setColumnsAnchor({ x: e.clientX, y: e.clientY });
                setColumnsMenuOpen(true);
              }}
            >
              <tr className="h-8.5">
                <th className="w-9 px-3 text-center">
                  <input
                    type="checkbox"
                    checked={allSelected}
                    aria-label={t.table.selectAll}
                    onChange={() =>
                      allSelected ? clearSelection() : selectAll(visibleIds)
                    }
                    className="h-3.5 w-3.5 rounded accent-[var(--accent-brand)] cursor-pointer"
                  />
                </th>

                {visibleColumns.map((col) => {
                  const meta = TASK_COLUMN_MAP[col.id];
                  const label = getColumnLabel(col.id, t);
                  const active = sortBy === col.id;
                  const SortIcon = sortDir === 'asc' ? ArrowUp : ArrowDown;
                  return (
                    <th
                      key={col.id}
                      data-testid={`col-header-${col.id}`}
                      draggable
                      onDragStart={(e) => {
                        setDragColId(col.id);
                        e.dataTransfer.effectAllowed = 'move';
                        e.dataTransfer.setData('text/plain', col.id);
                      }}
                      onDragOver={(e) => {
                        e.preventDefault();
                        if (dropColId !== col.id) setDropColId(col.id);
                      }}
                      onDragLeave={() => {
                        if (dropColId === col.id) setDropColId(null);
                      }}
                      onDrop={(e) => {
                        e.preventDefault();
                        const from = (e.dataTransfer.getData('text/plain') || dragColId) as TaskColumnId | null;
                        if (from && from !== col.id) {
                          reorderColumns(from, col.id);
                        }
                        setDragColId(null);
                        setDropColId(null);
                      }}
                      onDragEnd={() => {
                        setDragColId(null);
                        setDropColId(null);
                      }}
                      className={cn(
                        'relative select-none px-3',
                        meta.align === 'right' ? 'text-right' : 'text-left',
                        dropColId === col.id && 'bg-[var(--accent-soft)]',
                      )}
                    >
                      <button
                        type="button"
                        onClick={() => setSort(col.id)}
                        className={cn(
                          'inline-flex max-w-full items-center gap-1 truncate text-[11.5px] font-medium text-[var(--fg-muted)] hover:text-[var(--fg-primary)] cursor-pointer',
                          meta.align === 'right' && 'flex-row-reverse',
                        )}
                      >
                        <span className="truncate">{label}</span>
                        {active && (
                          <SortIcon className="h-3 w-3 shrink-0 text-[var(--accent-brand)]" />
                        )}
                      </button>

                      <div
                        role="separator"
                        aria-orientation="vertical"
                        aria-label={`${t.table.resizeColumn}: ${label}`}
                        data-testid={`col-resize-${col.id}`}
                        onMouseDown={(e) => startResize(e, col.id, col.width)}
                        onClick={(e) => e.stopPropagation()}
                        className="absolute right-0 top-1 bottom-1 w-1.5 cursor-col-resize hover:bg-[var(--accent-brand)]/60"
                      />
                    </th>
                  );
                })}
              </tr>
            </thead>
            <tbody>
              {visibleIds.map((taskId) => (
                <TaskRow
                  key={taskId}
                  taskId={taskId}
                  queueMap={queueMap}
                  visibleColumns={visibleColumns}
                  visibleOrder={visibleIds}
                  onContextMenuRequest={handleRowContextMenu}
                />
              ))}
            </tbody>
          </table>
        </div>
      )}

      {contextMenu && selectedIds.length > 0 && (
        <TaskContextMenu
          x={contextMenu.x}
          y={contextMenu.y}
          selectedIds={selectedIds}
          onClose={() => setContextMenu(null)}
        />
      )}
    </div>
  );
}
