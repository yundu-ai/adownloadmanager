import { useEffect, useMemo, useState } from 'react';
import { ClipboardPaste } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { ModalDialog } from '@/components/ui/dialog';
import { useI18n } from '@/i18n';
import { sendIpcCommand } from '@/ipc/dispatch';
import { extractUrlsFromText } from '@/lib/headers';
import { useCategoriesStore } from '@/stores/categories';
import { useDialogsStore } from '@/stores/dialogs';
import { useQueuesStore } from '@/stores/queues';

export function ClipboardImportDialog() {
  const { t } = useI18n();
  const open = useDialogsStore((s) => s.clipboardImportOpen);
  const close = useDialogsStore((s) => s.closeClipboardImport);

  const categories = useCategoriesStore((s) => s.categories);
  const queues = useQueuesStore((s) => s.queues);
  const downloadQueues = useMemo(
    () => queues.filter((q) => q.queue_type === 'download'),
    [queues],
  );

  const [rawText, setRawText] = useState('');
  const [category, setCategory] = useState('');
  const [queueId, setQueueId] = useState('main');
  const [startNow, setStartNow] = useState(true);

  const readOsClipboard = async () => {
    try {
      const clip = await navigator.clipboard?.readText();
      if (clip) setRawText(clip);
    } catch {
      // Browser/OS permission denied: user can still paste directly into textarea.
    }
  };

  useEffect(() => {
    if (!open) return;
    setRawText('');
    setCategory('');
    setQueueId(downloadQueues[0]?.queue_id ?? 'main');
    setStartNow(true);
    void readOsClipboard();
  }, [open, downloadQueues]);

  const detectedUrls = useMemo(() => extractUrlsFromText(rawText), [rawText]);

  const handleImport = () => {
    if (detectedUrls.length === 0) return;
    sendIpcCommand({
      type: 'batch_import_clipboard',
      text: rawText,
      queue_id: queueId || null,
      category: category || null,
      start_now: startNow,
    });
    close();
  };

  return (
    <ModalDialog
      open={open}
      title={t.dialogs.clipboardTitle}
      onClose={close}
      maxWidth="md"
      testId="clipboard-import-dialog"
      footer={
        <>
          <Button variant="ghost" size="sm" onClick={close}>
            {t.dialogs.cancel}
          </Button>
          <Button
            variant="primary"
            size="sm"
            disabled={detectedUrls.length === 0}
            onClick={handleImport}
          >
            {t.dialogs.importCountBtn}
            {detectedUrls.length > 0 ? ` (${detectedUrls.length})` : ''}
          </Button>
        </>
      }
    >
      <div className="space-y-3 text-[12.5px]">
        <div className="flex items-center justify-between gap-2">
          <span className="text-[12px] text-[var(--fg-secondary)]">
            {t.dialogs.detectedUrlsPrefix}{' '}
            <strong
              data-testid="clipboard-url-count"
              className="num text-[var(--accent-brand)]"
            >
              {detectedUrls.length}
            </strong>{' '}
            {t.dialogs.detectedUrlsSuffix}
          </span>
          <Button variant="secondary" size="xs" onClick={() => void readOsClipboard()}>
            <ClipboardPaste className="h-3.5 w-3.5" />
            {t.dialogs.readClipboard}
          </Button>
        </div>

        <textarea
          aria-label={t.dialogs.clipboardTitle}
          rows={5}
          value={rawText}
          onChange={(e) => setRawText(e.target.value)}
          placeholder={t.dialogs.clipboardPlaceholder}
          className="num w-full rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2.5 text-[11.5px] text-[var(--fg-primary)] placeholder:text-[var(--fg-muted)] focus:border-[var(--accent-brand)] focus:outline-none"
        />

        {detectedUrls.length > 0 && (
          <div
            data-testid="clipboard-url-preview"
            className="max-h-32 overflow-y-auto rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-2"
          >
            <ul className="space-y-1">
              {detectedUrls.map((u, idx) => (
                <li
                  key={u}
                  className="flex items-center gap-2 text-[11px] text-[var(--fg-primary)]"
                >
                  <span className="num w-5 shrink-0 text-right text-[var(--fg-muted)]">
                    {idx + 1}.
                  </span>
                  <span className="truncate">{u}</span>
                </li>
              ))}
            </ul>
          </div>
        )}

        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <div>
            <label htmlFor="clip-category" className="mb-1 block font-medium text-[var(--fg-primary)]">
              {t.dialogs.categoryLabel}
            </label>
            <select
              id="clip-category"
              value={category}
              onChange={(e) => setCategory(e.target.value)}
              className="h-8 w-full rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-[12.5px] text-[var(--fg-primary)]"
            >
              <option value="">{t.dialogs.categoryAuto}</option>
              {categories.map((cat) => (
                <option key={cat.id} value={cat.name}>
                  {cat.name}
                </option>
              ))}
            </select>
          </div>

          <div>
            <label htmlFor="clip-queue" className="mb-1 block font-medium text-[var(--fg-primary)]">
              {t.dialogs.queueLabel}
            </label>
            <select
              id="clip-queue"
              value={queueId}
              onChange={(e) => setQueueId(e.target.value)}
              className="h-8 w-full rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-[12.5px] text-[var(--fg-primary)]"
            >
              {downloadQueues.length === 0 ? (
                <option value="main">Main Queue</option>
              ) : (
                downloadQueues.map((q) => (
                  <option key={q.queue_id} value={q.queue_id}>
                    {q.name}
                  </option>
                ))
              )}
            </select>
          </div>
        </div>

        <div className="flex items-center gap-4 pt-1">
          <label className="flex items-center gap-1.5 cursor-pointer">
            <input
              type="radio"
              name="clip-start-mode"
              checked={startNow}
              onChange={() => setStartNow(true)}
              className="accent-[var(--accent-brand)]"
            />
            <span>{t.dialogs.clipboardStartNow}</span>
          </label>
          <label className="flex items-center gap-1.5 cursor-pointer">
            <input
              type="radio"
              name="clip-start-mode"
              checked={!startNow}
              onChange={() => setStartNow(false)}
              className="accent-[var(--accent-brand)]"
            />
            <span>{t.dialogs.clipboardQueuedOnly}</span>
          </label>
        </div>
      </div>
    </ModalDialog>
  );
}
