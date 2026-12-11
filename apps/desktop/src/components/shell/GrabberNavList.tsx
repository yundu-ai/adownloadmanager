import { useEffect, useRef, useState } from 'react';
import {
  CalendarClock,
  Clock,
  Globe,
  Loader2,
  Pencil,
  Play,
  Plus,
  Square,
  Trash2,
} from 'lucide-react';
import { useI18n } from '@/i18n';
import { sendIpcCommand } from '@/ipc/dispatch';
import type { GrabberProjectStatusDto } from '@/ipc/types';
import { cn } from '@/lib/utils';
import { useGrabberStore } from '@/stores/grabber';
import { useUiStore } from '@/stores/ui';

interface ContextMenuState {
  project: GrabberProjectStatusDto;
  x: number;
  y: number;
}

export function GrabberNavList() {
  const { t } = useI18n();
  const g = t.grabber;

  const projects = useGrabberStore((s) => s.projects);
  const activeProjectId = useGrabberStore((s) => s.activeProjectId);
  const openProject = useGrabberStore((s) => s.openProject);
  const openNewProject = useGrabberStore((s) => s.openNewProject);
  const removeProject = useGrabberStore((s) => s.removeProject);
  const activeView = useUiStore((s) => s.activeView);
  const setActiveView = useUiStore((s) => s.setActiveView);

  const [menu, setMenu] = useState<ContextMenuState | null>(null);
  const menuRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!menu) return;
    const onMouseDown = (event: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(event.target as Node)) {
        setMenu(null);
      }
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.stopPropagation();
        setMenu(null);
      }
    };
    window.addEventListener('mousedown', onMouseDown);
    window.addEventListener('keydown', onKeyDown);
    return () => {
      window.removeEventListener('mousedown', onMouseDown);
      window.removeEventListener('keydown', onKeyDown);
    };
  }, [menu]);

  const handleOpenProject = (p: GrabberProjectStatusDto) => {
    setActiveView('grabber');
    openProject(p.config.project_id);
  };

  const handleContextMenu = (
    e: React.MouseEvent,
    project: GrabberProjectStatusDto,
  ) => {
    e.preventDefault();
    const x = Math.min(e.clientX, Math.max(8, window.innerWidth - 196));
    const y = Math.min(e.clientY, Math.max(8, window.innerHeight - 190));
    setMenu({ project, x, y });
  };

  return (
    <div className="rail-label" data-testid="sidebar-grabber-projects">
      <div className="mb-1 flex items-center justify-between px-2">
        <span className="text-[11.5px] font-medium text-[var(--fg-muted)]">
          {g.sidebarSection}
        </span>
        <button
          type="button"
          title={g.newProject}
          aria-label={g.newProject}
          onClick={() => {
            setActiveView('grabber');
            openNewProject();
          }}
          className="flex h-4.5 w-4.5 items-center justify-center rounded text-[var(--fg-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--fg-primary)] cursor-pointer"
        >
          <Plus className="h-3.5 w-3.5" />
        </button>
      </div>

      {projects.length === 0 ? (
        <div className="px-2.5 py-1 text-[11.5px] text-[var(--fg-muted)]">
          {g.sidebarEmpty}
        </div>
      ) : (
        <div className="space-y-0.5">
          {projects.map((project) => {
            const pid = project.config.project_id;
            const isCrawling = project.state === 'crawling';
            const hasSchedule = Boolean(
              project.config.schedule &&
                (project.config.schedule.start_enabled ||
                  project.config.schedule.stop_enabled ||
                  project.config.schedule.start_on_startup),
            );
            const active = activeView === 'grabber' && activeProjectId === pid;
            const label = project.config.name || project.config.start_url;

            return (
              <button
                key={pid}
                type="button"
                data-testid={`sidebar-grabber-${pid}`}
                onClick={() => handleOpenProject(project)}
                onContextMenu={(e) => handleContextMenu(e, project)}
                className={cn(
                  'flex w-full items-center gap-2 rounded-[var(--radius-control)] px-2.5 py-1.5 text-left text-[12.5px] transition-colors cursor-pointer',
                  active
                    ? 'bg-[var(--accent-soft)] font-medium text-[var(--accent-brand)]'
                    : 'text-[var(--fg-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--fg-primary)]',
                )}
              >
                {isCrawling ? (
                  <Loader2
                    data-testid={`sidebar-grabber-spinner-${pid}`}
                    className="h-3.5 w-3.5 shrink-0 animate-spin text-[var(--accent-brand)]"
                  />
                ) : (
                  <Globe className="h-3.5 w-3.5 shrink-0 opacity-80" />
                )}
                <span className="min-w-0 flex-1 truncate">{label}</span>
                {hasSchedule && (
                  <span
                    data-testid={`sidebar-grabber-scheduled-${pid}`}
                    title={t.nav.scheduledTooltip}
                  >
                    <Clock className="h-3 w-3 shrink-0 text-[var(--fg-muted)]" />
                  </span>
                )}
                {project.resources.length > 0 && (
                  <span className="num text-[10.5px] text-[var(--fg-muted)]">
                    {project.resources.length}
                  </span>
                )}
              </button>
            );
          })}
        </div>
      )}

      {/* Right-click context menu */}
      {menu && (
        <div
          ref={menuRef}
          role="menu"
          data-testid="grabber-project-context-menu"
          style={{ left: menu.x, top: menu.y }}
          className="fixed z-50 w-44 rounded-[var(--radius-panel)] border border-[var(--border-strong)] bg-[var(--bg-elevated)] p-1 text-[12px] shadow-xl"
        >
          {menu.project.state === 'crawling' ? (
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                sendIpcCommand({
                  type: 'stop_grabber_project',
                  project_id: menu.project.config.project_id,
                });
                setMenu(null);
              }}
              className="flex w-full items-center gap-2 rounded-[5px] px-2.5 py-1.5 text-left text-[var(--fg-primary)] hover:bg-[var(--bg-hover)] cursor-pointer"
            >
              <Square className="h-3.5 w-3.5 text-[var(--status-warning)]" />
              <span>{g.ctxStopCrawl}</span>
            </button>
          ) : (
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                sendIpcCommand({
                  type: 'start_grabber_project',
                  project_id: menu.project.config.project_id,
                });
                setActiveView('grabber');
                openProject(menu.project.config.project_id, { viewMode: 'results' });
                setMenu(null);
              }}
              className="flex w-full items-center gap-2 rounded-[5px] px-2.5 py-1.5 text-left text-[var(--fg-primary)] hover:bg-[var(--bg-hover)] cursor-pointer"
            >
              <Play className="h-3.5 w-3.5 text-[var(--accent-brand)]" />
              <span>{g.ctxStartCrawl}</span>
            </button>
          )}

          <button
            type="button"
            role="menuitem"
            onClick={() => {
              setActiveView('grabber');
              openProject(menu.project.config.project_id, {
                viewMode: 'wizard',
                wizardStep: 1,
              });
              setMenu(null);
            }}
            className="flex w-full items-center gap-2 rounded-[5px] px-2.5 py-1.5 text-left text-[var(--fg-primary)] hover:bg-[var(--bg-hover)] cursor-pointer"
          >
            <Pencil className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
            <span>{g.ctxEditWizard}</span>
          </button>

          <button
            type="button"
            role="menuitem"
            onClick={() => {
              setActiveView('grabber');
              openProject(menu.project.config.project_id, {
                viewMode: 'wizard',
                wizardStep: 4,
              });
              setMenu(null);
            }}
            className="flex w-full items-center gap-2 rounded-[5px] px-2.5 py-1.5 text-left text-[var(--fg-primary)] hover:bg-[var(--bg-hover)] cursor-pointer"
          >
            <CalendarClock className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
            <span>{g.ctxSchedule}</span>
          </button>

          <div className="my-1 h-px bg-[var(--border-subtle)]" />

          <button
            type="button"
            role="menuitem"
            onClick={() => {
              const pid = menu.project.config.project_id;
              sendIpcCommand({ type: 'delete_grabber_project', project_id: pid });
              removeProject(pid);
              setMenu(null);
            }}
            className="flex w-full items-center gap-2 rounded-[5px] px-2.5 py-1.5 text-left text-[var(--status-danger)] hover:bg-red-500/10 cursor-pointer"
          >
            <Trash2 className="h-3.5 w-3.5" />
            <span>{g.ctxDeleteProject}</span>
          </button>
        </div>
      )}
    </div>
  );
}
