import { FolderKanban, FolderOpen, FolderTree, Layers } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { useI18n } from '@/i18n';
import type { GrabberLayoutMode, GrabberProjectConfigDto } from '@/ipc/types';
import { pickFolder } from '@/lib/tauriBridge';
import { cn } from '@/lib/utils';
import { useQueuesStore } from '@/stores/queues';

export interface StepSaveProps {
  draft: GrabberProjectConfigDto;
  onPatch: (patch: Partial<GrabberProjectConfigDto>) => void;
}

export function StepSave({ draft, onPatch }: StepSaveProps) {
  const { t } = useI18n();
  const g = t.grabber;

  const queues = useQueuesStore((s) => s.queues);
  const downloadQueues = queues.filter((q) => q.queue_type === 'download');

  const layouts: Array<{
    mode: GrabberLayoutMode;
    title: string;
    desc: string;
    icon: typeof FolderTree;
  }> = [
    {
      mode: 'mirror_directory',
      title: g.layoutMirrorTitle,
      desc: g.layoutMirrorDesc,
      icon: FolderTree,
    },
    {
      mode: 'flat_directory',
      title: g.layoutFlatTitle,
      desc: g.layoutFlatDesc,
      icon: Layers,
    },
    {
      mode: 'by_category',
      title: g.layoutCategoryTitle,
      desc: g.layoutCategoryDesc,
      icon: FolderKanban,
    },
  ];

  const handleSelectLayout = (mode: GrabberLayoutMode) => {
    const patch: Partial<GrabberProjectConfigDto> = { layout_mode: mode };
    if (mode === 'mirror_directory') {
      patch.hide_duplicate_files = false;
    } else {
      patch.rewrite_links_for_offline = false;
    }
    onPatch(patch);
  };

  const handleBrowse = async () => {
    const picked = await pickFolder({
      title: g.targetDirLabel,
      defaultPath: draft.target_dir || undefined,
    });
    if (picked) {
      onPatch({ target_dir: picked });
    }
  };

  return (
    <div className="space-y-6" data-testid="grabber-step-2">
      {/* Save Layout Modes */}
      <section className="space-y-3">
        <h3 className="text-[13px] font-semibold text-[var(--fg-primary)]">
          {g.layoutHeading}
        </h3>

        <div className="space-y-2.5">
          {layouts.map((item) => {
            const Icon = item.icon;
            const active = draft.layout_mode === item.mode;
            return (
              <div
                key={item.mode}
                className={cn(
                  'rounded-[var(--radius-control)] border transition-colors',
                  active
                    ? 'border-[var(--accent-brand)] bg-[var(--accent-soft)]/70'
                    : 'border-[var(--border-subtle)] bg-[var(--bg-canvas)] hover:border-[var(--border-strong)]',
                )}
              >
                <label className="flex items-start gap-3 px-3.5 py-3 cursor-pointer">
                  <input
                    type="radio"
                    name="grabber-layout-mode"
                    data-testid={`grabber-layout-${item.mode}`}
                    checked={active}
                    onChange={() => handleSelectLayout(item.mode)}
                    className="mt-1 accent-[var(--accent-brand)]"
                  />
                  <Icon
                    className={cn(
                      'mt-0.5 h-4 w-4 shrink-0',
                      active ? 'text-[var(--accent-brand)]' : 'text-[var(--fg-muted)]',
                    )}
                  />
                  <div className="min-w-0 flex-1">
                    <div className="text-[12.5px] font-medium text-[var(--fg-primary)]">
                      {item.title}
                    </div>
                    <div className="mt-0.5 text-[11.5px] text-[var(--fg-secondary)]">
                      {item.desc}
                    </div>
                  </div>
                </label>

                {item.mode === 'mirror_directory' && active && (
                  <div className="border-t border-[var(--border-subtle)]/80 bg-[var(--bg-surface)]/70 px-4 py-2.5 pl-10">
                    <label className="flex items-start gap-2.5 cursor-pointer">
                      <input
                        type="checkbox"
                        data-testid="grabber-rewrite-offline"
                        checked={draft.rewrite_links_for_offline}
                        onChange={(e) =>
                          onPatch({ rewrite_links_for_offline: e.target.checked })
                        }
                        className="mt-0.5 h-3.5 w-3.5 rounded accent-[var(--accent-brand)]"
                      />
                      <div>
                        <div className="text-[12px] font-medium text-[var(--fg-primary)]">
                          {g.rewriteOfflineLabel}
                        </div>
                        <div className="text-[11px] text-[var(--fg-muted)]">
                          {g.rewriteOfflineHint}
                        </div>
                      </div>
                    </label>
                  </div>
                )}
              </div>
            );
          })}
        </div>
      </section>

      {/* Target Directory & Queue */}
      <section className="space-y-4 border-t border-[var(--border-subtle)] pt-5">
        <div className="space-y-1.5">
          <label
            htmlFor="grabber-target-dir"
            className="block text-[12px] font-medium text-[var(--fg-secondary)]"
          >
            {g.targetDirLabel}
          </label>
          <div className="flex items-center gap-2">
            <Input
              id="grabber-target-dir"
              data-testid="grabber-target-dir"
              placeholder={g.targetDirPlaceholder}
              value={draft.target_dir}
              onChange={(e) => onPatch({ target_dir: e.target.value })}
              className="num flex-1"
            />
            <Button
              variant="outline"
              size="sm"
              data-testid="grabber-browse-dir"
              onClick={() => void handleBrowse()}
            >
              <FolderOpen className="h-3.5 w-3.5" />
              <span>{g.browseDir}</span>
            </Button>
          </div>
          {draft.layout_mode === 'by_category' && (
            <p className="text-[11.5px] text-[var(--fg-muted)]">
              {g.targetDirCategoryHint}
            </p>
          )}
        </div>

        <div className="space-y-1.5">
          <label
            htmlFor="grabber-target-queue"
            className="block text-[12px] font-medium text-[var(--fg-secondary)]"
          >
            {g.targetQueueLabel}
          </label>
          <select
            id="grabber-target-queue"
            data-testid="grabber-target-queue"
            value={draft.queue_id}
            onChange={(e) => onPatch({ queue_id: e.target.value })}
            className="h-8 w-full max-w-sm rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-[12.5px] text-[var(--fg-primary)] focus:border-[var(--accent-brand)] focus:outline-none"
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
      </section>
    </div>
  );
}
