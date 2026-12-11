import { useMemo, useState } from 'react';
import { AlertCircle, Download, Lock } from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { useI18n } from '@/i18n';
import { sendIpcCommand } from '@/ipc/dispatch';
import type { BatchDownloadItem } from '@/ipc/types';
import {
  DEFAULT_MAX_BATCH_ITEMS,
  tryExpandBatchPattern,
} from '@/lib/batchPattern';
import { useCategoriesStore } from '@/stores/categories';
import { useQueuesStore } from '@/stores/queues';
import { useUiStore } from '@/stores/ui';

export interface PatternTabProps {
  onSubmitted: () => void;
}

const PREVIEW_LIMIT = 100;

export function PatternTab({ onSubmitted }: PatternTabProps) {
  const { t } = useI18n();
  const b = t.batchIo;

  const categories = useCategoriesStore((s) => s.categories);
  const queues = useQueuesStore((s) => s.queues);
  const downloadQueues = useMemo(
    () => queues.filter((q) => q.queue_type === 'download'),
    [queues],
  );
  const setActionBanner = useUiStore((s) => s.setActionBanner);

  const [pattern, setPattern] = useState('');
  const [referer, setReferer] = useState('');
  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const [category, setCategory] = useState('');
  const [queueId, setQueueId] = useState(() => downloadQueues[0]?.queue_id ?? 'main');
  const [startNow, setStartNow] = useState(true);

  const expanded = useMemo(() => {
    if (!pattern.trim()) return { urls: [] as string[], error: null as string | null };
    return tryExpandBatchPattern(pattern, DEFAULT_MAX_BATCH_ITEMS);
  }, [pattern]);

  const previewUrls = useMemo(
    () => expanded.urls.slice(0, PREVIEW_LIMIT),
    [expanded.urls],
  );

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    if (expanded.error || expanded.urls.length === 0) return;

    const cleanReferer = referer.trim() || null;
    const cleanUser = username.trim() || null;
    const cleanPass = cleanUser ? password : null;

    const items: BatchDownloadItem[] = expanded.urls.map((url) => ({
      url,
      ...(cleanReferer ? { referer: cleanReferer } : {}),
      ...(cleanUser ? { username: cleanUser, password: cleanPass } : {}),
    }));

    sendIpcCommand({
      type: 'batch_download_files',
      items,
      queue_id: queueId || null,
      category: category || null,
    });

    if (startNow && queueId) {
      const targetQueue = queues.find((q) => q.queue_id === queueId);
      if (targetQueue && !targetQueue.running) {
        sendIpcCommand({ type: 'start_queue', queue_id: queueId });
      }
    }

    setActionBanner(`${b.enqueuedBanner} (${items.length})`, 'success');
    onSubmitted();
  };

  return (
    <form
      onSubmit={handleSubmit}
      data-testid="batch-io-pattern-tab"
      className="space-y-4 text-[12.5px]"
    >
      {/* URL Pattern Input */}
      <div className="space-y-1.5">
        <div className="flex items-center justify-between gap-2">
          <label
            htmlFor="batch-pattern-url"
            className="font-medium text-[var(--fg-primary)]"
          >
            {b.patternUrlLabel}
          </label>
          {expanded.urls.length > 0 && !expanded.error && (
            <Badge variant="accent" data-testid="batch-pattern-count">
              {b.generatedCountLabel}: {expanded.urls.length} {b.itemsUnit}
            </Badge>
          )}
        </div>
        <Input
          id="batch-pattern-url"
          data-testid="batch-pattern-url-input"
          placeholder={b.patternUrlPlaceholder}
          value={pattern}
          onChange={(e) => setPattern(e.target.value)}
          className="num"
        />
        <p className="text-[11.5px] text-[var(--fg-muted)]">{b.patternSyntaxHint}</p>
        {expanded.error && (
          <div
            role="alert"
            data-testid="batch-pattern-error"
            className="flex items-center gap-1.5 rounded-[var(--radius-control)] border border-[var(--status-danger)]/40 bg-red-500/10 px-2.5 py-1.5 text-[11.5px] text-[var(--status-danger)]"
          >
            <AlertCircle className="h-3.5 w-3.5 shrink-0" />
            <span>{expanded.error}</span>
          </div>
        )}
      </div>

      {/* Live First-100 Preview Table */}
      {previewUrls.length > 0 && (
        <div className="space-y-1">
          <div className="flex items-center justify-between text-[11.5px] text-[var(--fg-secondary)]">
            <span>{b.previewHeading}</span>
            {expanded.urls.length > PREVIEW_LIMIT && (
              <span className="text-[11px] text-[var(--fg-muted)]">
                {b.previewTruncatedNote}
              </span>
            )}
          </div>
          <div
            data-testid="batch-pattern-preview"
            className="max-h-36 overflow-y-auto rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)]"
          >
            <table className="w-full border-collapse text-[11.5px]">
              <tbody className="divide-y divide-[var(--border-subtle)]/50">
                {previewUrls.map((url, idx) => (
                  <tr key={`${idx}:${url}`}>
                    <td className="num w-10 px-2 py-1 text-right text-[var(--fg-muted)]">
                      {idx + 1}
                    </td>
                    <td className="num truncate px-2 py-1 text-[var(--fg-primary)]">
                      {url}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}

      {/* Optional Referer & Server Credentials */}
      <div className="space-y-3 rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3">
        <div className="space-y-1">
          <label
            htmlFor="batch-pattern-referer"
            className="block text-[12px] font-medium text-[var(--fg-secondary)]"
          >
            {b.refererLabel}
          </label>
          <Input
            id="batch-pattern-referer"
            data-testid="batch-pattern-referer"
            placeholder={b.refererPlaceholder}
            value={referer}
            onChange={(e) => setReferer(e.target.value)}
            className="num bg-[var(--bg-surface)]"
          />
        </div>

        <div className="space-y-1.5">
          <div className="flex items-center gap-1.5 text-[12px] font-medium text-[var(--fg-secondary)]">
            <Lock className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
            <span>{b.credentialsHeading}</span>
          </div>
          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
            <Input
              id="batch-pattern-username"
              data-testid="batch-pattern-username"
              aria-label={b.usernameLabel}
              placeholder={b.usernameLabel}
              value={username}
              onChange={(e) => setUsername(e.target.value)}
              className="bg-[var(--bg-surface)]"
            />
            <Input
              id="batch-pattern-password"
              data-testid="batch-pattern-password"
              type="password"
              aria-label={b.passwordLabel}
              placeholder={b.passwordLabel}
              value={password}
              onChange={(e) => setPassword(e.target.value)}
              className="bg-[var(--bg-surface)]"
            />
          </div>
        </div>
      </div>

      {/* Category, Queue & Start Now */}
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <div className="space-y-1">
          <label
            htmlFor="batch-pattern-category"
            className="block text-[12px] font-medium text-[var(--fg-secondary)]"
          >
            {b.categoryLabel}
          </label>
          <select
            id="batch-pattern-category"
            data-testid="batch-pattern-category"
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
            htmlFor="batch-pattern-queue"
            className="block text-[12px] font-medium text-[var(--fg-secondary)]"
          >
            {b.queueLabel}
          </label>
          <select
            id="batch-pattern-queue"
            data-testid="batch-pattern-queue"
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

      <div className="flex flex-wrap items-center justify-between gap-3 pt-1">
        <label className="flex items-center gap-2 text-[12px] text-[var(--fg-primary)] cursor-pointer">
          <input
            type="checkbox"
            data-testid="batch-pattern-start-now"
            checked={startNow}
            onChange={(e) => setStartNow(e.target.checked)}
            className="h-3.5 w-3.5 rounded accent-[var(--accent-brand)]"
          />
          <span>{b.startNowLabel}</span>
        </label>

        <Button
          type="submit"
          variant="primary"
          size="sm"
          data-testid="batch-pattern-submit"
          disabled={Boolean(expanded.error) || expanded.urls.length === 0}
        >
          <Download className="h-3.5 w-3.5" />
          <span>
            {b.enqueueGeneratedBtn}
            {expanded.urls.length > 0 ? ` (${expanded.urls.length})` : ''}
          </span>
        </Button>
      </div>
    </form>
  );
}
