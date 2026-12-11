import {
  CopyCheck,
  FileArchive,
  FileText,
  Folder,
} from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { translateTaskStatus, useI18n } from '@/i18n';
import type {
  DownloadOfferDto,
  DuplicateUrlAction,
  DuplicateUrlPrompt,
  ZipEntryInfoDto,
} from '@/ipc/types';
import { formatBytes } from '@/lib/format';

export interface OfferDuplicateSectionProps {
  prompt: DuplicateUrlPrompt;
  onResolve: (action: DuplicateUrlAction) => void;
}

export function OfferDuplicateSection({
  prompt,
  onResolve,
}: OfferDuplicateSectionProps) {
  const { t } = useI18n();

  return (
    <section
      data-testid="offer-duplicate-panel"
      className="space-y-2.5 rounded-[var(--radius-panel)] border border-[var(--status-warning)] bg-amber-500/10 p-3"
    >
      <div className="flex items-start gap-2">
        <CopyCheck className="mt-0.5 h-4 w-4 shrink-0 text-[var(--status-warning)]" />
        <div className="min-w-0 flex-1 space-y-1">
          <div className="font-semibold text-[var(--fg-primary)]">
            {t.dialogs.duplicateTitle}
          </div>
          <p className="text-[11.5px] text-[var(--fg-secondary)]">
            {t.dialogs.duplicateDesc}
          </p>
          <div className="flex flex-wrap items-center gap-2 pt-0.5 text-[11.5px]">
            <span className="text-[var(--fg-muted)]">{t.dialogs.existingTaskLabel}:</span>
            <span className="font-medium">{prompt.existing_filename}</span>
            <Badge variant="neutral">
              {translateTaskStatus(prompt.existing_status, t)}
            </Badge>
          </div>
          <div className="text-[11.5px]">
            <span className="text-[var(--fg-muted)]">{t.dialogs.suggestedNameLabel}: </span>
            <span className="font-medium text-[var(--accent-brand)]">
              {prompt.suggested_filename}
            </span>
          </div>
        </div>
      </div>
      <div className="grid grid-cols-2 gap-1.5">
        <Button variant="primary" size="xs" onClick={() => onResolve('open_existing')}>
          {t.dialogs.dupOpenExisting}
        </Button>
        <Button variant="secondary" size="xs" onClick={() => onResolve('download_as_new')}>
          {t.dialogs.dupDownloadAsNew}
        </Button>
        <Button variant="outline" size="xs" onClick={() => onResolve('overwrite_existing')}>
          {t.dialogs.dupOverwrite}
        </Button>
        <Button variant="ghost" size="xs" onClick={() => onResolve('cancel')}>
          {t.dialogs.dupCancel}
        </Button>
      </div>
    </section>
  );
}

export interface OfferSummaryPanelProps {
  offer: DownloadOfferDto;
  showZipButton: boolean;
  zipLoading: boolean;
  zipError: string | null;
  zipPreview: { totalBytes: number; entries: ZipEntryInfoDto[] } | null;
  onPreviewZip: () => void;
}

export function OfferSummaryPanel({
  offer,
  showZipButton,
  zipLoading,
  zipError,
  zipPreview,
  onPreviewZip,
}: OfferSummaryPanelProps) {
  const { t } = useI18n();

  const prefetchPct =
    offer.file_size && offer.file_size > 0
      ? Math.min(100, (offer.prefetched_bytes / offer.file_size) * 100)
      : offer.prefetch_status === 'completed'
        ? 100
        : offer.prefetched_bytes > 0
          ? 35
          : 0;

  const prefetchLabel = (() => {
    switch (offer.prefetch_status) {
      case 'prefetching':
        return t.windows.prefetchStatusPrefetching;
      case 'buffered':
        return t.windows.prefetchStatusBuffered;
      case 'completed':
        return t.windows.prefetchStatusCompleted;
      case 'failed':
        return t.windows.prefetchStatusFailed;
      default:
        return offer.prefetch_status ?? '';
    }
  })();

  return (
    <div className="space-y-2 rounded-[var(--radius-panel)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3">
      <div className="break-all text-[11.5px] text-[var(--fg-primary)] select-text">
        {offer.url}
      </div>

      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-1.5">
          <Badge variant="neutral" className="num">
            {offer.file_size != null
              ? formatBytes(offer.file_size)
              : t.windows.fileSizeUnknown}
          </Badge>
          <Badge
            variant={
              offer.supports_range === true
                ? 'success'
                : offer.supports_range === false
                  ? 'warning'
                  : 'neutral'
            }
          >
            {offer.supports_range === true
              ? t.windows.resumableYes
              : offer.supports_range === false
                ? t.windows.resumableNo
                : t.windows.resumableUnknown}
          </Badge>
          {offer.method && offer.method !== 'GET' && (
            <Badge variant="accent">{offer.method}</Badge>
          )}
        </div>

        {showZipButton && (
          <Button
            variant="secondary"
            size="xs"
            disabled={zipLoading}
            onClick={onPreviewZip}
          >
            <FileArchive className="h-3.5 w-3.5" />
            {zipLoading ? t.inspector.loadingZip : t.dialogs.previewZip}
          </Button>
        )}
      </div>

      {(offer.prefetch_status || offer.prefetched_bytes > 0) && (
        <div
          data-testid="offer-prefetch-progress"
          className="space-y-1 border-t border-[var(--border-subtle)] pt-2"
        >
          <div className="flex items-center justify-between text-[11px]">
            <span className="font-medium text-[var(--fg-secondary)]">
              {t.windows.prefetchLabel}
            </span>
            <span className="num flex items-center gap-1.5">
              <Badge
                variant={
                  offer.prefetch_status === 'completed'
                    ? 'success'
                    : offer.prefetch_status === 'failed'
                      ? 'danger'
                      : 'accent'
                }
                className="px-1.5 py-0 text-[10px]"
              >
                {prefetchLabel}
              </Badge>
              <span className="text-[var(--fg-primary)]">
                {formatBytes(offer.prefetched_bytes)}
                {offer.file_size != null ? ` / ${formatBytes(offer.file_size)}` : ''}
              </span>
            </span>
          </div>
          <div className="h-1.5 w-full overflow-hidden rounded-full bg-[var(--bg-muted)]">
            <div
              className="h-full rounded-full bg-[var(--accent-brand)] transition-[width] duration-200"
              style={{ width: `${prefetchPct}%` }}
            />
          </div>
        </div>
      )}

      {zipError && (
        <p className="text-[11px] text-[var(--status-danger)]">{zipError}</p>
      )}

      {zipPreview && (
        <div
          data-testid="offer-zip-preview"
          className="max-h-32 overflow-y-auto rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-1.5 text-[11px]"
        >
          <div className="mb-1 px-1 text-[10.5px] text-[var(--fg-muted)]">
            {zipPreview.entries.length} {t.inspector.zipEntriesSummary}{' '}
            <span className="num font-medium text-[var(--fg-primary)]">
              {formatBytes(zipPreview.totalBytes)}
            </span>
          </div>
          {zipPreview.entries.map((entry) => (
            <div
              key={entry.path}
              className="flex items-center justify-between gap-2 rounded px-1.5 py-0.5 hover:bg-[var(--bg-hover)]"
            >
              <span className="flex min-w-0 items-center gap-1.5 truncate">
                {entry.is_dir ? (
                  <Folder className="h-3 w-3 shrink-0 text-[var(--accent-brand)]" />
                ) : (
                  <FileText className="h-3 w-3 shrink-0 text-[var(--fg-muted)]" />
                )}
                <span className="truncate">{entry.path}</span>
              </span>
              <span className="num shrink-0 text-[var(--fg-muted)]">
                {entry.is_dir ? '—' : formatBytes(entry.uncompressed_size)}
              </span>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
