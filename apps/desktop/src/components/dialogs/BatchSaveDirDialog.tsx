import { useEffect, useState } from 'react';
import { FolderOpen } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { ModalDialog } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { useI18n } from '@/i18n';
import { sendIpcCommand } from '@/ipc/dispatch';
import { isActiveTaskStatus } from '@/lib/format';
import { pickFolder } from '@/lib/tauriBridge';
import { useDialogsStore } from '@/stores/dialogs';
import { useSettingsStore } from '@/stores/settings';
import { useTasksStore } from '@/stores/tasks';

export function BatchSaveDirDialog() {
  const { t } = useI18n();
  const taskIds = useDialogsStore((s) => s.batchSaveDirTaskIds);
  const close = useDialogsStore((s) => s.closeBatchSaveDir);
  const defaultDir = useSettingsStore((s) => s.settings?.download_dir ?? '');
  const byId = useTasksStore((s) => s.byId);

  const [targetDir, setTargetDir] = useState('');

  useEffect(() => {
    if (taskIds && taskIds.length > 0) {
      setTargetDir(defaultDir);
    }
  }, [taskIds, defaultDir]);

  if (!taskIds || taskIds.length === 0) return null;

  const hasActive = taskIds.some((id) => {
    const task = byId[id];
    return task ? isActiveTaskStatus(task.status) : false;
  });

  const handleConfirm = () => {
    const trimmed = targetDir.trim();
    if (!trimmed) return;
    sendIpcCommand({
      type: 'batch_change_save_dir',
      task_ids: taskIds,
      target_dir: trimmed,
    });
    close();
  };

  return (
    <ModalDialog
      open={Boolean(taskIds)}
      title={t.dialogs.batchSaveDirTitle}
      onClose={close}
      maxWidth="sm"
      testId="batch-savedir-dialog"
      footer={
        <>
          <Button variant="ghost" size="sm" onClick={close}>
            {t.dialogs.cancel}
          </Button>
          <Button
            variant="primary"
            size="sm"
            disabled={!targetDir.trim()}
            onClick={handleConfirm}
          >
            {t.dialogs.confirm}
          </Button>
        </>
      }
    >
      <div className="space-y-3 text-[12.5px]">
        <p className="text-[var(--fg-secondary)]">
          {t.dialogs.batchSaveDirDesc}{' '}
          <strong className="num text-[var(--fg-primary)]">({taskIds.length})</strong>
        </p>

        <div>
          <label htmlFor="batch-target-dir" className="mb-1 block font-medium text-[var(--fg-primary)]">
            {t.dialogs.batchTargetDirLabel}
          </label>
          <div className="flex items-center gap-1.5">
            <Input
              id="batch-target-dir"
              value={targetDir}
              onChange={(e) => setTargetDir(e.target.value)}
              placeholder="/downloads/archive"
              className="flex-1"
              autoFocus
            />
            <Button
              variant="secondary"
              size="sm"
              onClick={async () => {
                const picked = await pickFolder({
                  title: t.dialogs.batchTargetDirLabel,
                  defaultPath: targetDir || undefined,
                });
                if (picked) setTargetDir(picked);
              }}
            >
              <FolderOpen className="h-3.5 w-3.5" />
              {t.dialogs.browse}
            </Button>
          </div>
        </div>

        {hasActive && (
          <p className="text-[11.5px] text-[var(--status-warning)]">
            {t.dialogs.batchActiveWarning}
          </p>
        )}
      </div>
    </ModalDialog>
  );
}
