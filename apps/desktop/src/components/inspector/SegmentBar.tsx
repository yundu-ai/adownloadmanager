import { useI18n } from '@/i18n';
import type { SegmentDto, TaskStatusDto } from '@/ipc/types';
import { computeTaskProgress, formatBytes, formatSpeed } from '@/lib/format';
import { cn } from '@/lib/utils';

export interface SegmentBarProps {
  task: TaskStatusDto;
}

function classifySegment(seg: SegmentDto): 'completed' | 'active' | 'error' | 'pending' {
  const s = seg.state.toLowerCase();
  if (s === 'completed' || s === 'done' || (seg.end > seg.start && seg.current >= seg.end)) {
    return 'completed';
  }
  if (s.includes('fail') || s.includes('err')) {
    return 'error';
  }
  if (
    s === 'downloading' ||
    s === 'active' ||
    s === 'receiving' ||
    s === 'connecting' ||
    seg.speed_bps > 0
  ) {
    return 'active';
  }
  return 'pending';
}

export function SegmentBar({ task }: SegmentBarProps) {
  const { t } = useI18n();
  const segments = task.segments ?? [];
  const totalBytes =
    task.total_bytes && task.total_bytes > 0
      ? task.total_bytes
      : segments.reduce((maxEnd, seg) => Math.max(maxEnd, seg.end), 0);

  let completedCount = 0;
  let activeCount = 0;
  let pendingCount = 0;
  for (const seg of segments) {
    const kind = classifySegment(seg);
    if (kind === 'completed') completedCount += 1;
    else if (kind === 'active') activeCount += 1;
    else pendingCount += 1;
  }

  const overallPct = computeTaskProgress(
    task.downloaded_bytes,
    task.total_bytes,
    task.status,
  );

  return (
    <section
      data-testid="inspector-segment-bar"
      className="rounded-[var(--radius-panel)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3"
    >
      <div className="mb-2 flex items-center justify-between gap-2">
        <span className="text-[12px] font-semibold text-[var(--fg-primary)]">
          {t.inspector.segmentsTitle}
        </span>
        <span className="num text-[11.5px] font-medium text-[var(--accent-brand)]">
          {task.is_live_recording ? 'REC' : `${overallPct.toFixed(1)}%`}
        </span>
      </div>

      {/* Telemetry ribbon: exact proportional [start, end) byte segments */}
      <div
        data-testid="segment-visualizer-track"
        className="relative h-5 w-full overflow-hidden rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-muted)]"
      >
        {segments.length > 0 && totalBytes > 0 ? (
          segments.map((seg) => {
            const span = Math.max(0, seg.end - seg.start);
            if (span === 0) return null;
            const leftPct = (seg.start / totalBytes) * 100;
            const widthPct = Math.max(0.5, (span / totalBytes) * 100);
            const filledBytes = Math.max(0, Math.min(span, seg.current - seg.start));
            const fillPct = (filledBytes / span) * 100;
            const kind = classifySegment(seg);

            const fillColor =
              kind === 'completed'
                ? 'bg-[var(--status-success)]'
                : kind === 'error'
                  ? 'bg-[var(--status-danger)]'
                  : kind === 'active'
                    ? 'bg-[var(--accent-brand)]'
                    : 'bg-[var(--fg-muted)]/40';

            return (
              <div
                key={seg.id}
                data-testid={`segment-slice-${seg.id}`}
                data-segment-state={kind}
                title={`#${seg.id} · ${seg.detail_state || seg.state} · ${formatBytes(seg.start)}–${formatBytes(seg.end)} · ${formatSpeed(seg.speed_bps)}`}
                style={{ left: `${leftPct}%`, width: `${widthPct}%` }}
                className="absolute top-0 bottom-0 overflow-hidden border-r border-[var(--bg-surface)]/80 last:border-r-0"
              >
                <div
                  className={cn(
                    'relative h-full transition-[width] duration-150',
                    fillColor,
                  )}
                  style={{ width: `${kind === 'completed' ? 100 : fillPct}%` }}
                >
                  {kind === 'active' && (
                    <span className="adm-segment-shimmer pointer-events-none absolute inset-y-0 w-1/2 bg-gradient-to-r from-transparent via-white/35 to-transparent" />
                  )}
                </div>
              </div>
            );
          })
        ) : (
          <div
            className={cn(
              'h-full transition-[width] duration-150',
              task.is_live_recording
                ? 'bg-[var(--status-danger)]'
                : overallPct >= 100
                  ? 'bg-[var(--status-success)]'
                  : 'bg-[var(--accent-brand)]',
            )}
            style={{ width: `${task.is_live_recording ? 100 : overallPct}%` }}
          />
        )}
      </div>

      {/* Work-stealing metrics & compact color legend */}
      <div className="mt-2.5 flex flex-wrap items-center justify-between gap-2 text-[11px] text-[var(--fg-secondary)]">
        <div className="flex items-center gap-3">
          <span>
            {t.inspector.workersLabel}:{' '}
            <strong className="num text-[var(--fg-primary)]">{task.active_workers}</strong>
          </span>
          <span>
            {t.inspector.splitsLabel}:{' '}
            <strong className="num text-[var(--fg-primary)]">{task.total_splits}</strong>
          </span>
        </div>

        <div className="flex items-center gap-2.5 text-[10.5px]">
          <span className="inline-flex items-center gap-1">
            <span className="h-2 w-2 rounded-xs bg-[var(--status-success)]" />
            {t.inspector.legendCompleted}
            {segments.length > 0 && <span className="num">({completedCount})</span>}
          </span>
          <span className="inline-flex items-center gap-1">
            <span className="h-2 w-2 rounded-xs bg-[var(--accent-brand)]" />
            {t.inspector.legendActive}
            {segments.length > 0 && <span className="num">({activeCount})</span>}
          </span>
          <span className="inline-flex items-center gap-1">
            <span className="h-2 w-2 rounded-xs bg-[var(--bg-muted)] border border-[var(--border-strong)]" />
            {t.inspector.legendPending}
            {segments.length > 0 && <span className="num">({pendingCount})</span>}
          </span>
        </div>
      </div>
    </section>
  );
}
