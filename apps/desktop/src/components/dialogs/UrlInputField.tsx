import { useState } from 'react';
import { FileArchive, History, Trash2 } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { useI18n } from '@/i18n';
import { requestIpcCommand } from '@/ipc/dispatch';
import type { MessageBody, ZipEntryInfoDto } from '@/ipc/types';
import { formatBytes } from '@/lib/format';
import { isZipLikeUrl } from '@/lib/headers';
import { useUiStore } from '@/stores/ui';

export interface UrlInputFieldProps {
  url: string;
  onChangeUrl: (next: string) => void;
  getHeaders: () => Record<string, string>;
}

export function UrlInputField({
  url,
  onChangeUrl,
  getHeaders,
}: UrlInputFieldProps) {
  const { t } = useI18n();
  const urlHistory = useUiStore((s) => s.urlHistory);
  const clearUrlHistory = useUiStore((s) => s.clearUrlHistory);

  const [historyOpen, setHistoryOpen] = useState(false);
  const [zipLoading, setZipLoading] = useState(false);
  const [zipError, setZipError] = useState<string | null>(null);
  const [zipEntries, setZipEntries] = useState<ZipEntryInfoDto[] | null>(null);
  const [zipTotalBytes, setZipTotalBytes] = useState(0);

  const handlePreviewZip = async () => {
    const trimmed = url.trim();
    if (!trimmed) return;
    setZipLoading(true);
    setZipError(null);
    try {
      const reply = await requestIpcCommand<
        Extract<MessageBody, { type: 'remote_zip_preview_result' }>
      >({
        type: 'preview_remote_zip',
        url: trimmed,
        headers: getHeaders(),
      });
      if (reply.type === 'remote_zip_preview_result') {
        setZipEntries(reply.entries);
        setZipTotalBytes(reply.total_bytes);
      }
    } catch (err) {
      setZipError(err instanceof Error ? err.message : String(err));
    } finally {
      setZipLoading(false);
    }
  };

  const showZipButton = isZipLikeUrl(url);

  return (
    <div className="relative">
      <div className="mb-1 flex items-center justify-between">
        <label htmlFor="add-dl-url" className="font-medium text-[var(--fg-primary)]">
          {t.dialogs.urlLabel}
        </label>
        <div className="flex items-center gap-1.5">
          {showZipButton && (
            <Button
              variant="secondary"
              size="xs"
              disabled={zipLoading}
              onClick={() => void handlePreviewZip()}
            >
              <FileArchive className="h-3 w-3" />
              {zipLoading ? t.inspector.loadingZip : t.dialogs.previewZip}
            </Button>
          )}
          {urlHistory.length > 0 && (
            <Button
              variant="ghost"
              size="xs"
              aria-label={t.dialogs.urlHistory}
              onClick={() => setHistoryOpen((o) => !o)}
            >
              <History className="h-3 w-3" />
              {t.dialogs.urlHistory} ({urlHistory.length})
            </Button>
          )}
        </div>
      </div>

      <Input
        id="add-dl-url"
        value={url}
        onChange={(e) => {
          onChangeUrl(e.target.value);
          setZipEntries(null);
          setZipError(null);
        }}
        placeholder={t.dialogs.urlPlaceholder}
        autoFocus
      />

      {historyOpen && urlHistory.length > 0 && (
        <div
          data-testid="url-history-dropdown"
          className="mt-1 max-h-40 overflow-y-auto rounded-[var(--radius-control)] border border-[var(--border-strong)] bg-[var(--bg-surface)] p-1 shadow-md"
        >
          <div className="mb-1 flex items-center justify-between px-2 py-0.5 text-[11px] text-[var(--fg-muted)]">
            <span>{t.dialogs.urlHistory}</span>
            <button
              type="button"
              onClick={() => {
                clearUrlHistory();
                setHistoryOpen(false);
              }}
              className="inline-flex items-center gap-1 hover:text-[var(--status-danger)] cursor-pointer"
            >
              <Trash2 className="h-3 w-3" />
              {t.dialogs.clearHistory}
            </button>
          </div>
          {urlHistory.map((item) => (
            <button
              key={item}
              type="button"
              onClick={() => {
                onChangeUrl(item);
                setZipEntries(null);
                setZipError(null);
                setHistoryOpen(false);
              }}
              className="block w-full truncate rounded px-2 py-1 text-left text-[11.5px] text-[var(--fg-primary)] hover:bg-[var(--bg-hover)] cursor-pointer"
            >
              {item}
            </button>
          ))}
        </div>
      )}

      {zipError && (
        <p className="mt-1 text-[11.5px] text-[var(--status-danger)]">{zipError}</p>
      )}
      {zipEntries && (
        <div
          data-testid="add-dialog-zip-preview"
          className="mt-2 max-h-32 overflow-auto rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-2 text-[11px]"
        >
          <div className="mb-1 text-[var(--fg-secondary)]">
            <strong className="num text-[var(--fg-primary)]">{zipEntries.length}</strong>{' '}
            {t.inspector.zipEntriesSummary}{' '}
            <strong className="num text-[var(--fg-primary)]">
              {formatBytes(zipTotalBytes)}
            </strong>
          </div>
          {zipEntries.map((e) => (
            <div key={e.path} className="flex justify-between gap-2 py-0.5">
              <span className="truncate text-[var(--fg-primary)]">{e.path}</span>
              <span className="num shrink-0 text-[var(--fg-muted)]">
                {e.is_dir ? 'DIR' : formatBytes(e.uncompressed_size)}
              </span>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
