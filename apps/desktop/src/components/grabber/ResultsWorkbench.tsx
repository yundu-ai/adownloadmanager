import { useEffect, useMemo, useState } from 'react';
import {
  Download,
  FolderTree,
  Grid2x2,
  Link2,
  List,
  Loader2,
  RefreshCw,
  Search,
  Square,
} from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { useI18n } from '@/i18n';
import { sendIpcCommand } from '@/ipc/dispatch';
import type { GrabberProjectStatusDto } from '@/ipc/types';
import { formatBytes } from '@/lib/format';
import { cn } from '@/lib/utils';
import {
  useGrabberStore,
  type GrabberResultLayout,
  type GrabberWizardStep,
} from '@/stores/grabber';
import { useQueuesStore } from '@/stores/queues';
import { useUiStore } from '@/stores/ui';
import { FlatView } from './FlatView';
import { matchesResourceChip, type GrabberFilterChip } from './helpers';
import { ThumbnailGrid } from './ThumbnailGrid';
import { TreeView } from './TreeView';

export interface ResultsWorkbenchProps {
  project: GrabberProjectStatusDto;
  onJumpToStep: (step: GrabberWizardStep) => void;
}

export function ResultsWorkbench({ project, onJumpToStep }: ResultsWorkbenchProps) {
  const { t } = useI18n();
  const g = t.grabber;

  const resultLayout = useGrabberStore((s) => s.resultLayout);
  const setResultLayout = useGrabberStore((s) => s.setResultLayout);
  const setActionBanner = useUiStore((s) => s.setActionBanner);
  const queues = useQueuesStore((s) => s.queues);
  const downloadQueues = useMemo(
    () => queues.filter((q) => q.queue_type === 'download'),
    [queues],
  );

  const [filterChip, setFilterChip] = useState<GrabberFilterChip>('all');
  const [searchQuery, setSearchQuery] = useState('');
  const [selectedUrls, setSelectedUrls] = useState<Set<string>>(() => new Set());
  const [enqueueQueueId, setEnqueueQueueId] = useState(
    project.config.queue_id || 'main',
  );

  useEffect(() => {
    setEnqueueQueueId(project.config.queue_id || 'main');
    setSelectedUrls(new Set(project.resources.map((r) => r.url)));
  }, [project.config.project_id]);

  // Keep selection valid when resources update during crawl.
  useEffect(() => {
    const valid = new Set(project.resources.map((r) => r.url));
    setSelectedUrls((prev) => {
      if (prev.size === 0 && project.resources.length > 0) {
        return new Set(valid);
      }
      let changed = false;
      const next = new Set<string>();
      for (const u of prev) {
        if (valid.has(u)) next.add(u);
        else changed = true;
      }
      return changed ? next : prev;
    });
  }, [project.resources]);

  const filteredResources = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    return project.resources.filter((res) => {
      if (!matchesResourceChip(res, filterChip)) return false;
      if (!q) return true;
      return (
        res.filename.toLowerCase().includes(q) ||
        res.relative_path.toLowerCase().includes(q) ||
        res.url.toLowerCase().includes(q)
      );
    });
  }, [project.resources, filterChip, searchQuery]);

  const selectedBytes = useMemo(() => {
    let total = 0;
    for (const res of project.resources) {
      if (selectedUrls.has(res.url) && res.size_bytes) {
        total += res.size_bytes;
      }
    }
    return total;
  }, [project.resources, selectedUrls]);

  const isCrawling = project.state === 'crawling';
  const canFinalizeMirror =
    project.config.layout_mode === 'mirror_directory' &&
    project.config.rewrite_links_for_offline;

  const stateMeta =
    project.state === 'crawling'
      ? { label: g.stateCrawling, variant: 'accent' as const }
      : project.state === 'completed'
        ? { label: g.stateCompleted, variant: 'success' as const }
        : project.state === 'stopped'
          ? { label: g.stateStopped, variant: 'warning' as const }
          : { label: g.stateIdle, variant: 'neutral' as const };

  const toggleUrl = (url: string) => {
    setSelectedUrls((prev) => {
      const next = new Set(prev);
      if (next.has(url)) next.delete(url);
      else next.add(url);
      return next;
    });
  };

  const setUrlsSelected = (urls: string[], selected: boolean) => {
    setSelectedUrls((prev) => {
      const next = new Set(prev);
      for (const u of urls) {
        if (selected) next.add(u);
        else next.delete(u);
      }
      return next;
    });
  };

  const handleSelectAllVisible = () => {
    setUrlsSelected(
      filteredResources.map((r) => r.url),
      true,
    );
  };

  const handleClearSelection = () => {
    setSelectedUrls(new Set());
  };

  const handleInvertVisible = () => {
    setSelectedUrls((prev) => {
      const next = new Set(prev);
      for (const res of filteredResources) {
        if (next.has(res.url)) next.delete(res.url);
        else next.add(res.url);
      }
      return next;
    });
  };

  const handleEnqueue = () => {
    const urls = [...selectedUrls];
    if (urls.length === 0) return;
    sendIpcCommand({
      type: 'enqueue_grabber_resources',
      project_id: project.config.project_id,
      resource_urls: urls,
      target_dir: project.config.target_dir || null,
      layout_mode: project.config.layout_mode,
      queue_id: enqueueQueueId || null,
    });
    setActionBanner(`${g.enqueuedBanner} (${urls.length})`, 'success');
  };

  const handleFinalizeMirror = () => {
    sendIpcCommand({
      type: 'finalize_grabber_mirror',
      project_id: project.config.project_id,
    });
    setActionBanner(g.finalizeSentBanner, 'info');
  };

  const chips: Array<{ id: GrabberFilterChip; label: string }> = [
    { id: 'all', label: g.filterAll },
    { id: 'images', label: g.filterImages },
    { id: 'media', label: g.filterMedia },
    { id: 'docs', label: g.filterDocs },
    { id: 'web', label: g.filterWebCode },
  ];

  const views: Array<{
    id: GrabberResultLayout;
    label: string;
    icon: typeof FolderTree;
  }> = [
    { id: 'tree', label: g.viewTree, icon: FolderTree },
    { id: 'flat', label: g.viewFlat, icon: List },
    { id: 'thumbnails', label: g.viewThumbnails, icon: Grid2x2 },
  ];

  return (
    <div
      data-testid="grabber-results-workbench"
      className="flex min-h-0 flex-1 flex-col overflow-hidden"
    >
      {/* Live Status & Crawl Control Strip */}
      <div className="flex shrink-0 flex-wrap items-center justify-between gap-2.5 border-b border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-5 py-2.5 text-[12px]">
        <div className="flex flex-wrap items-center gap-3">
          <Badge variant={stateMeta.variant} data-testid="grabber-live-state">
            {isCrawling && <Loader2 className="h-3 w-3 animate-spin" />}
            <span>{stateMeta.label}</span>
          </Badge>
          <span className="text-[var(--fg-secondary)]">
            {g.pagesCrawled}:{' '}
            <strong className="num text-[var(--fg-primary)]">
              {project.pages_crawled}
            </strong>
          </span>
          <span className="text-[var(--fg-secondary)]">
            {g.resourcesFound}:{' '}
            <strong className="num text-[var(--fg-primary)]">
              {project.resources.length}
            </strong>
          </span>
          <span className="text-[var(--fg-secondary)]" data-testid="grabber-selected-stats">
            {g.selectedSummary}:{' '}
            <strong className="num text-[var(--accent-brand)]">
              {selectedUrls.size}
            </strong>{' '}
            <span className="num text-[var(--fg-muted)]">
              ({formatBytes(selectedBytes)})
            </span>
          </span>
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          {isCrawling ? (
            <Button
              variant="destructive"
              size="xs"
              data-testid="grabber-stop-crawl"
              onClick={() =>
                sendIpcCommand({
                  type: 'stop_grabber_project',
                  project_id: project.config.project_id,
                })
              }
            >
              <Square className="h-3 w-3 fill-current" />
              <span>{g.stopCrawl}</span>
            </Button>
          ) : (
            <Button
              variant="outline"
              size="xs"
              data-testid="grabber-rerun-crawl"
              onClick={() =>
                sendIpcCommand({
                  type: 'start_grabber_project',
                  project_id: project.config.project_id,
                })
              }
            >
              <RefreshCw className="h-3 w-3" />
              <span>{g.rerunCrawl}</span>
            </Button>
          )}

          {canFinalizeMirror && (
            <Button
              variant="outline"
              size="xs"
              data-testid="grabber-finalize-mirror"
              onClick={handleFinalizeMirror}
            >
              <Link2 className="h-3 w-3 text-[var(--accent-brand)]" />
              <span>{g.finalizeMirror}</span>
            </Button>
          )}

          {/* Quick jump back to Steps 1–4 */}
          <div className="ml-1 flex items-center gap-0.5 rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-0.5">
            <span className="px-1.5 text-[11px] text-[var(--fg-muted)]">
              {g.jumpToStep}
            </span>
            {([1, 2, 3, 4] as GrabberWizardStep[]).map((num) => (
              <button
                key={num}
                type="button"
                data-testid={`grabber-back-step-${num}`}
                onClick={() => onJumpToStep(num)}
                className="num flex h-5 w-5 items-center justify-center rounded text-[11px] font-medium text-[var(--fg-secondary)] hover:bg-[var(--accent-soft)] hover:text-[var(--accent-brand)] cursor-pointer"
              >
                {num}
              </button>
            ))}
          </div>
        </div>
      </div>

      {/* Filter Chips, Search, Selection Helpers & View Switcher */}
      <div className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-5 py-2">
        <div className="flex flex-wrap items-center gap-1.5">
          {chips.map((chip) => (
            <button
              key={chip.id}
              type="button"
              data-testid={`grabber-chip-${chip.id}`}
              onClick={() => setFilterChip(chip.id)}
              className={cn(
                'rounded-full border px-2.5 py-0.5 text-[11.5px] font-medium transition-colors cursor-pointer',
                filterChip === chip.id
                  ? 'border-[var(--accent-brand)] bg-[var(--accent-soft)] text-[var(--accent-brand)]'
                  : 'border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--fg-secondary)] hover:text-[var(--fg-primary)]',
              )}
            >
              {chip.label}
            </button>
          ))}

          <div className="relative ml-1 flex items-center">
            <Search className="pointer-events-none absolute left-2 h-3.5 w-3.5 text-[var(--fg-muted)]" />
            <input
              type="text"
              aria-label={g.searchResourcesPlaceholder}
              placeholder={g.searchResourcesPlaceholder}
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              className="h-7 w-44 rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] pl-7 pr-2 text-[11.5px] text-[var(--fg-primary)] placeholder:text-[var(--fg-muted)] focus:border-[var(--accent-brand)] focus:outline-none"
            />
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <div className="flex items-center gap-1 text-[11.5px]">
            <Button variant="ghost" size="xs" onClick={handleSelectAllVisible}>
              {g.selectAll}
            </Button>
            <Button variant="ghost" size="xs" onClick={handleClearSelection}>
              {g.clearSelection}
            </Button>
            <Button variant="ghost" size="xs" onClick={handleInvertVisible}>
              {g.invertSelection}
            </Button>
          </div>

          <div
            role="tablist"
            aria-label="Results view mode"
            className="inline-flex rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-0.5"
          >
            {views.map((v) => {
              const Icon = v.icon;
              const active = resultLayout === v.id;
              return (
                <button
                  key={v.id}
                  type="button"
                  role="tab"
                  aria-selected={active}
                  data-testid={`grabber-layout-tab-${v.id}`}
                  onClick={() => setResultLayout(v.id)}
                  className={cn(
                    'inline-flex items-center gap-1 rounded-[5px] px-2 py-1 text-[11.5px] font-medium transition-colors cursor-pointer',
                    active
                      ? 'bg-[var(--bg-surface)] text-[var(--accent-brand)] shadow-xs'
                      : 'text-[var(--fg-muted)] hover:text-[var(--fg-primary)]',
                  )}
                >
                  <Icon className="h-3.5 w-3.5" />
                  <span>{v.label}</span>
                </button>
              );
            })}
          </div>
        </div>
      </div>

      {/* Results Body */}
      <div className="min-h-0 flex-1 overflow-hidden">
        {filteredResources.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center gap-2 px-6 text-center">
            <div className="text-[13.5px] font-medium text-[var(--fg-primary)]">
              {g.resultsEmptyTitle}
            </div>
            <p className="max-w-md text-[12px] text-[var(--fg-muted)]">
              {g.resultsEmptyHint}
            </p>
          </div>
        ) : resultLayout === 'tree' ? (
          <TreeView
            resources={filteredResources}
            selectedUrls={selectedUrls}
            onToggleUrl={toggleUrl}
            onSetUrlsSelected={setUrlsSelected}
          />
        ) : resultLayout === 'flat' ? (
          <FlatView
            resources={filteredResources}
            selectedUrls={selectedUrls}
            onToggleUrl={toggleUrl}
          />
        ) : (
          <ThumbnailGrid
            resources={filteredResources}
            selectedUrls={selectedUrls}
            onToggleUrl={toggleUrl}
          />
        )}
      </div>

      {/* Sticky Enqueue Action Bar */}
      <div className="flex shrink-0 flex-wrap items-center justify-between gap-3 border-t border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-5 py-2.5">
        <div className="flex items-center gap-2 text-[12px]">
          <span className="text-[var(--fg-secondary)]">{g.targetQueueLabel}:</span>
          <select
            aria-label={g.targetQueueLabel}
            value={enqueueQueueId}
            onChange={(e) => setEnqueueQueueId(e.target.value)}
            className="h-7 rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 text-[12px]"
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

        <Button
          variant="primary"
          size="sm"
          data-testid="grabber-enqueue-selected"
          disabled={selectedUrls.size === 0}
          onClick={handleEnqueue}
        >
          <Download className="h-3.5 w-3.5" />
          <span>
            {g.enqueueSelected} ({selectedUrls.size})
          </span>
        </Button>
      </div>
    </div>
  );
}
