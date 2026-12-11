import { useState } from 'react';
import {
  Check,
  Code2,
  FileArchive,
  FileText,
  Film,
  ImageOff,
} from 'lucide-react';
import { useI18n } from '@/i18n';
import type { GrabberResourceDto } from '@/ipc/types';
import { formatBytes } from '@/lib/format';
import { cn } from '@/lib/utils';
import { isImageResource } from './helpers';

export interface ThumbnailGridProps {
  resources: GrabberResourceDto[];
  selectedUrls: Set<string>;
  onToggleUrl: (url: string) => void;
}

function ThumbnailCard({
  resource,
  selected,
  onToggle,
}: {
  resource: GrabberResourceDto;
  selected: boolean;
  onToggle: () => void;
}) {
  const { t } = useI18n();
  const isImg = isImageResource(resource);
  const [imgFailed, setImgFailed] = useState(false);
  const [dims, setDims] = useState<string | null>(null);

  const renderFallbackIcon = () => {
    const kind = resource.resource_kind.toLowerCase();
    if (isImg) {
      return (
        <div className="flex flex-col items-center gap-1 text-[var(--fg-muted)]">
          <ImageOff className="h-6 w-6 opacity-70" />
          <span className="text-[10px]">{t.grabber.thumbUnavailable}</span>
        </div>
      );
    }
    if (kind === 'media') return <Film className="h-7 w-7 text-[var(--fg-muted)]" />;
    if (kind === 'archive') return <FileArchive className="h-7 w-7 text-[var(--fg-muted)]" />;
    if (kind === 'page' || kind === 'style' || kind === 'script') {
      return <Code2 className="h-7 w-7 text-[var(--fg-muted)]" />;
    }
    return <FileText className="h-7 w-7 text-[var(--fg-muted)]" />;
  };

  return (
    <div
      role="checkbox"
      aria-checked={selected}
      tabIndex={0}
      data-testid={`grabber-thumb-card-${resource.filename}`}
      onClick={onToggle}
      onKeyDown={(e) => {
        if (e.key === ' ' || e.key === 'Enter') {
          e.preventDefault();
          onToggle();
        }
      }}
      className={cn(
        'group relative flex flex-col overflow-hidden rounded-[var(--radius-control)] border text-left transition-colors cursor-pointer',
        selected
          ? 'border-[var(--accent-brand)] bg-[var(--accent-soft)]/50 ring-1 ring-[var(--accent-brand)]'
          : 'border-[var(--border-subtle)] bg-[var(--bg-canvas)] hover:border-[var(--border-strong)]',
      )}
    >
      {/* Preview Frame */}
      <div className="relative flex aspect-[4/3] w-full items-center justify-center overflow-hidden bg-[var(--bg-muted)]/60">
        {isImg && !imgFailed ? (
          <img
            src={resource.url}
            alt={resource.filename}
            loading="lazy"
            onLoad={(e) => {
              const el = e.currentTarget;
              if (el.naturalWidth > 0 && el.naturalHeight > 0) {
                setDims(`${el.naturalWidth}×${el.naturalHeight}`);
              }
            }}
            onError={() => setImgFailed(true)}
            className="h-full w-full object-cover"
          />
        ) : (
          renderFallbackIcon()
        )}

        {/* Top-left Selection Check Overlay */}
        <span
          className={cn(
            'absolute left-2 top-2 flex h-5 w-5 items-center justify-center rounded-[5px] border transition-colors',
            selected
              ? 'border-[var(--accent-brand)] bg-[var(--accent-brand)] text-[var(--accent-fg)]'
              : 'border-white/75 bg-black/40 text-transparent group-hover:border-white',
          )}
        >
          <Check className="h-3.5 w-3.5 stroke-[2.5]" />
        </span>

        {/* Bottom-right Dimensions / Kind Badge */}
        {(dims || resource.resource_kind) && (
          <span className="num absolute bottom-1.5 right-1.5 rounded bg-black/65 px-1.5 py-0.5 text-[10px] text-white">
            {dims ?? resource.resource_kind}
          </span>
        )}
      </div>

      {/* Caption & Size */}
      <div className="flex items-center justify-between gap-2 px-2.5 py-2">
        <span
          title={resource.relative_path}
          className="min-w-0 flex-1 truncate text-[11.5px] font-medium text-[var(--fg-primary)]"
        >
          {resource.filename}
        </span>
        <span className="num shrink-0 text-[10.5px] text-[var(--fg-muted)]">
          {resource.size_bytes != null ? formatBytes(resource.size_bytes) : '—'}
        </span>
      </div>
    </div>
  );
}

export function ThumbnailGrid({
  resources,
  selectedUrls,
  onToggleUrl,
}: ThumbnailGridProps) {
  return (
    <div
      data-testid="grabber-view-thumbnails"
      className="h-full overflow-y-auto bg-[var(--bg-surface)] p-4"
    >
      <div className="grid grid-cols-2 gap-3 sm:grid-cols-3 md:grid-cols-4 xl:grid-cols-5">
        {resources.map((res) => (
          <ThumbnailCard
            key={res.url}
            resource={res}
            selected={selectedUrls.has(res.url)}
            onToggle={() => onToggleUrl(res.url)}
          />
        ))}
      </div>
    </div>
  );
}
