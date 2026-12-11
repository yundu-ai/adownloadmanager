import { useMemo, useState } from 'react';
import { ArrowDown, ArrowUp } from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { useI18n } from '@/i18n';
import type { GrabberResourceDto } from '@/ipc/types';
import { formatBytes } from '@/lib/format';
import { cn } from '@/lib/utils';

export interface FlatViewProps {
  resources: GrabberResourceDto[];
  selectedUrls: Set<string>;
  onToggleUrl: (url: string) => void;
}

type SortKey = 'filename' | 'kind' | 'mime' | 'size' | 'depth' | 'relative_path';

export function FlatView({ resources, selectedUrls, onToggleUrl }: FlatViewProps) {
  const { t } = useI18n();
  const g = t.grabber;

  const [sortKey, setSortKey] = useState<SortKey>('filename');
  const [sortAsc, setSortAsc] = useState(true);

  const toggleSort = (key: SortKey) => {
    if (sortKey === key) {
      setSortAsc((prev) => !prev);
    } else {
      setSortKey(key);
      setSortAsc(true);
    }
  };

  const sorted = useMemo(() => {
    const copy = [...resources];
    const dir = sortAsc ? 1 : -1;
    copy.sort((a, b) => {
      switch (sortKey) {
        case 'filename':
          return a.filename.localeCompare(b.filename) * dir;
        case 'kind':
          return a.resource_kind.localeCompare(b.resource_kind) * dir;
        case 'mime':
          return (a.mime ?? '').localeCompare(b.mime ?? '') * dir;
        case 'size':
          return ((a.size_bytes ?? -1) - (b.size_bytes ?? -1)) * dir;
        case 'depth':
          return (a.depth - b.depth) * dir;
        case 'relative_path':
          return a.relative_path.localeCompare(b.relative_path) * dir;
      }
    });
    return copy;
  }, [resources, sortKey, sortAsc]);

  const SortIcon = sortAsc ? ArrowUp : ArrowDown;

  const renderHeader = (key: SortKey, label: string, alignRight = false) => (
    <th
      className={cn(
        'sticky top-0 z-10 border-b border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-2 text-[11.5px] font-medium text-[var(--fg-secondary)]',
        alignRight ? 'text-right' : 'text-left',
      )}
    >
      <button
        type="button"
        onClick={() => toggleSort(key)}
        className={cn(
          'inline-flex items-center gap-1 hover:text-[var(--fg-primary)] cursor-pointer',
          alignRight && 'flex-row-reverse',
        )}
      >
        <span>{label}</span>
        {sortKey === key && <SortIcon className="h-3 w-3 text-[var(--accent-brand)]" />}
      </button>
    </th>
  );

  return (
    <div
      data-testid="grabber-view-flat"
      className="h-full overflow-auto bg-[var(--bg-surface)]"
    >
      <table className="w-full border-collapse text-[12px]">
        <thead>
          <tr>
            <th className="sticky top-0 z-10 w-9 border-b border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-2" />
            {renderHeader('filename', g.colFilename)}
            {renderHeader('kind', g.colKind)}
            {renderHeader('mime', g.colMime)}
            {renderHeader('size', g.colSize, true)}
            {renderHeader('depth', g.colDepth, true)}
            {renderHeader('relative_path', g.colRelPath)}
          </tr>
        </thead>
        <tbody className="divide-y divide-[var(--border-subtle)]/50">
          {sorted.map((res) => {
            const checked = selectedUrls.has(res.url);
            return (
              <tr
                key={res.url}
                data-testid={`grabber-flat-row-${res.filename}`}
                onClick={() => onToggleUrl(res.url)}
                className={cn(
                  'transition-colors cursor-pointer',
                  checked ? 'bg-[var(--accent-soft)]/55' : 'hover:bg-[var(--bg-hover)]',
                )}
              >
                <td className="px-2.5 py-1.5 text-center">
                  <input
                    type="checkbox"
                    aria-label={`Select ${res.filename}`}
                    checked={checked}
                    onClick={(e) => e.stopPropagation()}
                    onChange={() => onToggleUrl(res.url)}
                    className="h-3.5 w-3.5 rounded accent-[var(--accent-brand)]"
                  />
                </td>
                <td className="max-w-52 truncate px-2.5 py-1.5 font-medium text-[var(--fg-primary)]">
                  {res.filename}
                </td>
                <td className="px-2.5 py-1.5">
                  <Badge variant="neutral" className="px-1.5 py-0 text-[10px]">
                    {res.resource_kind}
                  </Badge>
                </td>
                <td className="num max-w-36 truncate px-2.5 py-1.5 text-[11.5px] text-[var(--fg-secondary)]">
                  {res.mime || '—'}
                </td>
                <td className="num whitespace-nowrap px-2.5 py-1.5 text-right text-[var(--fg-secondary)]">
                  {res.size_bytes != null ? formatBytes(res.size_bytes) : '—'}
                </td>
                <td className="num whitespace-nowrap px-2.5 py-1.5 text-right text-[var(--fg-muted)]">
                  {res.depth}
                </td>
                <td className="num max-w-64 truncate px-2.5 py-1.5 text-[11px] text-[var(--fg-muted)]">
                  {res.relative_path}
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}
