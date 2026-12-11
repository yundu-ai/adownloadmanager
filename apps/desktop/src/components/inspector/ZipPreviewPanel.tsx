import { useEffect, useState } from 'react';
import { FileArchive, FileText, Folder } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { useI18n } from '@/i18n';
import { requestIpcCommand } from '@/ipc/dispatch';
import type { MessageBody, TaskStatusDto, ZipEntryInfoDto } from '@/ipc/types';
import { formatBytes } from '@/lib/format';

export interface ZipPreviewPanelProps {
  task: TaskStatusDto;
}

export function ZipPreviewPanel({ task }: ZipPreviewPanelProps) {
  const { t } = useI18n();
  const [loading, setLoading] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [preview, setPreview] = useState<{
    totalBytes: number;
    entries: ZipEntryInfoDto[];
  } | null>(null);

  useEffect(() => {
    setPreview(null);
    setErrorMsg(null);
  }, [task.task_id]);

  const handleFetchZip = async () => {
    setLoading(true);
    setErrorMsg(null);
    try {
      const reply = await requestIpcCommand<
        Extract<MessageBody, { type: 'remote_zip_preview_result' }>
      >({
        type: 'preview_remote_zip',
        url: task.url,
        headers: task.headers,
      });
      if (reply.type === 'remote_zip_preview_result') {
        setPreview({
          totalBytes: reply.total_bytes,
          entries: reply.entries,
        });
      }
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  };

  return (
    <section
      data-testid="inspector-zip-preview"
      className="rounded-[var(--radius-panel)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3"
    >
      <div className="mb-2 flex items-center justify-between gap-2">
        <span className="flex items-center gap-1.5 text-[12px] font-semibold text-[var(--fg-primary)]">
          <FileArchive className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
          {t.inspector.zipTitle}
        </span>
        <Button
          variant="secondary"
          size="xs"
          disabled={loading}
          onClick={() => void handleFetchZip()}
        >
          {loading ? t.inspector.loadingZip : t.inspector.fetchZipPreview}
        </Button>
      </div>

      {errorMsg && (
        <p className="text-[11.5px] text-[var(--status-danger)]">{errorMsg}</p>
      )}

      {!preview && !errorMsg && (
        <p className="text-[11.5px] text-[var(--fg-muted)]">{t.inspector.zipEmpty}</p>
      )}

      {preview && (
        <div>
          <div className="mb-1.5 text-[11px] text-[var(--fg-secondary)]">
            <span className="num font-medium text-[var(--fg-primary)]">
              {preview.entries.length}
            </span>{' '}
            {t.inspector.zipEntriesSummary}{' '}
            <span className="num font-medium text-[var(--fg-primary)]">
              {formatBytes(preview.totalBytes)}
            </span>
          </div>
          <div className="max-h-44 overflow-auto rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)]">
            <table className="w-full border-collapse text-left text-[11px]">
              <thead className="sticky top-0 border-b border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[10px] text-[var(--fg-muted)]">
                <tr>
                  <th className="px-2 py-1 font-medium">{t.table.name}</th>
                  <th className="px-2 py-1 text-right font-medium">
                    {t.inspector.zipCompressed}
                  </th>
                  <th className="px-2 py-1 text-right font-medium">
                    {t.inspector.zipUncompressed}
                  </th>
                </tr>
              </thead>
              <tbody>
                {preview.entries.map((entry) => (
                  <tr
                    key={entry.path}
                    className="border-b border-[var(--border-subtle)]/50 last:border-b-0"
                  >
                    <td className="max-w-[165px] truncate px-2 py-1 text-[var(--fg-primary)]">
                      <span className="inline-flex items-center gap-1.5 truncate" title={entry.path}>
                        {entry.is_dir ? (
                          <Folder className="h-3 w-3 shrink-0 text-[var(--accent-brand)]" />
                        ) : (
                          <FileText className="h-3 w-3 shrink-0 text-[var(--fg-muted)]" />
                        )}
                        <span className="truncate">{entry.path}</span>
                      </span>
                    </td>
                    <td className="num px-2 py-1 text-right text-[var(--fg-muted)] whitespace-nowrap">
                      {entry.is_dir ? '—' : formatBytes(entry.compressed_size)}
                    </td>
                    <td className="num px-2 py-1 text-right text-[var(--fg-secondary)] whitespace-nowrap">
                      {entry.is_dir ? '—' : formatBytes(entry.uncompressed_size)}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}
    </section>
  );
}
