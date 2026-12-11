import { useMemo } from 'react';
import {
  ArrowDown,
  ArrowDownToLine,
  ArrowUp,
  Plus,
  RefreshCw,
  SearchX,
  WifiOff,
} from 'lucide-react';
import { useShallow } from 'zustand/react/shallow';
import { Button } from '@/components/ui/button';
import { useI18n } from '@/i18n';
import { getSharedWsClient } from '@/ipc/dispatch';
import { useConnectionStore } from '@/stores/connection';
import { useQueuesStore } from '@/stores/queues';
import {
  selectFilteredTaskIds,
  useTasksStore,
  type TaskSortKey,
} from '@/stores/tasks';
import { useUiStore } from '@/stores/ui';
import { TaskRow } from './TaskRow';

export function TaskTable() {
  const { t } = useI18n();

  const statusFilter = useTasksStore((s) => s.statusFilter);
  const categoryFilter = useTasksStore((s) => s.categoryFilter);
  const queueFilter = useTasksStore((s) => s.queueFilter);
  const searchQuery = useTasksStore((s) => s.searchQuery);
  const sortBy = useTasksStore((s) => s.sortBy);
  const sortDir = useTasksStore((s) => s.sortDir);
  const selectedCount = useTasksStore((s) => s.selectedIds.length);
  const setSort = useTasksStore((s) => s.setSort);
  const selectAll = useTasksStore((s) => s.selectAll);
  const clearSelection = useTasksStore((s) => s.clearSelection);
  const setSearchQuery = useTasksStore((s) => s.setSearchQuery);
  const setStatusFilter = useTasksStore((s) => s.setStatusFilter);
  const setActionBanner = useUiStore((s) => s.setActionBanner);

  const visibleIds = useTasksStore(useShallow((s) => selectFilteredTaskIds(s)));
  const queues = useQueuesStore((s) => s.queues);
  const connStatus = useConnectionStore((s) => s.status);
  const connError = useConnectionStore((s) => s.error);

  const queueNameMap = useMemo(() => {
    const map = new Map<string, string>();
    for (const q of queues) {
      map.set(q.queue_id, q.name);
    }
    return map;
  }, [queues]);

  const contextHeading = useMemo(() => {
    if (categoryFilter) return categoryFilter;
    if (queueFilter) return queueNameMap.get(queueFilter) ?? queueFilter;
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
  }, [categoryFilter, queueFilter, queueNameMap, statusFilter, t]);

  const allSelected = visibleIds.length > 0 && selectedCount === visibleIds.length;

  const renderSortHeader = (
    key: TaskSortKey,
    label: string,
    align: 'left' | 'right' = 'left',
  ) => {
    const active = sortBy === key;
    const SortIcon = sortDir === 'asc' ? ArrowUp : ArrowDown;
    return (
      <button
        type="button"
        onClick={() => setSort(key)}
        className={`inline-flex items-center gap-1 text-[11.5px] font-medium text-[var(--fg-muted)] hover:text-[var(--fg-primary)] cursor-pointer ${
          align === 'right' ? 'flex-row-reverse' : ''
        }`}
      >
        <span>{label}</span>
        {active && <SortIcon className="h-3 w-3 text-[var(--accent-brand)]" />}
      </button>
    );
  };

  return (
    <div className="flex h-full min-h-0 flex-col bg-[var(--bg-surface)]">
      {/* Sub-header context strip */}
      <div className="flex h-10 shrink-0 items-center justify-between border-b border-[var(--border-subtle)] px-4">
        <div className="flex items-center gap-2.5">
          <h1 className="text-[13.5px] font-semibold text-[var(--fg-primary)]">
            {contextHeading}
          </h1>
          <span className="num rounded-full bg-[var(--bg-muted)] px-2 py-0.5 text-[11px] text-[var(--fg-secondary)]">
            {visibleIds.length}
          </span>
          {selectedCount > 0 && (
            <span className="text-[12px] text-[var(--accent-brand)]">
              {t.table.selectedCount} {selectedCount} {t.table.itemsUnit}
            </span>
          )}
        </div>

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
      </div>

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
              <Button
                variant="primary"
                size="sm"
                onClick={() => setActionBanner(t.topbar.newDownload)}
              >
                <Plus className="h-3.5 w-3.5" />
                {t.table.emptyAction}
              </Button>
            )}
          </div>
        </div>
      ) : (
        <div className="min-h-0 flex-1 overflow-auto">
          <table className="w-full border-collapse text-left">
            <thead className="sticky top-0 z-10 border-b border-[var(--border-subtle)] bg-[var(--bg-canvas)]">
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
                <th className="px-3">{renderSortHeader('filename', t.table.name)}</th>
                <th className="hidden px-3 text-[11.5px] font-medium text-[var(--fg-muted)] md:table-cell">
                  {t.table.category}
                </th>
                <th className="hidden px-3 text-[11.5px] font-medium text-[var(--fg-muted)] lg:table-cell">
                  {t.table.queue}
                </th>
                <th className="px-3 text-right">
                  {renderSortHeader('size', t.table.size, 'right')}
                </th>
                <th className="w-40 px-3">
                  {renderSortHeader('progress', t.table.progress)}
                </th>
                <th className="px-3 text-right">
                  {renderSortHeader('speed', t.table.speed, 'right')}
                </th>
                <th className="hidden px-3 text-right text-[11.5px] font-medium text-[var(--fg-muted)] xl:table-cell">
                  {t.table.eta}
                </th>
                <th className="px-3 text-right">
                  {renderSortHeader('status', t.table.status, 'right')}
                </th>
              </tr>
            </thead>
            <tbody>
              {visibleIds.map((taskId) => {
                const task = useTasksStore.getState().byId[taskId];
                const qName = task
                  ? (queueNameMap.get(task.queue_id) ?? task.queue_id)
                  : '';
                return (
                  <TaskRow
                    key={taskId}
                    taskId={taskId}
                    queueName={qName}
                    visibleOrder={visibleIds}
                  />
                );
              })}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}
