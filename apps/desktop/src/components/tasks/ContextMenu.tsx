import { useEffect, useRef, useState } from 'react';
import {
  CheckCheck,
  ChevronRight,
  Copy,
  ExternalLink,
  FolderInput,
  FolderOpen,
  Layers,
  ListTree,
  RefreshCw,
  RotateCcw,
  SlidersHorizontal,
  Trash2,
  XCircle,
} from 'lucide-react';
import { useShallow } from 'zustand/react/shallow';
import { Badge } from '@/components/ui/badge';
import { useI18n } from '@/i18n';
import { sendIpcCommand } from '@/ipc/dispatch';
import type { TaskStatusDto } from '@/ipc/types';
import { isCompletedTaskStatus } from '@/lib/format';
import { openChildWindow } from '@/lib/tauriBridge';
import { cn } from '@/lib/utils';
import { useCategoriesStore } from '@/stores/categories';
import { useDialogsStore } from '@/stores/dialogs';
import { useQueuesStore } from '@/stores/queues';
import { useTasksStore } from '@/stores/tasks';

export interface TaskContextMenuProps {
  x: number;
  y: number;
  selectedIds: string[];
  onClose: () => void;
}

export function TaskContextMenu({
  x,
  y,
  selectedIds,
  onClose,
}: TaskContextMenuProps) {
  const { t } = useI18n();
  const menuRef = useRef<HTMLDivElement>(null);
  const [openSubmenu, setOpenSubmenu] = useState<'category' | 'queue' | null>(null);

  const selectedTasks = useTasksStore(
    useShallow((s) =>
      selectedIds
        .map((id) => s.byId[id])
        .filter((item): item is TaskStatusDto => Boolean(item)),
    ),
  );

  const categories = useCategoriesStore((s) => s.categories);
  const queues = useQueuesStore((s) => s.queues);
  const setActiveInspector = useTasksStore((s) => s.setActiveInspector);
  const openTaskProperties = useDialogsStore((s) => s.openTaskProperties);
  const openBatchSaveDir = useDialogsStore((s) => s.openBatchSaveDir);
  const openDeleteConfirm = useDialogsStore((s) => s.openDeleteConfirm);

  useEffect(() => {
    const onMouseDown = (event: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(event.target as Node)) {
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

  if (selectedTasks.length === 0) return null;

  const primary = selectedTasks[0];
  const isSingle = selectedTasks.length === 1;
  const primaryCompleted = isCompletedTaskStatus(primary.status);
  const anyCompleted = selectedTasks.some((task) => isCompletedTaskStatus(task.status));
  const ids = selectedTasks.map((task) => task.task_id);

  const vw = typeof window !== 'undefined' ? window.innerWidth : 1280;
  const vh = typeof window !== 'undefined' ? window.innerHeight : 800;
  const left = Math.min(x, Math.max(8, vw - 260));
  const top = Math.min(y, Math.max(8, vh - 430));

  const runAndClose = (fn: () => void) => {
    fn();
    onClose();
  };

  const itemClass =
    'flex w-full items-center gap-2 rounded-[var(--radius-control)] px-2.5 py-1.5 text-left text-[12.5px] text-[var(--fg-primary)] transition-colors hover:bg-[var(--bg-hover)] disabled:opacity-40 disabled:pointer-events-none cursor-pointer';

  return (
    <div
      ref={menuRef}
      role="menu"
      data-testid="task-context-menu"
      style={{ left, top }}
      className="fixed z-50 w-62 rounded-[var(--radius-panel)] border border-[var(--border-strong)] bg-[var(--bg-elevated)] p-1 shadow-xl"
    >
      <button
        type="button"
        role="menuitem"
        disabled={!isSingle}
        className={itemClass}
        onClick={() =>
          runAndClose(() => {
            setActiveInspector(primary.task_id);
            void openChildWindow('progress', primary.task_id);
          })
        }
      >
        <ExternalLink className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
        <span className="truncate">{t.contextMenu.openProgressWindow}</span>
      </button>

      <button
        type="button"
        role="menuitem"
        disabled={!isSingle || !primaryCompleted}
        className={itemClass}
        onClick={() =>
          runAndClose(() => {
            sendIpcCommand({ type: 'open_task_file', task_id: primary.task_id });
          })
        }
      >
        <FolderOpen className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
        <span className="truncate">{t.contextMenu.openFile}</span>
      </button>

      <button
        type="button"
        role="menuitem"
        disabled={!isSingle}
        className={itemClass}
        onClick={() =>
          runAndClose(() => {
            sendIpcCommand({ type: 'reveal_task_in_folder', task_id: primary.task_id });
          })
        }
      >
        <FolderOpen className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
        <span className="truncate">{t.contextMenu.revealInFolder}</span>
      </button>

      <button
        type="button"
        role="menuitem"
        className={itemClass}
        onClick={() =>
          runAndClose(() => {
            const joined = selectedTasks.map((task) => task.url).join('\n');
            void navigator.clipboard?.writeText(joined);
          })
        }
      >
        <Copy className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
        <span className="truncate">{t.contextMenu.copyUrl}</span>
      </button>

      <div className="my-1 h-px bg-[var(--border-subtle)]" />

      <button
        type="button"
        role="menuitem"
        disabled={!isSingle}
        className={itemClass}
        onClick={() => runAndClose(() => openTaskProperties(primary.task_id))}
      >
        <SlidersHorizontal className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
        <span className="truncate">{t.contextMenu.properties}</span>
      </button>

      {isSingle && !primaryCompleted && (
        <button
          type="button"
          role="menuitem"
          className={itemClass}
          onClick={() =>
            runAndClose(() => {
              if (primary.awaiting_address_refresh) {
                sendIpcCommand({
                  type: 'cancel_address_refresh',
                  task_id: primary.task_id,
                });
              } else {
                sendIpcCommand({
                  type: 'begin_address_refresh',
                  task_id: primary.task_id,
                });
              }
            })
          }
        >
          {primary.awaiting_address_refresh ? (
            <XCircle className="h-3.5 w-3.5 text-[var(--status-warning)]" />
          ) : (
            <RefreshCw className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
          )}
          <span className="truncate">
            {primary.awaiting_address_refresh
              ? t.contextMenu.cancelAddressRefresh
              : t.contextMenu.addressRefresh}
          </span>
        </button>
      )}

      <button
        type="button"
        role="menuitem"
        className={itemClass}
        onClick={() =>
          runAndClose(() => {
            for (const id of ids) {
              sendIpcCommand({ type: 'redownload_task', task_id: id });
            }
          })
        }
      >
        <RotateCcw className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
        <span className="truncate">{t.contextMenu.redownload}</span>
      </button>

      <div className="my-1 h-px bg-[var(--border-subtle)]" />

      {/* Move to Category submenu */}
      <div className="relative">
        <button
          type="button"
          role="menuitem"
          aria-expanded={openSubmenu === 'category'}
          className={cn(itemClass, 'justify-between')}
          onClick={() =>
            setOpenSubmenu((cur) => (cur === 'category' ? null : 'category'))
          }
        >
          <span className="flex items-center gap-2 truncate">
            <Layers className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
            <span className="truncate">{t.contextMenu.moveToCategory}</span>
          </span>
          <ChevronRight className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
        </button>

        {openSubmenu === 'category' && (
          <div
            role="menu"
            data-testid="submenu-category"
            className="mt-0.5 ml-3 space-y-0.5 rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-1"
          >
            {categories.length === 0 ? (
              <div className="px-2 py-1 text-[11.5px] text-[var(--fg-muted)]">
                {t.contextMenu.noCategories}
              </div>
            ) : (
              categories.map((cat) => (
                <button
                  key={cat.id}
                  type="button"
                  role="menuitem"
                  className={itemClass}
                  onClick={() =>
                    runAndClose(() => {
                      for (const id of ids) {
                        sendIpcCommand({
                          type: 'move_task',
                          task_id: id,
                          category: cat.name,
                        });
                      }
                    })
                  }
                >
                  <span className="truncate">{cat.name}</span>
                </button>
              ))
            )}
          </div>
        )}
      </div>

      {/* Move to Queue submenu (respecting domain rule: completed tasks -> Sync Queue only) */}
      <div className="relative">
        <button
          type="button"
          role="menuitem"
          aria-expanded={openSubmenu === 'queue'}
          className={cn(itemClass, 'justify-between')}
          onClick={() => setOpenSubmenu((cur) => (cur === 'queue' ? null : 'queue'))}
        >
          <span className="flex items-center gap-2 truncate">
            <ListTree className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
            <span className="truncate">{t.contextMenu.moveToQueue}</span>
          </span>
          <ChevronRight className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
        </button>

        {openSubmenu === 'queue' && (
          <div
            role="menu"
            data-testid="submenu-queue"
            className="mt-0.5 ml-3 space-y-0.5 rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-1"
          >
            {anyCompleted && (
              <div className="px-2 py-1 text-[11px] text-[var(--status-warning)]">
                {t.contextMenu.completedSyncOnlyHint}
              </div>
            )}
            {queues.length === 0 ? (
              <div className="px-2 py-1 text-[11.5px] text-[var(--fg-muted)]">
                {t.contextMenu.noQueues}
              </div>
            ) : (
              queues.map((q) => {
                const blocked = anyCompleted && q.queue_type === 'download';
                return (
                  <button
                    key={q.queue_id}
                    type="button"
                    role="menuitem"
                    disabled={blocked}
                    title={blocked ? t.contextMenu.completedSyncOnlyHint : q.name}
                    className={cn(itemClass, 'justify-between')}
                    onClick={() =>
                      runAndClose(() => {
                        for (const id of ids) {
                          sendIpcCommand({
                            type: 'move_task',
                            task_id: id,
                            queue_id: q.queue_id,
                          });
                        }
                      })
                    }
                  >
                    <span className="truncate">{q.name}</span>
                    <Badge
                      variant={q.queue_type === 'sync' ? 'accent' : 'neutral'}
                      className="px-1.5 py-0 text-[10px]"
                    >
                      {q.queue_type === 'sync'
                        ? t.nav.syncQueueBadge
                        : t.nav.downloadQueueBadge}
                    </Badge>
                  </button>
                );
              })
            )}
          </div>
        )}
      </div>

      <button
        type="button"
        role="menuitem"
        className={itemClass}
        onClick={() => runAndClose(() => openBatchSaveDir(ids))}
      >
        <FolderInput className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
        <span className="truncate">{t.contextMenu.batchChangeSaveDir}</span>
      </button>

      <div className="my-1 h-px bg-[var(--border-subtle)]" />

      <button
        type="button"
        role="menuitem"
        className={itemClass}
        onClick={() =>
          runAndClose(() => {
            sendIpcCommand({ type: 'clear_completed_tasks', delete_files: false });
          })
        }
      >
        <CheckCheck className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
        <span className="truncate">{t.contextMenu.clearCompleted}</span>
      </button>

      <button
        type="button"
        role="menuitem"
        className={cn(
          itemClass,
          'text-[var(--status-danger)] hover:bg-red-500/10',
        )}
        onClick={() => runAndClose(() => openDeleteConfirm(ids))}
      >
        <Trash2 className="h-3.5 w-3.5" />
        <span className="truncate">
          {t.contextMenu.deleteTasks}
          {selectedTasks.length > 1 ? ` (${selectedTasks.length})` : ''}
        </span>
      </button>
    </div>
  );
}
