import { useEffect, useMemo, useRef, useState } from 'react';
import { useGSAP } from '@gsap/react';
import gsap from 'gsap';
import {
  Download,
  FolderOpen,
  HardDriveDownload,
  Pin,
  X,
} from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { useI18n } from '@/i18n';
import { requestIpcCommand, sendIpcCommand } from '@/ipc/dispatch';
import type {
  ConflictPolicy,
  DuplicateUrlAction,
  MessageBody,
  OfferAction,
  ZipEntryInfoDto,
} from '@/ipc/types';
import { isZipLikeUrl } from '@/lib/headers';
import {
  closeCurrentWindow,
  isTauriRuntime,
  pickFolder,
  setWindowTitle,
} from '@/lib/tauriBridge';
import { useCategoriesStore } from '@/stores/categories';
import { useQueuesStore } from '@/stores/queues';
import { useSettingsStore } from '@/stores/settings';
import { useTasksStore } from '@/stores/tasks';
import { shouldReduceMotion, useUiStore } from '@/stores/ui';
import { OfferDuplicateSection, OfferSummaryPanel } from './offer/SummaryPanel';

gsap.registerPlugin(useGSAP);

export interface OfferWindowProps {
  offerId?: string;
  standalone?: boolean;
  onClose?: () => void;
}

function resolveCategoryDir(baseDownloadDir: string, catDir: string): string {
  const trimmed = catDir.trim();
  if (!trimmed) return baseDownloadDir;
  if (/^(?:[A-Za-z]:[\\/]|\/)/.test(trimmed)) return trimmed;
  if (!baseDownloadDir) return trimmed;
  const sep = baseDownloadDir.includes('\\') ? '\\' : '/';
  return `${baseDownloadDir.replace(/[\\/]+$/, '')}${sep}${trimmed.replace(/^[\\/]+/, '')}`;
}

export function OfferWindow({
  offerId,
  standalone = false,
  onClose,
}: OfferWindowProps) {
  const { t } = useI18n();
  const rootRef = useRef<HTMLDivElement>(null);
  const hadOfferRef = useRef(false);

  const pendingOffers = useQueuesStore((s) => s.pendingOffers);
  const duplicatePrompts = useQueuesStore((s) => s.duplicatePrompts);
  const removePendingOffer = useQueuesStore((s) => s.removePendingOffer);
  const removeDuplicatePrompt = useQueuesStore((s) => s.removeDuplicatePrompt);
  const queues = useQueuesStore((s) => s.queues);
  const categories = useCategoriesStore((s) => s.categories);
  const settings = useSettingsStore((s) => s.settings);
  const selectOnly = useTasksStore((s) => s.selectOnly);
  const reducedMotion = useUiStore((s) => s.reducedMotion);

  const offer = useMemo(
    () =>
      offerId
        ? pendingOffers.find((o) => o.offer_id === offerId) ?? null
        : pendingOffers[0] ?? null,
    [offerId, pendingOffers],
  );

  const duplicatePrompt = useMemo(
    () =>
      duplicatePrompts.find(
        (p) =>
          (offerId && p.pending_id === offerId) ||
          (offer && p.url === offer.url),
      ) ?? null,
    [duplicatePrompts, offer, offerId],
  );

  const downloadQueues = useMemo(
    () => queues.filter((q) => q.queue_type === 'download'),
    [queues],
  );

  const [filename, setFilename] = useState('');
  const [category, setCategory] = useState('');
  const [saveDir, setSaveDir] = useState('');
  const [queueId, setQueueId] = useState('main');
  const [conflictPolicy, setConflictPolicy] = useState<ConflictPolicy>('auto_rename');
  const [description, setDescription] = useState('');
  const [expectedChecksum, setExpectedChecksum] = useState('');

  const [zipLoading, setZipLoading] = useState(false);
  const [zipError, setZipError] = useState<string | null>(null);
  const [zipPreview, setZipPreview] = useState<{
    totalBytes: number;
    entries: ZipEntryInfoDto[];
  } | null>(null);

  useEffect(() => {
    if (!offer) return;
    hadOfferRef.current = true;
    setFilename(offer.filename);
    setCategory(offer.category);
    setSaveDir(offer.save_dir);
    setQueueId(offer.queue_id || 'main');
    setConflictPolicy(offer.conflict_policy);
    setDescription('');
    setExpectedChecksum('');
    setZipPreview(null);
    setZipError(null);
  }, [offer?.offer_id]);

  useEffect(() => {
    if (!standalone) return;
    if (offer) {
      void setWindowTitle(`${t.windows.offerTitle} — ${offer.filename}`);
    } else if (duplicatePrompt) {
      void setWindowTitle(t.dialogs.duplicateTitle);
    } else if (hadOfferRef.current) {
      void closeCurrentWindow();
    }
  }, [standalone, offer, duplicatePrompt, t]);

  // Poll live prefetch buffer progress while background prefetching is active.
  useEffect(() => {
    if (!offer || offer.prefetch_status !== 'prefetching') return;
    const timer = window.setInterval(() => {
      sendIpcCommand({ type: 'list_pending_offers' });
    }, 500);
    return () => window.clearInterval(timer);
  }, [offer?.offer_id, offer?.prefetch_status]);

  useGSAP(
    () => {
      if (!rootRef.current || shouldReduceMotion(reducedMotion)) return;
      gsap.fromTo(
        rootRef.current,
        { opacity: 0.84, y: 6, scale: 0.99 },
        {
          opacity: 1,
          y: 0,
          scale: 1,
          duration: 0.16,
          ease: 'power2.out',
          clearProps: 'transform,opacity',
        },
      );
    },
    { scope: rootRef, dependencies: [offer?.offer_id, duplicatePrompt?.pending_id, reducedMotion] },
  );

  const dismissWindow = () => {
    onClose?.();
    if (standalone) {
      void closeCurrentWindow();
    }
  };

  const handleCategoryChange = (nextCategory: string) => {
    setCategory(nextCategory);
    const matched = categories.find((c) => c.name === nextCategory);
    if (matched) {
      setSaveDir(resolveCategoryDir(settings?.download_dir ?? '', matched.save_dir));
    }
  };

  const handleBrowseDir = async () => {
    const picked = await pickFolder({
      title: t.dialogs.saveDirLabel,
      defaultPath: saveDir || undefined,
    });
    if (picked) setSaveDir(picked);
  };

  const handlePreviewZip = async () => {
    if (!offer) return;
    setZipLoading(true);
    setZipError(null);
    try {
      const reply = await requestIpcCommand<
        Extract<MessageBody, { type: 'remote_zip_preview_result' }>
      >({
        type: 'preview_remote_zip',
        url: offer.url,
        headers: offer.referer ? { Referer: offer.referer } : {},
      });
      if (reply.type === 'remote_zip_preview_result') {
        setZipPreview({ totalBytes: reply.total_bytes, entries: reply.entries });
      }
    } catch (err) {
      setZipError(err instanceof Error ? err.message : String(err));
    } finally {
      setZipLoading(false);
    }
  };

  const handleRespond = (action: OfferAction) => {
    if (!offer) return;
    if (action === 'reject') {
      sendIpcCommand({
        type: 'respond_download_offer',
        offer_id: offer.offer_id,
        action: 'reject',
      });
    } else {
      sendIpcCommand({
        type: 'respond_download_offer',
        offer_id: offer.offer_id,
        action,
        filename: filename.trim() || offer.filename,
        category: category.trim() || offer.category,
        save_dir: saveDir.trim() || offer.save_dir,
        queue_id: queueId || 'main',
        conflict_policy: conflictPolicy,
        description: description.trim() || null,
        expected_checksum: expectedChecksum.trim() || null,
      });
    }
    removePendingOffer(offer.offer_id);
    dismissWindow();
  };

  const handleResolveDuplicate = (action: DuplicateUrlAction) => {
    if (!duplicatePrompt) return;
    sendIpcCommand({
      type: 'resolve_duplicate_url',
      pending_id: duplicatePrompt.pending_id,
      action,
    });
    if (action === 'open_existing' && duplicatePrompt.existing_task_id) {
      selectOnly(duplicatePrompt.existing_task_id);
    }
    removeDuplicatePrompt(duplicatePrompt.pending_id);
    if (!offer) {
      dismissWindow();
    }
  };

  if (!offer && !duplicatePrompt) {
    return (
      <div
        data-testid="offer-window-empty"
        className="flex h-full w-full flex-col items-center justify-center gap-2 bg-[var(--bg-surface)] p-6 text-[12.5px] text-[var(--fg-secondary)]"
      >
        <Download className="h-5 w-5 text-[var(--accent-brand)]" />
        <span>{t.windows.offerWaiting}</span>
      </div>
    );
  }

  const showZipButton =
    Boolean(offer) &&
    (isZipLikeUrl(offer!.url) || filename.trim().toLowerCase().endsWith('.zip'));

  return (
    <div
      ref={rootRef}
      data-testid="offer-window"
      className="flex h-full w-full flex-col overflow-hidden bg-[var(--bg-surface)] text-[var(--fg-primary)]"
    >
      <div className="flex shrink-0 items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-4 py-2.5">
        <div className="flex min-w-0 items-center gap-2">
          <HardDriveDownload className="h-4 w-4 shrink-0 text-[var(--accent-brand)]" />
          <h1 className="truncate text-[13.5px] font-semibold">
            {offer ? t.windows.offerTitle : t.dialogs.duplicateTitle}
          </h1>
          <Badge variant="accent" className="shrink-0 gap-1 px-1.5 py-0 text-[10px]">
            <Pin className="h-2.5 w-2.5" />
            {t.windows.pinTop}
          </Badge>
        </div>
        {onClose && (
          <Button
            variant="ghost"
            size="icon"
            aria-label={t.windows.closeWindow}
            onClick={() => (offer ? handleRespond('reject') : handleResolveDuplicate('cancel'))}
          >
            <X className="h-4 w-4" />
          </Button>
        )}
      </div>

      <div className="min-h-0 flex-1 space-y-3 overflow-y-auto p-4 text-[12.5px]">
        {duplicatePrompt && (
          <OfferDuplicateSection
            prompt={duplicatePrompt}
            onResolve={handleResolveDuplicate}
          />
        )}

        {offer && (
          <>
            <OfferSummaryPanel
              offer={offer}
              showZipButton={showZipButton}
              zipLoading={zipLoading}
              zipError={zipError}
              zipPreview={zipPreview}
              onPreviewZip={() => void handlePreviewZip()}
            />

            <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
              <div>
                <label htmlFor="offer-filename" className="mb-1 block font-medium">
                  {t.dialogs.filenameLabel}
                </label>
                <Input
                  id="offer-filename"
                  value={filename}
                  onChange={(e) => setFilename(e.target.value)}
                />
              </div>
              <div>
                <label htmlFor="offer-category" className="mb-1 block font-medium">
                  {t.dialogs.categoryLabel}
                </label>
                <select
                  id="offer-category"
                  value={category}
                  onChange={(e) => handleCategoryChange(e.target.value)}
                  className="h-8 w-full rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-[12.5px] text-[var(--fg-primary)] focus:border-[var(--accent-brand)] focus:outline-none"
                >
                  {!categories.some((c) => c.name === category) && category && (
                    <option value={category}>{category}</option>
                  )}
                  {categories.map((cat) => (
                    <option key={cat.id} value={cat.name}>
                      {cat.name}
                    </option>
                  ))}
                </select>
              </div>
            </div>

            <div>
              <label htmlFor="offer-savedir" className="mb-1 block font-medium">
                {t.dialogs.saveDirLabel}
              </label>
              <div className="flex items-center gap-1.5">
                <Input
                  id="offer-savedir"
                  value={saveDir}
                  onChange={(e) => setSaveDir(e.target.value)}
                  className="flex-1"
                />
                <Button
                  variant="secondary"
                  size="sm"
                  title={!isTauriRuntime() ? t.dialogs.browseFallbackHint : undefined}
                  onClick={() => void handleBrowseDir()}
                >
                  <FolderOpen className="h-3.5 w-3.5" />
                  {t.dialogs.browse}
                </Button>
              </div>
            </div>

            <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
              <div>
                <label htmlFor="offer-queue" className="mb-1 block font-medium">
                  {t.dialogs.queueLabel}
                </label>
                <select
                  id="offer-queue"
                  value={queueId}
                  onChange={(e) => setQueueId(e.target.value)}
                  className="h-8 w-full rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-[12.5px] text-[var(--fg-primary)] focus:border-[var(--accent-brand)] focus:outline-none"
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

              <div>
                <label htmlFor="offer-conflict" className="mb-1 block font-medium">
                  {t.windows.conflictPolicyLabel}
                </label>
                <select
                  id="offer-conflict"
                  value={conflictPolicy}
                  onChange={(e) => setConflictPolicy(e.target.value as ConflictPolicy)}
                  className="h-8 w-full rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-[12.5px] text-[var(--fg-primary)] focus:border-[var(--accent-brand)] focus:outline-none"
                >
                  <option value="auto_rename">{t.windows.conflictAutoRename}</option>
                  <option value="overwrite">{t.windows.conflictOverwrite}</option>
                  <option value="skip">{t.windows.conflictSkip}</option>
                  <option value="ask">{t.windows.conflictAsk}</option>
                </select>
              </div>
            </div>

            <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
              <div>
                <label htmlFor="offer-description" className="mb-1 block font-medium">
                  {t.windows.descriptionLabel}
                </label>
                <Input
                  id="offer-description"
                  value={description}
                  onChange={(e) => setDescription(e.target.value)}
                  placeholder={t.windows.descriptionPlaceholder}
                />
              </div>
              <div>
                <label htmlFor="offer-checksum" className="mb-1 block font-medium">
                  {t.dialogs.expectedChecksumLabel}
                </label>
                <Input
                  id="offer-checksum"
                  value={expectedChecksum}
                  onChange={(e) => setExpectedChecksum(e.target.value)}
                  placeholder="sha256:..."
                  className="num"
                />
              </div>
            </div>
          </>
        )}
      </div>

      {offer && (
        <div className="flex shrink-0 items-center justify-between gap-2 border-t border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-4 py-2.5">
          <Button variant="ghost" size="sm" onClick={() => handleRespond('reject')}>
            {t.windows.cancelOffer}
          </Button>
          <div className="flex items-center gap-2">
            <Button variant="secondary" size="sm" onClick={() => handleRespond('download_later')}>
              {t.windows.downloadLater}
            </Button>
            <Button variant="primary" size="sm" onClick={() => handleRespond('start_now')}>
              {t.windows.startNow}
            </Button>
          </div>
        </div>
      )}
    </div>
  );
}
