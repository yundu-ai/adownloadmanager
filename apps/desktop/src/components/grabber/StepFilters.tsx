import { useEffect, useState } from 'react';
import { Info } from 'lucide-react';
import { Input } from '@/components/ui/input';
import { useI18n } from '@/i18n';
import type { GrabberProjectConfigDto } from '@/ipc/types';
import { cn } from '@/lib/utils';
import { formatTokenList, parseTokenList } from './helpers';
import { ScheduleSection } from './ScheduleSection';

export interface StepFiltersProps {
  draft: GrabberProjectConfigDto;
  onPatch: (patch: Partial<GrabberProjectConfigDto>) => void;
}

type SizeUnit = 'KB' | 'MB';

function bytesToDisplay(
  bytes: number | null | undefined,
): { value: string; unit: SizeUnit } {
  if (!bytes || bytes <= 0) return { value: '', unit: 'KB' };
  if (bytes >= 1024 * 1024 && bytes % (1024 * 1024) === 0) {
    return { value: String(bytes / (1024 * 1024)), unit: 'MB' };
  }
  return { value: String(Math.round(bytes / 1024)), unit: 'KB' };
}

function displayToBytes(value: string, unit: SizeUnit): number | null {
  const trimmed = value.trim();
  if (!trimmed) return null;
  const num = Number(trimmed);
  if (!Number.isFinite(num) || num <= 0) return null;
  return Math.round(num * (unit === 'MB' ? 1024 * 1024 : 1024));
}

export function StepFilters({ draft, onPatch }: StepFiltersProps) {
  const { t } = useI18n();
  const g = t.grabber;

  const isMirror = draft.layout_mode === 'mirror_directory';

  const [incExt, setIncExt] = useState(() => formatTokenList(draft.include_extensions));
  const [excExt, setExcExt] = useState(() => formatTokenList(draft.exclude_extensions));
  const [incMime, setIncMime] = useState(() =>
    formatTokenList(draft.include_mime_prefixes),
  );
  const [fnamePat, setFnamePat] = useState(() =>
    formatTokenList(draft.filename_patterns),
  );

  const [minSizeVal, setMinSizeVal] = useState(
    () => bytesToDisplay(draft.min_size_bytes).value,
  );
  const [minSizeUnit, setMinSizeUnit] = useState<SizeUnit>(
    () => bytesToDisplay(draft.min_size_bytes).unit,
  );
  const [maxSizeVal, setMaxSizeVal] = useState(
    () => bytesToDisplay(draft.max_size_bytes).value,
  );
  const [maxSizeUnit, setMaxSizeUnit] = useState<SizeUnit>(
    () => bytesToDisplay(draft.max_size_bytes).unit,
  );

  useEffect(() => {
    setIncExt(formatTokenList(draft.include_extensions));
    setExcExt(formatTokenList(draft.exclude_extensions));
    setIncMime(formatTokenList(draft.include_mime_prefixes));
    setFnamePat(formatTokenList(draft.filename_patterns));
    const minD = bytesToDisplay(draft.min_size_bytes);
    setMinSizeVal(minD.value);
    setMinSizeUnit(minD.unit);
    const maxD = bytesToDisplay(draft.max_size_bytes);
    setMaxSizeVal(maxD.value);
    setMaxSizeUnit(maxD.unit);
  }, [draft.project_id]);

  return (
    <div className="space-y-6" data-testid="grabber-step-4">
      {/* File Type, Name & Size Filters */}
      <section className="space-y-3.5">
        <h3 className="text-[13px] font-semibold text-[var(--fg-primary)]">
          {g.filtersHeading}
        </h3>

        <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
          <div className="space-y-1">
            <label
              htmlFor="grabber-inc-ext"
              className="block text-[12px] font-medium text-[var(--fg-secondary)]"
            >
              {g.includeExtLabel}
            </label>
            <Input
              id="grabber-inc-ext"
              data-testid="grabber-inc-ext"
              placeholder={g.includeExtPlaceholder}
              value={incExt}
              onChange={(e) => {
                setIncExt(e.target.value);
                onPatch({ include_extensions: parseTokenList(e.target.value) });
              }}
              className="num"
            />
          </div>

          <div className="space-y-1">
            <label
              htmlFor="grabber-exc-ext"
              className="block text-[12px] font-medium text-[var(--fg-secondary)]"
            >
              {g.excludeExtLabel}
            </label>
            <Input
              id="grabber-exc-ext"
              data-testid="grabber-exc-ext"
              placeholder={g.excludeExtPlaceholder}
              value={excExt}
              onChange={(e) => {
                setExcExt(e.target.value);
                onPatch({ exclude_extensions: parseTokenList(e.target.value) });
              }}
              className="num"
            />
          </div>

          <div className="space-y-1">
            <label
              htmlFor="grabber-inc-mime"
              className="block text-[12px] font-medium text-[var(--fg-secondary)]"
            >
              {g.includeMimeLabel}
            </label>
            <Input
              id="grabber-inc-mime"
              data-testid="grabber-inc-mime"
              placeholder={g.includeMimePlaceholder}
              value={incMime}
              onChange={(e) => {
                setIncMime(e.target.value);
                onPatch({ include_mime_prefixes: parseTokenList(e.target.value) });
              }}
              className="num"
            />
          </div>

          <div className="space-y-1">
            <label
              htmlFor="grabber-filename-patterns"
              className="block text-[12px] font-medium text-[var(--fg-secondary)]"
            >
              {g.filenamePatternsLabel}
            </label>
            <Input
              id="grabber-filename-patterns"
              data-testid="grabber-filename-patterns"
              placeholder={g.filenamePatternsPlaceholder}
              value={fnamePat}
              onChange={(e) => {
                setFnamePat(e.target.value);
                onPatch({ filename_patterns: parseTokenList(e.target.value) });
              }}
              className="num"
            />
          </div>
        </div>

        {/* Min / Max File Size */}
        <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
          <div className="space-y-1">
            <label
              htmlFor="grabber-min-size"
              className="block text-[12px] font-medium text-[var(--fg-secondary)]"
            >
              {g.minSizeLabel}
            </label>
            <div className="flex items-center gap-1.5">
              <Input
                id="grabber-min-size"
                data-testid="grabber-min-size"
                type="number"
                min={0}
                placeholder={g.sizeUnlimitedPlaceholder}
                value={minSizeVal}
                onChange={(e) => {
                  setMinSizeVal(e.target.value);
                  onPatch({
                    min_size_bytes: displayToBytes(e.target.value, minSizeUnit),
                  });
                }}
                className="num flex-1"
              />
              <select
                aria-label={`${g.minSizeLabel} unit`}
                value={minSizeUnit}
                onChange={(e) => {
                  const unit = e.target.value as SizeUnit;
                  setMinSizeUnit(unit);
                  onPatch({ min_size_bytes: displayToBytes(minSizeVal, unit) });
                }}
                className="h-8 rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 text-[12px]"
              >
                <option value="KB">KB</option>
                <option value="MB">MB</option>
              </select>
            </div>
          </div>

          <div className="space-y-1">
            <label
              htmlFor="grabber-max-size"
              className="block text-[12px] font-medium text-[var(--fg-secondary)]"
            >
              {g.maxSizeLabel}
            </label>
            <div className="flex items-center gap-1.5">
              <Input
                id="grabber-max-size"
                data-testid="grabber-max-size"
                type="number"
                min={0}
                placeholder={g.sizeUnlimitedPlaceholder}
                value={maxSizeVal}
                onChange={(e) => {
                  setMaxSizeVal(e.target.value);
                  onPatch({
                    max_size_bytes: displayToBytes(e.target.value, maxSizeUnit),
                  });
                }}
                className="num flex-1"
              />
              <select
                aria-label={`${g.maxSizeLabel} unit`}
                value={maxSizeUnit}
                onChange={(e) => {
                  const unit = e.target.value as SizeUnit;
                  setMaxSizeUnit(unit);
                  onPatch({ max_size_bytes: displayToBytes(maxSizeVal, unit) });
                }}
                className="h-8 rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 text-[12px]"
              >
                <option value="KB">KB</option>
                <option value="MB">MB</option>
              </select>
            </div>
          </div>
        </div>

        {/* Hide Duplicate Files — disabled in MirrorDirectory */}
        <div
          className={cn(
            'rounded-[var(--radius-control)] border px-3 py-2.5',
            isMirror
              ? 'border-[var(--border-subtle)] bg-[var(--bg-muted)]/60 opacity-80'
              : 'border-[var(--border-subtle)] bg-[var(--bg-canvas)]',
          )}
        >
          <label
            className={cn(
              'flex items-center gap-2.5 text-[12.5px] font-medium',
              isMirror
                ? 'cursor-not-allowed text-[var(--fg-muted)]'
                : 'cursor-pointer text-[var(--fg-primary)]',
            )}
          >
            <input
              type="checkbox"
              data-testid="grabber-hide-duplicates"
              disabled={isMirror}
              checked={!isMirror && draft.hide_duplicate_files}
              onChange={(e) => onPatch({ hide_duplicate_files: e.target.checked })}
              className="h-3.5 w-3.5 rounded accent-[var(--accent-brand)]"
            />
            <span>{g.hideDuplicatesLabel}</span>
          </label>
          {isMirror && (
            <div
              data-testid="grabber-hide-duplicates-note"
              className="mt-1.5 flex items-start gap-1.5 pl-6 text-[11.5px] text-[var(--status-warning)]"
            >
              <Info className="mt-0.5 h-3.5 w-3.5 shrink-0" />
              <span>{g.hideDuplicatesMirrorNote}</span>
            </div>
          )}
        </div>
      </section>

      {/* Execution Mode */}
      <section className="space-y-3 border-t border-[var(--border-subtle)] pt-5">
        <h3 className="text-[13px] font-semibold text-[var(--fg-primary)]">
          {g.executionHeading}
        </h3>

        <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
          <label
            className={cn(
              'flex items-start gap-2.5 rounded-[var(--radius-control)] border px-3 py-2.5 cursor-pointer transition-colors',
              !draft.auto_download
                ? 'border-[var(--accent-brand)] bg-[var(--accent-soft)]/70'
                : 'border-[var(--border-subtle)] bg-[var(--bg-canvas)]',
            )}
          >
            <input
              type="radio"
              name="grabber-exec-mode"
              data-testid="grabber-mode-preview"
              checked={!draft.auto_download}
              onChange={() => onPatch({ auto_download: false })}
              className="mt-1 accent-[var(--accent-brand)]"
            />
            <div>
              <div className="text-[12.5px] font-medium text-[var(--fg-primary)]">
                {g.modePreviewTitle}
              </div>
              <div className="mt-0.5 text-[11px] text-[var(--fg-secondary)]">
                {g.modePreviewDesc}
              </div>
            </div>
          </label>

          <label
            className={cn(
              'flex items-start gap-2.5 rounded-[var(--radius-control)] border px-3 py-2.5 cursor-pointer transition-colors',
              draft.auto_download
                ? 'border-[var(--accent-brand)] bg-[var(--accent-soft)]/70'
                : 'border-[var(--border-subtle)] bg-[var(--bg-canvas)]',
            )}
          >
            <input
              type="radio"
              name="grabber-exec-mode"
              data-testid="grabber-mode-auto"
              checked={draft.auto_download}
              onChange={() => onPatch({ auto_download: true })}
              className="mt-1 accent-[var(--accent-brand)]"
            />
            <div>
              <div className="text-[12.5px] font-medium text-[var(--fg-primary)]">
                {g.modeAutoTitle}
              </div>
              <div className="mt-0.5 text-[11px] text-[var(--fg-secondary)]">
                {g.modeAutoDesc}
              </div>
            </div>
          </label>
        </div>
      </section>

      {/* Optional Independent Grabber Schedule */}
      <ScheduleSection
        schedule={draft.schedule}
        onChange={(schedule) => onPatch({ schedule })}
      />
    </div>
  );
}
