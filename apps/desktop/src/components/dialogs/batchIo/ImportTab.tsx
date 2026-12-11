import { useMemo, useRef, useState } from 'react';
import { AlertCircle, ClipboardPaste, Download, FileUp } from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { useI18n } from '@/i18n';
import { sendIpcCommand } from '@/ipc/dispatch';
import type { BatchDownloadItem } from '@/ipc/types';
import { parseImportFile } from '@/lib/batchPattern';
import {
  isTauriRuntime,
  pickOpenFile,
  readClipboardText,
  readLocalLinkFile,
} from '@/lib/tauriBridge';
import { useCategoriesStore } from '@/stores/categories';
import { useQueuesStore } from '@/stores/queues';
import { useUiStore } from '@/stores/ui';

export interface ImportTabProps {
  onSubmitted: () => void;
}

export function ImportTab({ onSubmitted }: ImportTabProps) {
  const { t } = useI18n();
  const b = t.batchIo;

  const fileInputRef = useRef<HTMLInputElement>(null);
  const categories = useCategoriesStore((s) => s.categories);
  const queues = useQueuesStore((s) => s.queues);
  const downloadQueues = useMemo(
    () => queues.filter((q) => q.queue_type === 'download'),
    [queues],
  );
  const setActionBanner = useUiStore((s) => s.setActionBanner);

  const [rawContent, setRawContent] = useState('');
  const [filenameHint, setFilenameHint] = useState<string | undefined>(undefined);
  const [deselected, setDeselected] = useState<Set<number>>(() => new Set());
  const [category, setCategory] = useState('');
  const [queueId, setQueueId] = useState(() => downloadQueues[0]?.queue_id ?? 'main');

  const parsed = useMemo(() => {
    if (!rawContent.trim()) {
      return { items: [] as BatchDownloadItem[], error: null as string | null };
    }
    try {
      return {
        items: parseImportFile(rawContent, filenameHint),
        error: null as string | null,
      };
    } catch (err) {
      return {
        items: [] as BatchDownloadItem[],
        error: err instanceof Error ? err.message : String(err),
      };
    }
  }, [rawContent, filenameHint]);

  const selectedIndices = useMemo(() => {
    const out: number[] = [];
    for (let i = 0; i < parsed.items.length; i += 1) {
      if (!deselected.has(i)) out.push(i);
    }
    return out;
  }, [parsed.items.length, deselected]);

  const handleOpenFile = async () => {
    if (isTauriRuntime()) {
      const picked = await pickOpenFile({
        title: b.openFileBtn,
        filterName: 'Batch List (.ef2, .txt)',
        extensions: ['ef2', 'txt', 'lst'],
      });
      if (!picked) return;
      const text = await readLocalLinkFile(picked);
      if (text !== null) {
        setFilenameHint(picked);
        setRawContent(text);
        setDeselected(new Set());
      }
      return;
    }
    fileInputRef.current?.click();
  };

  const handleBrowserFileChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === 'string') {
        setFilenameHint(file.name);
        setRawContent(reader.result);
        setDeselected(new Set());
      }
    };
    reader.readAsText(file);
    e.target.value = '';
  };

  const handlePasteClipboard = async () => {
    const clip = await readClipboardText();
    if (clip) {
      setFilenameHint(undefined);
      setRawContent(clip);
      setDeselected(new Set());
    }
  };

  const toggleRow = (idx: number) => {
    setDeselected((prev) => {
      const next = new Set(prev);
      if (next.has(idx)) next.delete(idx);
      else next.add(idx);
      return next;
    });
  };

  const handleSelectAll = () => setDeselected(new Set());
  const handleClearAll = () =>
    setDeselected(new Set(parsed.items.map((_, idx) => idx)));

  const handleEnqueue = () => {
    const chosen = selectedIndices.map((idx) => parsed.items[idx]);
    if (chosen.length === 0) return;
    sendIpcCommand({
      type: 'batch_download_files',
      items: chosen,
      queue_id: queueId || null,
      category: category || null,
    });
    setActionBanner(`${b.enqueuedBanner} (${chosen.length})`, 'success');
    onSubmitted();
  };

  return (
    <div data-testid="batch-io-import-tab" className="space-y-3.5 text-[12.5px]">
      <input
        ref={fileInputRef}
        type="file"
        accept=".ef2,.txt,.lst,text/plain"
        onChange={handleBrowserFileChange}
        className="hidden"
      />

      <div className="flex flex-wrap items-center justify-between gap-2">
        <label
          htmlFor="batch-import-textarea"
          className="font-medium text-[var(--fg-primary)]"
        >
          {b.importTextareaLabel}
        </label>
        <div className="flex items-center gap-1.5">
          <Button
            variant="outline"
            size="xs"
            data-testid="batch-import-open-file"
            onClick={() => void handleOpenFile()}
          >
            <FileUp className="h-3.5 w-3.5" />
            <span>{b.openFileBtn}</span>
          </Button>
          <Button
            variant="secondary"
            size="xs"
            onClick={() => void handlePasteClipboard()}
          >
            <ClipboardPaste className="h-3.5 w-3.5" />
            <span>{b.pasteClipboardBtn}</span>
          </Button>
        </div>
      </div>

      <textarea
        id="batch-import-textarea"
        data-testid="batch-import-textarea"
        rows={4}
        value={rawContent}
        onChange={(e) => {
          setFilenameHint(undefined);
          setRawContent(e.target.value);
          setDeselected(new Set());
        }}
        placeholder={b.importPlaceholder}
        className="num w-full rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2.5 text-[11.5px] text-[var(--fg-primary)] placeholder:text-[var(--fg-muted)] focus:border-[var(--accent-brand)] focus:outline-none"
      />

      {parsed.error && (
        <div
          role="alert"
          data-testid="batch-import-error"
          className="flex items-center gap-1.5 rounded-[var(--radius-control)] border border-[var(--status-danger)]/40 bg-red-500/10 px-2.5 py-1.5 text-[11.5px] text-[var(--status-danger)]"
        >
          <AlertCircle className="h-3.5 w-3.5 shrink-0" />
          <span>{parsed.error}</span>
        </div>
      )}

      {parsed.items.length > 0 ? (
        <div className="space-y-1.5">
          <div className="flex items-center justify-between text-[11.5px]">
            <span className="text-[var(--fg-secondary)]">
              {b.importParsedCount}:{' '}
              <strong className="num text-[var(--fg-primary)]">
                {parsed.items.length}
              </strong>{' '}
              / {b.importSelectedCount}:{' '}
              <strong
                data-testid="batch-import-selected-count"
                className="num text-[var(--accent-brand)]"
              >
                {selectedIndices.length}
              </strong>
            </span>
            <div className="flex items-center gap-1">
              <Button variant="ghost" size="xs" onClick={handleSelectAll}>
                {b.selectAll}
              </Button>
              <Button variant="ghost" size="xs" onClick={handleClearAll}>
                {b.clearAll}
              </Button>
            </div>
          </div>

          <div
            data-testid="batch-import-table"
            className="max-h-40 overflow-y-auto rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] divide-y divide-[var(--border-subtle)]/60"
          >
            {parsed.items.map((item, idx) => {
              const checked = !deselected.has(idx);
              return (
                <label
                  key={`${idx}:${item.url}`}
                  data-testid={`batch-import-row-${idx}`}
                  className="flex items-center gap-2 px-2.5 py-1.5 text-[11.5px] hover:bg-[var(--bg-hover)] cursor-pointer"
                >
                  <input
                    type="checkbox"
                    checked={checked}
                    onChange={() => toggleRow(idx)}
                    className="h-3.5 w-3.5 shrink-0 rounded accent-[var(--accent-brand)]"
                  />
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-1.5">
                      <span className="truncate font-medium text-[var(--fg-primary)]">
                        {item.filename || item.url}
                      </span>
                      {item.username && (
                        <Badge variant="accent" className="px-1 py-0 text-[9.5px]">
                          {b.metaAuth}
                        </Badge>
                      )}
                      {item.cookies && (
                        <Badge variant="neutral" className="px-1 py-0 text-[9.5px]">
                          {b.metaCookie}
                        </Badge>
                      )}
                      {item.referer && (
                        <Badge variant="neutral" className="px-1 py-0 text-[9.5px]">
                          {b.metaReferer}
                        </Badge>
                      )}
                      {item.description && (
                        <Badge variant="neutral" className="px-1 py-0 text-[9.5px]">
                          {b.metaDesc}
                        </Badge>
                      )}
                    </div>
                    {item.filename && (
                      <div className="num truncate text-[10.5px] text-[var(--fg-muted)]">
                        {item.url}
                      </div>
                    )}
                  </div>
                </label>
              );
            })}
          </div>
        </div>
      ) : (
        !parsed.error && (
          <div className="rounded-[var(--radius-control)] border border-dashed border-[var(--border-subtle)] px-3 py-4 text-center text-[11.5px] text-[var(--fg-muted)]">
            {b.importEmptyHint}
          </div>
        )
      )}

      {/* Category & Queue */}
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <div className="space-y-1">
          <label
            htmlFor="batch-import-category"
            className="block text-[12px] font-medium text-[var(--fg-secondary)]"
          >
            {b.categoryLabel}
          </label>
          <select
            id="batch-import-category"
            value={category}
            onChange={(e) => setCategory(e.target.value)}
            className="h-8 w-full rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-[12.5px]"
          >
            <option value="">{b.categoryAuto}</option>
            {categories.map((cat) => (
              <option key={cat.id} value={cat.name}>
                {cat.name}
              </option>
            ))}
          </select>
        </div>

        <div className="space-y-1">
          <label
            htmlFor="batch-import-queue"
            className="block text-[12px] font-medium text-[var(--fg-secondary)]"
          >
            {b.queueLabel}
          </label>
          <select
            id="batch-import-queue"
            value={queueId}
            onChange={(e) => setQueueId(e.target.value)}
            className="h-8 w-full rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-[12.5px]"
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

      <div className="flex justify-end pt-1">
        <Button
          variant="primary"
          size="sm"
          data-testid="batch-import-submit"
          disabled={selectedIndices.length === 0}
          onClick={handleEnqueue}
        >
          <Download className="h-3.5 w-3.5" />
          <span>
            {b.enqueueSelectedBtn}
            {selectedIndices.length > 0 ? ` (${selectedIndices.length})` : ''}
          </span>
        </Button>
      </div>
    </div>
  );
}
