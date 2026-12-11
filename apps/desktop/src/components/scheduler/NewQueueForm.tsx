import { useState } from 'react';
import { ListOrdered, RefreshCw, X } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { useI18n } from '@/i18n';
import { sendIpcCommand } from '@/ipc/dispatch';
import type { QueueType } from '@/ipc/types';
import { cn } from '@/lib/utils';

export interface NewQueueFormProps {
  onClose: () => void;
}

const SYNC_PRESETS = [15, 30, 60, 360];

export function NewQueueForm({ onClose }: NewQueueFormProps) {
  const { t } = useI18n();
  const s = t.scheduler;

  const [queueType, setQueueType] = useState<QueueType>('download');
  const [name, setName] = useState('');
  const [maxConcurrent, setMaxConcurrent] = useState(4);
  const [syncIntervalMins, setSyncIntervalMins] = useState(60);

  const canSubmit = name.trim().length > 0;

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = name.trim();
    if (!trimmed) return;
    const clampedConc = Math.max(1, Math.min(16, Number(maxConcurrent) || 1));
    const clampedSync = Math.max(1, Number(syncIntervalMins) || 60);
    sendIpcCommand({
      type: 'create_queue',
      name: trimmed,
      queue_type: queueType,
      max_concurrent: clampedConc,
      sync_interval_mins: queueType === 'sync' ? clampedSync : null,
    });
    onClose();
  };

  return (
    <form
      data-testid="new-queue-form"
      onSubmit={handleSubmit}
      className="mx-2.5 my-2 space-y-3 rounded-[var(--radius-panel)] border border-[var(--border-strong)] bg-[var(--bg-surface)] p-3 shadow-sm"
    >
      <div className="flex items-center justify-between">
        <span className="text-[12.5px] font-semibold text-[var(--fg-primary)]">
          {s.createQueueTitle}
        </span>
        <button
          type="button"
          aria-label={t.dialogs.cancel}
          onClick={onClose}
          className="flex h-5 w-5 items-center justify-center rounded text-[var(--fg-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--fg-primary)] cursor-pointer"
        >
          <X className="h-3.5 w-3.5" />
        </button>
      </div>

      {/* Type selector: Download Queue vs Sync Queue */}
      <div className="grid grid-cols-2 gap-1.5">
        <button
          type="button"
          data-testid="new-queue-type-download"
          aria-pressed={queueType === 'download'}
          onClick={() => setQueueType('download')}
          className={cn(
            'flex items-center gap-1.5 rounded-[var(--radius-control)] border px-2.5 py-2 text-left text-[12px] font-medium transition-colors cursor-pointer',
            queueType === 'download'
              ? 'border-[var(--accent-brand)] bg-[var(--accent-soft)] text-[var(--accent-brand)]'
              : 'border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--fg-secondary)] hover:bg-[var(--bg-hover)]',
          )}
        >
          <ListOrdered className="h-3.5 w-3.5 shrink-0" />
          <span className="truncate">{s.typeDownload}</span>
        </button>

        <button
          type="button"
          data-testid="new-queue-type-sync"
          aria-pressed={queueType === 'sync'}
          onClick={() => setQueueType('sync')}
          className={cn(
            'flex items-center gap-1.5 rounded-[var(--radius-control)] border px-2.5 py-2 text-left text-[12px] font-medium transition-colors cursor-pointer',
            queueType === 'sync'
              ? 'border-emerald-500 bg-emerald-500/12 text-[var(--status-success)]'
              : 'border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--fg-secondary)] hover:bg-[var(--bg-hover)]',
          )}
        >
          <RefreshCw className="h-3.5 w-3.5 shrink-0" />
          <span className="truncate">{s.typeSync}</span>
        </button>
      </div>

      <p className="text-[11px] leading-snug text-[var(--fg-muted)]">
        {queueType === 'sync' ? s.typeSyncHint : s.typeDownloadHint}
      </p>

      <div className="space-y-1">
        <label className="block text-[11.5px] font-medium text-[var(--fg-secondary)]">
          {s.queueNameLabel}
        </label>
        <Input
          data-testid="new-queue-name"
          autoFocus
          value={name}
          onChange={(e) => setName(e.target.value)}
          placeholder={s.queueNamePlaceholder}
        />
      </div>

      <div className="grid grid-cols-2 gap-2">
        <div className="space-y-1">
          <label className="block text-[11.5px] font-medium text-[var(--fg-secondary)]">
            {s.maxConcurrentLabel}
          </label>
          <Input
            data-testid="new-queue-max-concurrent"
            type="number"
            min={1}
            max={16}
            value={maxConcurrent}
            onChange={(e) => setMaxConcurrent(Number(e.target.value))}
            className="num"
          />
        </div>

        {queueType === 'sync' && (
          <div className="space-y-1">
            <label className="block text-[11.5px] font-medium text-[var(--fg-secondary)]">
              {s.syncIntervalLabel}
            </label>
            <Input
              data-testid="new-queue-sync-interval"
              type="number"
              min={1}
              max={10080}
              value={syncIntervalMins}
              onChange={(e) => setSyncIntervalMins(Number(e.target.value))}
              className="num"
            />
          </div>
        )}
      </div>

      {queueType === 'sync' && (
        <div className="flex flex-wrap gap-1">
          {SYNC_PRESETS.map((mins) => (
            <button
              key={mins}
              type="button"
              onClick={() => setSyncIntervalMins(mins)}
              className={cn(
                'num rounded border px-1.5 py-0.5 text-[10.5px] transition-colors cursor-pointer',
                syncIntervalMins === mins
                  ? 'border-emerald-500/60 bg-emerald-500/12 text-[var(--status-success)]'
                  : 'border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--fg-muted)] hover:text-[var(--fg-primary)]',
              )}
            >
              {mins >= 60 ? `${mins / 60}h` : `${mins}m`}
            </button>
          ))}
        </div>
      )}

      <div className="flex items-center justify-end gap-1.5 pt-1">
        <Button variant="ghost" size="xs" onClick={onClose}>
          {t.dialogs.cancel}
        </Button>
        <Button
          type="submit"
          variant="primary"
          size="xs"
          disabled={!canSubmit}
          data-testid="new-queue-submit"
        >
          {s.createSubmit}
        </Button>
      </div>
    </form>
  );
}
