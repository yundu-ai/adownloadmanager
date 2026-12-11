import { useI18n } from '@/i18n';
import type { SegmentDto } from '@/ipc/types';
import { formatByteRange, formatBytes, formatSpeed } from '@/lib/format';

export interface ConnectionTableProps {
  segments: SegmentDto[];
}

export function ConnectionTable({ segments }: ConnectionTableProps) {
  const { t } = useI18n();

  return (
    <section
      data-testid="inspector-connections"
      className="rounded-[var(--radius-panel)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)]"
    >
      <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-3 py-2">
        <span className="text-[12px] font-semibold text-[var(--fg-primary)]">
          {t.inspector.connectionsTitle}
        </span>
        <span className="num text-[11px] text-[var(--fg-muted)]">
          {segments.length}
        </span>
      </div>

      {segments.length === 0 ? (
        <div className="px-3 py-3 text-[11.5px] text-[var(--fg-muted)]">
          {t.inspector.noActiveConnections}
        </div>
      ) : (
        <div className="max-h-44 overflow-auto">
          <table className="w-full border-collapse text-left text-[11.5px]">
            <thead className="sticky top-0 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[10.5px] text-[var(--fg-muted)]">
              <tr>
                <th className="px-2.5 py-1.5 font-medium">{t.inspector.colIndex}</th>
                <th className="px-2 py-1.5 font-medium">{t.inspector.colState}</th>
                <th className="px-2 py-1.5 text-right font-medium">
                  {t.inspector.colDownloaded}
                </th>
                <th className="px-2 py-1.5 text-right font-medium">
                  {t.inspector.colSpeed}
                </th>
                <th className="px-2.5 py-1.5 text-right font-medium">
                  {t.inspector.colRange}
                </th>
              </tr>
            </thead>
            <tbody>
              {segments.map((seg) => (
                <tr
                  key={seg.id}
                  data-testid={`connection-row-${seg.id}`}
                  className="border-b border-[var(--border-subtle)]/60 last:border-b-0 hover:bg-[var(--bg-hover)]"
                >
                  <td className="num px-2.5 py-1 text-[var(--fg-muted)]">#{seg.id}</td>
                  <td className="max-w-[96px] truncate px-2 py-1 text-[var(--fg-primary)]">
                    {seg.detail_state || seg.state}
                  </td>
                  <td className="num px-2 py-1 text-right text-[var(--fg-secondary)] whitespace-nowrap">
                    {formatBytes(seg.downloaded_bytes)}
                  </td>
                  <td className="num px-2 py-1 text-right font-medium text-[var(--fg-primary)] whitespace-nowrap">
                    {seg.speed_bps > 0 ? formatSpeed(seg.speed_bps) : '—'}
                  </td>
                  <td className="num px-2.5 py-1 text-right text-[10.5px] text-[var(--fg-muted)] whitespace-nowrap">
                    {formatByteRange(seg.start, seg.end)}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </section>
  );
}
