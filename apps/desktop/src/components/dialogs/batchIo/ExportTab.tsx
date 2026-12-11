import { useState } from 'react';
import { AlertCircle, Check, Copy, FileDown, Loader2 } from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { useI18n } from '@/i18n';
import { requestIpcCommand } from '@/ipc/dispatch';
import type { MessageBody } from '@/ipc/types';
import { isTauriRuntime, pickSaveFile, writeExportFile } from '@/lib/tauriBridge';
import { cn } from '@/lib/utils';
import { useQueuesStore } from '@/stores/queues';
import { useTasksStore } from '@/stores/tasks';

type ExportScope = 'all' | 'selected' | 'queue';
type ExportFormat = 'ef2' | 'txt';

function triggerBrowserDownload(filename: string, content: string): void {
  const blob = new Blob([content], { type: 'text/plain;charset=utf-8' });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement('a');
  anchor.href = url;
  anchor.download = filename;
  document.body.appendChild(anchor);
  anchor.click();
  document.body.removeChild(anchor);
  URL.revokeObjectURL(url);
}

export function ExportTab() {
  const { t } = useI18n();
  const b = t.batchIo;

  const queues = useQueuesStore((s) => s.queues);
  const selectedIds = useTasksStore((s) => s.selectedIds);

  const [scope, setScope] = useState<ExportScope>('all');
  const [queueId, setQueueId] = useState(() => queues[0]?.queue_id ?? 'main');
  const [format, setFormat] = useState<ExportFormat>('ef2');
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [preview, setPreview] = useState<{
    format: string;
    content: string;
    count: number;
  } | null>(null);
  const [statusNotice, setStatusNotice] = useState<string | null>(null);

  const handleGenerate = async () => {
    setLoading(true);
    setError(null);
    setStatusNotice(null);
    try {
      const resp = await requestIpcCommand<
        Extract<MessageBody, { type: 'exported_tasks' }>
      >({
        type: 'export_tasks',
        format,
        task_ids: scope === 'selected' ? selectedIds : [],
        queue_id: scope === 'queue' ? queueId : null,
      });
      setPreview({
        format: resp.format,
        content: resp.content,
        count: resp.count,
      });
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  };

  const handleSaveFile = async () => {
    if (!preview) return;
    const ext = preview.format === 'ef2' ? 'ef2' : 'txt';
    const defaultName = `adm-tasks.${ext}`;

    if (isTauriRuntime()) {
      const dest = await pickSaveFile({
        title: b.saveFileBtn,
        defaultName,
      });
      if (!dest) return;
      const finalPath = dest.toLowerCase().endsWith(`.${ext}`)
        ? dest
        : `${dest}.${ext}`;
      const ok = await writeExportFile(finalPath, preview.content);
      if (ok) {
        setStatusNotice(b.savedFileNotice);
      }
      return;
    }

    triggerBrowserDownload(defaultName, preview.content);
    setStatusNotice(b.savedFileNotice);
  };

  const handleCopy = async () => {
    if (!preview) return;
    try {
      await navigator.clipboard?.writeText(preview.content);
      setStatusNotice(b.copiedNotice);
    } catch {
      // Ignore clipboard write restrictions.
    }
  };

  return (
    <div data-testid="batch-io-export-tab" className="space-y-4 text-[12.5px]">
      {/* Scope Selection */}
      <div className="space-y-2">
        <div className="font-medium text-[var(--fg-primary)]">
          {b.exportScopeLabel}
        </div>
        <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
          <label
            className={cn(
              'flex items-center gap-2 rounded-[var(--radius-control)] border px-3 py-2 cursor-pointer',
              scope === 'all'
                ? 'border-[var(--accent-brand)] bg-[var(--accent-soft)]/70'
                : 'border-[var(--border-subtle)] bg-[var(--bg-canvas)]',
            )}
          >
            <input
              type="radio"
              name="export-scope"
              data-testid="export-scope-all"
              checked={scope === 'all'}
              onChange={() => setScope('all')}
              className="accent-[var(--accent-brand)]"
            />
            <span>{b.scopeAll}</span>
          </label>

          <label
            className={cn(
              'flex items-center gap-2 rounded-[var(--radius-control)] border px-3 py-2',
              selectedIds.length === 0
                ? 'cursor-not-allowed border-[var(--border-subtle)] bg-[var(--bg-muted)]/60 opacity-60'
                : scope === 'selected'
                  ? 'cursor-pointer border-[var(--accent-brand)] bg-[var(--accent-soft)]/70'
                  : 'cursor-pointer border-[var(--border-subtle)] bg-[var(--bg-canvas)]',
            )}
          >
            <input
              type="radio"
              name="export-scope"
              data-testid="export-scope-selected"
              disabled={selectedIds.length === 0}
              checked={scope === 'selected'}
              onChange={() => setScope('selected')}
              className="accent-[var(--accent-brand)]"
            />
            <span>
              {b.scopeSelected} ({selectedIds.length})
            </span>
          </label>

          <label
            className={cn(
              'flex items-center gap-2 rounded-[var(--radius-control)] border px-3 py-2 cursor-pointer',
              scope === 'queue'
                ? 'border-[var(--accent-brand)] bg-[var(--accent-soft)]/70'
                : 'border-[var(--border-subtle)] bg-[var(--bg-canvas)]',
            )}
          >
            <input
              type="radio"
              name="export-scope"
              data-testid="export-scope-queue"
              checked={scope === 'queue'}
              onChange={() => setScope('queue')}
              className="accent-[var(--accent-brand)]"
            />
            <span>{b.scopeQueue}</span>
          </label>
        </div>

        {scope === 'queue' && (
          <select
            aria-label={b.scopeQueue}
            data-testid="export-queue-select"
            value={queueId}
            onChange={(e) => setQueueId(e.target.value)}
            className="h-8 w-full max-w-xs rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-[12.5px]"
          >
            {queues.length === 0 ? (
              <option value="main">Main Queue</option>
            ) : (
              queues.map((q) => (
                <option key={q.queue_id} value={q.queue_id}>
                  {q.name}
                </option>
              ))
            )}
          </select>
        )}
      </div>

      {/* Format Selection */}
      <div className="space-y-2">
        <div className="font-medium text-[var(--fg-primary)]">
          {b.exportFormatLabel}
        </div>
        <div className="space-y-1.5">
          <label className="flex items-center gap-2 rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 cursor-pointer">
            <input
              type="radio"
              name="export-format"
              data-testid="export-format-ef2"
              checked={format === 'ef2'}
              onChange={() => setFormat('ef2')}
              className="accent-[var(--accent-brand)]"
            />
            <span>{b.formatEf2}</span>
          </label>
          <label className="flex items-center gap-2 rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 cursor-pointer">
            <input
              type="radio"
              name="export-format"
              data-testid="export-format-txt"
              checked={format === 'txt'}
              onChange={() => setFormat('txt')}
              className="accent-[var(--accent-brand)]"
            />
            <span>{b.formatTxt}</span>
          </label>
        </div>
      </div>

      <div className="flex items-center gap-2">
        <Button
          variant="primary"
          size="sm"
          data-testid="export-generate-btn"
          disabled={loading}
          onClick={() => void handleGenerate()}
        >
          {loading ? (
            <Loader2 className="h-3.5 w-3.5 animate-spin" />
          ) : (
            <FileDown className="h-3.5 w-3.5" />
          )}
          <span>{loading ? b.exportLoading : b.generateExportBtn}</span>
        </Button>

        {statusNotice && (
          <span className="inline-flex items-center gap-1 text-[12px] text-[var(--status-success)]">
            <Check className="h-3.5 w-3.5" />
            <span>{statusNotice}</span>
          </span>
        )}
      </div>

      {error && (
        <div
          role="alert"
          className="flex items-center gap-1.5 rounded-[var(--radius-control)] border border-[var(--status-danger)]/40 bg-red-500/10 px-2.5 py-1.5 text-[11.5px] text-[var(--status-danger)]"
        >
          <AlertCircle className="h-3.5 w-3.5 shrink-0" />
          <span>{error}</span>
        </div>
      )}

      {/* Preview Output + Save / Copy */}
      {preview && (
        <div className="space-y-2">
          <div className="flex items-center justify-between">
            <div className="flex items-center gap-2">
              <span className="text-[12px] font-medium text-[var(--fg-secondary)]">
                {b.exportPreviewLabel}
              </span>
              <Badge variant="accent" data-testid="export-count-badge">
                {b.exportCountBadge}: {preview.count}
              </Badge>
            </div>

            <div className="flex items-center gap-1.5">
              <Button
                variant="outline"
                size="xs"
                data-testid="export-copy-btn"
                onClick={() => void handleCopy()}
              >
                <Copy className="h-3.5 w-3.5" />
                <span>{b.copyClipboardBtn}</span>
              </Button>
              <Button
                variant="secondary"
                size="xs"
                data-testid="export-save-file-btn"
                onClick={() => void handleSaveFile()}
              >
                <FileDown className="h-3.5 w-3.5" />
                <span>{b.saveFileBtn}</span>
              </Button>
            </div>
          </div>

          <textarea
            readOnly
            rows={7}
            data-testid="export-preview-output"
            value={preview.content}
            className="num w-full rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-2.5 text-[11.5px] text-[var(--fg-primary)] focus:outline-none"
          />
        </div>
      )}
    </div>
  );
}
