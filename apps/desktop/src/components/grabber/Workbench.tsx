import { useEffect, useMemo, useState } from 'react';
import { Globe, Plus } from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { useI18n } from '@/i18n';
import { sendIpcCommand } from '@/ipc/dispatch';
import type { GrabberProjectConfigDto } from '@/ipc/types';
import { cn } from '@/lib/utils';
import { useGrabberStore } from '@/stores/grabber';
import { useSettingsStore } from '@/stores/settings';
import { useUiStore } from '@/stores/ui';
import {
  createClientProjectId,
  createDefaultGrabberConfig,
} from './helpers';
import { ResultsWorkbench } from './ResultsWorkbench';
import { Wizard } from './Wizard';

export function GrabberWorkbench() {
  const { t } = useI18n();
  const g = t.grabber;

  const projects = useGrabberStore((s) => s.projects);
  const activeProjectId = useGrabberStore((s) => s.activeProjectId);
  const wizardStep = useGrabberStore((s) => s.wizardStep);
  const viewMode = useGrabberStore((s) => s.viewMode);
  const setWizardStep = useGrabberStore((s) => s.setWizardStep);
  const setViewMode = useGrabberStore((s) => s.setViewMode);
  const setActiveProjectId = useGrabberStore((s) => s.setActiveProjectId);
  const upsertProject = useGrabberStore((s) => s.upsertProject);
  const openNewProject = useGrabberStore((s) => s.openNewProject);
  const setActionBanner = useUiStore((s) => s.setActionBanner);
  const defaultDownloadDir = useSettingsStore(
    (s) => s.settings?.download_dir ?? '',
  );

  const activeProject = useMemo(
    () =>
      activeProjectId
        ? projects.find((p) => p.config.project_id === activeProjectId) ?? null
        : null,
    [projects, activeProjectId],
  );

  const [draft, setDraft] = useState<GrabberProjectConfigDto>(() =>
    activeProject
      ? { ...activeProject.config }
      : createDefaultGrabberConfig(defaultDownloadDir),
  );

  // Sync draft whenever switching active project or creating a new one.
  useEffect(() => {
    if (activeProject) {
      setDraft({ ...activeProject.config });
    } else {
      setDraft(createDefaultGrabberConfig(defaultDownloadDir));
    }
  }, [activeProjectId, activeProject?.config.cookie_header]);

  const handlePatch = (patch: Partial<GrabberProjectConfigDto>) => {
    setDraft((prev) => ({ ...prev, ...patch }));
  };

  const handleSave = (startAfter: boolean) => {
    const projectId = draft.project_id.trim() || createClientProjectId();
    const normalized: GrabberProjectConfigDto = {
      ...draft,
      project_id: projectId,
      name: draft.name.trim() || draft.start_url.trim(),
      start_url: draft.start_url.trim(),
      hide_duplicate_files:
        draft.layout_mode === 'mirror_directory'
          ? false
          : draft.hide_duplicate_files,
      rewrite_links_for_offline:
        draft.layout_mode === 'mirror_directory'
          ? draft.rewrite_links_for_offline
          : false,
    };

    sendIpcCommand({
      type: 'save_grabber_project',
      config: normalized,
    });

    upsertProject({
      config: normalized,
      state: startAfter ? 'crawling' : activeProject?.state ?? 'idle',
      pages_crawled: startAfter ? 0 : activeProject?.pages_crawled ?? 0,
      resources: startAfter ? [] : activeProject?.resources ?? [],
    });
    setActiveProjectId(projectId);
    setDraft(normalized);

    if (startAfter) {
      sendIpcCommand({
        type: 'start_grabber_project',
        project_id: projectId,
      });
      setViewMode('results');
    } else {
      setActionBanner(g.savedBanner, 'success');
    }
  };

  const titleText =
    activeProject?.config.name || draft.name.trim() || g.untitledProject;

  return (
    <div
      data-testid="grabber-workbench"
      className="flex h-full min-h-0 min-w-0 flex-col overflow-hidden bg-[var(--bg-surface)]"
    >
      {/* Top Workbench Header */}
      <header className="flex shrink-0 flex-wrap items-center justify-between gap-3 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-6 py-3">
        <div className="flex min-w-0 items-center gap-2.5">
          <Globe className="h-4.5 w-4.5 shrink-0 text-[var(--accent-brand)]" />
          <h1 className="truncate text-[15px] font-semibold text-[var(--fg-primary)]">
            {titleText}
          </h1>
          {activeProject && (
            <Badge
              variant={
                activeProject.state === 'crawling'
                  ? 'accent'
                  : activeProject.state === 'completed'
                    ? 'success'
                    : 'neutral'
              }
            >
              {activeProject.state === 'crawling'
                ? g.stateCrawling
                : activeProject.state === 'completed'
                  ? g.stateCompleted
                  : activeProject.state === 'stopped'
                    ? g.stateStopped
                    : g.stateIdle}
            </Badge>
          )}
        </div>

        <div className="flex items-center gap-2">
          <div className="inline-flex rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-0.5">
            <button
              type="button"
              data-testid="grabber-mode-tab-wizard"
              onClick={() => setViewMode('wizard')}
              className={cn(
                'rounded-[5px] px-2.5 py-1 text-[12px] font-medium transition-colors cursor-pointer',
                viewMode === 'wizard'
                  ? 'bg-[var(--bg-surface)] text-[var(--fg-primary)] shadow-xs'
                  : 'text-[var(--fg-muted)] hover:text-[var(--fg-primary)]',
              )}
            >
              {g.viewWizard}
            </button>
            <button
              type="button"
              data-testid="grabber-mode-tab-results"
              disabled={!activeProject}
              onClick={() => setViewMode('results')}
              className={cn(
                'inline-flex items-center gap-1.5 rounded-[5px] px-2.5 py-1 text-[12px] font-medium transition-colors cursor-pointer disabled:cursor-not-allowed disabled:opacity-45',
                viewMode === 'results'
                  ? 'bg-[var(--bg-surface)] text-[var(--fg-primary)] shadow-xs'
                  : 'text-[var(--fg-muted)] hover:text-[var(--fg-primary)]',
              )}
            >
              <span>{g.viewResults}</span>
              {activeProject && (
                <span className="num rounded-full bg-[var(--bg-muted)] px-1.5 py-0 text-[10.5px] text-[var(--fg-secondary)]">
                  {activeProject.resources.length}
                </span>
              )}
            </button>
          </div>

          <Button
            variant="outline"
            size="xs"
            data-testid="grabber-new-project-btn"
            onClick={() => {
              openNewProject();
              setDraft(createDefaultGrabberConfig(defaultDownloadDir));
            }}
          >
            <Plus className="h-3.5 w-3.5" />
            <span>{g.newProject}</span>
          </Button>
        </div>
      </header>

      {/* Main Content: Wizard or Results Workbench */}
      {viewMode === 'results' && activeProject ? (
        <ResultsWorkbench
          project={activeProject}
          onJumpToStep={(step) => {
            setWizardStep(step);
            setViewMode('wizard');
          }}
        />
      ) : (
        <Wizard
          draft={draft}
          step={wizardStep}
          onStepChange={setWizardStep}
          onChange={setDraft}
          onPatch={handlePatch}
          onSave={handleSave}
        />
      )}
    </div>
  );
}
