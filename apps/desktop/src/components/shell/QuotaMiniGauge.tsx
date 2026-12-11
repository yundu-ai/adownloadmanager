import { Gauge } from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { useI18n } from '@/i18n';
import { formatBytes, formatDuration } from '@/lib/format';
import { cn } from '@/lib/utils';
import { useQueuesStore } from '@/stores/queues';
import { useUiStore } from '@/stores/ui';

export interface QuotaMiniGaugeProps {
  collapsed: boolean;
}

export function QuotaMiniGauge({ collapsed }: QuotaMiniGaugeProps) {
  const { t } = useI18n();
  const quota = useQueuesStore((s) => s.quota);
  const activeView = useUiStore((s) => s.activeView);
  const schedulerTab = useUiStore((s) => s.schedulerTab);
  const openQuotaPanel = useUiStore((s) => s.openQuotaPanel);

  const quotaPct =
    quota.enabled && quota.limit_bytes > 0
      ? Math.min(100, Math.round((quota.used_bytes / quota.limit_bytes) * 100))
      : 0;
  const quotaPausedCount = quota.quota_paused_task_ids.length;
  const isQuotaActive = activeView === 'scheduler' && schedulerTab === 'quota';

  const tooltip = quota.enabled
    ? [
        `${t.quota.title}: ${quotaPct}% (${formatBytes(quota.used_bytes)} / ${formatBytes(quota.limit_bytes)})`,
        quota.reset_in_secs > 0
          ? `${formatDuration(quota.reset_in_secs)} ${t.quota.resetIn}`
          : t.scheduler.quotaWindowClear,
        t.scheduler.quotaClickToOpen,
      ].join(' · ')
    : `${t.quota.title}: ${t.quota.disabled} · ${t.scheduler.quotaClickToOpen}`;

  if (collapsed) {
    return (
      <button
        type="button"
        data-testid="quota-mini-gauge"
        title={tooltip}
        aria-label={tooltip}
        onClick={openQuotaPanel}
        className={cn(
          'flex w-full justify-center rounded-[var(--radius-control)] py-1.5 transition-colors cursor-pointer',
          isQuotaActive
            ? 'bg-[var(--accent-soft)] text-[var(--accent-brand)]'
            : 'hover:bg-[var(--bg-hover)]',
        )}
      >
        <Gauge
          className={cn(
            'h-4 w-4',
            quotaPausedCount > 0
              ? 'text-[var(--status-warning)]'
              : isQuotaActive
                ? 'text-[var(--accent-brand)]'
                : 'text-[var(--fg-muted)]',
          )}
        />
      </button>
    );
  }

  return (
    <button
      type="button"
      data-testid="quota-mini-gauge"
      title={tooltip}
      onClick={openQuotaPanel}
      className={cn(
        'rail-label w-full rounded-[var(--radius-control)] border px-2.5 py-2 text-left transition-colors cursor-pointer',
        isQuotaActive
          ? 'border-[var(--accent-brand)] bg-[var(--accent-soft)]'
          : 'border-[var(--border-subtle)] bg-[var(--bg-surface)] hover:border-[var(--border-strong)] hover:bg-[var(--bg-hover)]',
      )}
    >
      <div className="flex items-center justify-between gap-1.5">
        <span className="flex items-center gap-1.5 text-[11.5px] font-medium text-[var(--fg-secondary)]">
          <Gauge className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
          {t.quota.title}
        </span>
        {quotaPausedCount > 0 ? (
          <Badge variant="warning" className="px-1.5 py-0 text-[10px]">
            {t.quota.pausedPill} ({quotaPausedCount})
          </Badge>
        ) : (
          quota.enabled && (
            <span className="num text-[11px] font-medium text-[var(--fg-primary)]">
              {quotaPct}%
            </span>
          )
        )}
      </div>

      {quota.enabled ? (
        <div className="mt-1.5 space-y-1">
          <div className="flex items-center gap-2">
            <div className="h-1.5 flex-1 overflow-hidden rounded-full bg-[var(--bg-muted)]">
              <div
                className={cn(
                  'h-full rounded-full transition-all duration-300',
                  quotaPausedCount > 0 || quotaPct >= 95
                    ? 'bg-[var(--status-warning)]'
                    : 'bg-[var(--accent-brand)]',
                )}
                style={{ width: `${quotaPct}%` }}
              />
            </div>
            {quotaPausedCount > 0 && (
              <span className="num text-[10.5px] font-medium text-[var(--status-warning)]">
                {quotaPct}%
              </span>
            )}
          </div>
          <div className="flex items-center justify-between text-[11px] text-[var(--fg-muted)]">
            <span className="num">
              {formatBytes(quota.used_bytes)} / {formatBytes(quota.limit_bytes)}
            </span>
            {quota.reset_in_secs > 0 && (
              <span className="num">
                {formatDuration(quota.reset_in_secs)} {t.quota.resetIn}
              </span>
            )}
          </div>
        </div>
      ) : (
        <div className="mt-1 text-[11px] text-[var(--fg-muted)]">{t.quota.disabled}</div>
      )}
    </button>
  );
}
