import { CopyCheck } from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { ModalDialog } from '@/components/ui/dialog';
import { translateTaskStatus, useI18n } from '@/i18n';
import { sendIpcCommand } from '@/ipc/dispatch';
import type { DuplicateUrlAction } from '@/ipc/types';
import { isTauriRuntime } from '@/lib/tauriBridge';
import { useQueuesStore } from '@/stores/queues';
import { useTasksStore } from '@/stores/tasks';
import { useWindowsStore } from '@/stores/windows';

export function DuplicateUrlModal() {
  const { t } = useI18n();
  const prompt = useQueuesStore((s) => s.duplicatePrompts[0] ?? null);
  const pendingOffers = useQueuesStore((s) => s.pendingOffers);
  const dismissedOfferIds = useWindowsStore((s) => s.dismissedOfferIds);
  const removeDuplicatePrompt = useQueuesStore((s) => s.removeDuplicatePrompt);
  const selectOnly = useTasksStore((s) => s.selectOnly);

  if (!prompt) return null;

  // If a visible in-app OfferWindow overlay is already handling this URL inline, avoid duplicating it.
  if (
    !isTauriRuntime() &&
    pendingOffers.some(
      (o) => !dismissedOfferIds.includes(o.offer_id) && o.url === prompt.url,
    )
  ) {
    return null;
  }

  const resolve = (action: DuplicateUrlAction) => {
    sendIpcCommand({
      type: 'resolve_duplicate_url',
      pending_id: prompt.pending_id,
      action,
    });
    if (action === 'open_existing' && prompt.existing_task_id) {
      selectOnly(prompt.existing_task_id);
    }
    removeDuplicatePrompt(prompt.pending_id);
  };

  return (
    <ModalDialog
      open={Boolean(prompt)}
      title={t.dialogs.duplicateTitle}
      onClose={() => resolve('cancel')}
      maxWidth="sm"
      testId="duplicate-url-modal"
    >
      <div className="space-y-3 text-[12.5px]">
        <div className="flex items-start gap-2 text-[var(--fg-secondary)]">
          <CopyCheck className="mt-0.5 h-4 w-4 shrink-0 text-[var(--accent-brand)]" />
          <p>{t.dialogs.duplicateDesc}</p>
        </div>

        <div className="space-y-1.5 rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3 text-[11.5px]">
          <div className="break-all text-[var(--fg-primary)] select-text">{prompt.url}</div>
          <div className="flex items-center justify-between gap-2 pt-1">
            <span className="text-[var(--fg-muted)]">{t.dialogs.existingTaskLabel}</span>
            <span className="flex items-center gap-1.5 truncate font-medium text-[var(--fg-primary)]">
              <span className="truncate">{prompt.existing_filename}</span>
              <Badge variant="neutral">
                {translateTaskStatus(prompt.existing_status, t)}
              </Badge>
            </span>
          </div>
          {prompt.existing_output_path && (
            <div className="truncate text-[11px] text-[var(--fg-muted)]" title={prompt.existing_output_path}>
              {prompt.existing_output_path}
            </div>
          )}
          <div className="flex items-center justify-between gap-2 pt-1">
            <span className="text-[var(--fg-muted)]">{t.dialogs.suggestedNameLabel}</span>
            <span className="truncate font-medium text-[var(--accent-brand)]">
              {prompt.suggested_filename}
            </span>
          </div>
        </div>

        <div className="grid grid-cols-1 gap-2 pt-1">
          <Button
            variant="primary"
            size="md"
            className="w-full justify-start"
            onClick={() => resolve('open_existing')}
          >
            {t.dialogs.dupOpenExisting}
          </Button>
          <Button
            variant="secondary"
            size="md"
            className="w-full justify-start"
            onClick={() => resolve('download_as_new')}
          >
            {t.dialogs.dupDownloadAsNew}
          </Button>
          <Button
            variant="outline"
            size="md"
            className="w-full justify-start border-[var(--status-warning)] text-[var(--status-warning)] hover:bg-amber-500/10"
            onClick={() => resolve('overwrite_existing')}
          >
            {t.dialogs.dupOverwrite}
          </Button>
          <Button
            variant="ghost"
            size="md"
            className="w-full justify-start"
            onClick={() => resolve('cancel')}
          >
            {t.dialogs.dupCancel}
          </Button>
        </div>
      </div>
    </ModalDialog>
  );
}
