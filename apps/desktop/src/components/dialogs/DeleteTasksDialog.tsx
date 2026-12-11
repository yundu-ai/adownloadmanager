import { useEffect, useState } from 'react';
import { AlertTriangle } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { ModalDialog } from '@/components/ui/dialog';
import { useI18n } from '@/i18n';
import { sendIpcCommand } from '@/ipc/dispatch';
import { useDialogsStore } from '@/stores/dialogs';
import { useTasksStore } from '@/stores/tasks';

export function DeleteTasksDialog() {
  const { t } = useI18n();
  const taskIds = useDialogsStore((s) => s.deleteConfirmTaskIds);
  const close = useDialogsStore((s) => s.closeDeleteConfirm);
  const byId = useTasksStore((s) => s.byId);
  const clearSelection = useTasksStore((s) => s.clearSelection);

  const [deleteFiles, setDeleteFiles] = useState(false);

  useEffect(() => {
    if (taskIds) setDeleteFiles(false);
  }, [taskIds]);

  if (!taskIds || taskIds.length === 0) return null;

  const previewNames = taskIds
    .slice(0, 4)
    .map((id) => byId[id]?.filename ?? id);

  const handleConfirm = () => {
    for (const id of taskIds) {
      sendIpcCommand({
        type: 'delete_task',
        task_id: id,
        delete_file: deleteFiles,
      });
    }
    clearSelection();
    close();
  };

  return (
    <ModalDialog
      open={Boolean(taskIds)}
      title={t.dialogs.deleteTitle}
      onClose={close}
      maxWidth="sm"
      testId="delete-tasks-dialog"
      footer={
        <>
          <Button variant="ghost" size="sm" onClick={close}>
            {t.dialogs.cancel}
          </Button>
          <Button variant="destructive" size="sm" onClick={handleConfirm}>
            {t.dialogs.deleteConfirmBtn} ({taskIds.length})
          </Button>
        </>
      }
    >
      <div className="space-y-3 text-[12.5px]">
        <p className="text-[var(--fg-secondary)]">
          {t.dialogs.deleteDescPrefix}{' '}
          <strong className="num text-[var(--fg-primary)]">{taskIds.length}</strong>{' '}
          {t.dialogs.deleteDescSuffix}
        </p>

        <ul className="space-y-1 rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-[11.5px] text-[var(--fg-primary)]">
          {previewNames.map((name) => (
            <li key={name} className="truncate">
              • {name}
            </li>
          ))}
          {taskIds.length > 4 && (
            <li className="text-[var(--fg-muted)]">… +{taskIds.length - 4}</li>
          )}
        </ul>

        <label className="flex items-start gap-2 rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-2.5 cursor-pointer">
          <input
            type="checkbox"
            checked={deleteFiles}
            onChange={(e) => setDeleteFiles(e.target.checked)}
            className="mt-0.5 h-3.5 w-3.5 rounded accent-[var(--status-danger)] cursor-pointer"
          />
          <span className="flex-1">
            <span className="block font-medium text-[var(--fg-primary)]">
              {t.dialogs.deleteLocalFilesLabel}
            </span>
            {deleteFiles && (
              <span className="mt-1 flex items-center gap-1 text-[11px] text-[var(--status-danger)]">
                <AlertTriangle className="h-3.5 w-3.5 shrink-0" />
                {t.dialogs.deleteLocalFilesWarn}
              </span>
            )}
          </span>
        </label>
      </div>
    </ModalDialog>
  );
}
