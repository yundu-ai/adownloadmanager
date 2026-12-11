import { useMemo, useRef } from 'react';
import { useGSAP } from '@gsap/react';
import gsap from 'gsap';
import {
  AlertCircle,
  ArrowDownToLine,
  CalendarClock,
  CheckCircle2,
  Clock,
  Folder,
  Globe,
  HardDrive,
  Layers,
  Settings,
} from 'lucide-react';
import { useShallow } from 'zustand/react/shallow';
import { Badge } from '@/components/ui/badge';
import { useI18n } from '@/i18n';
import { cn } from '@/lib/utils';
import { useCategoriesStore } from '@/stores/categories';
import { useConnectionStore } from '@/stores/connection';
import { useGrabberStore } from '@/stores/grabber';
import {
  computeTaskStatusCounts,
  useTasksStore,
  type TaskStatusFilter,
} from '@/stores/tasks';
import { shouldReduceMotion, useUiStore } from '@/stores/ui';
import { GrabberNavList } from './GrabberNavList';
import { QueueNavList } from './QueueNavList';
import { QuotaMiniGauge } from './QuotaMiniGauge';

gsap.registerPlugin(useGSAP);

export function Sidebar() {
  const { t } = useI18n();
  const railRef = useRef<HTMLElement>(null);
  const firstRender = useRef(true);

  const sidebarCollapsed = useUiStore((s) => s.sidebarCollapsed);
  const activeView = useUiStore((s) => s.activeView);
  const setActiveView = useUiStore((s) => s.setActiveView);
  const reducedMotion = useUiStore((s) => s.reducedMotion);

  const statusFilter = useTasksStore((s) => s.statusFilter);
  const categoryFilter = useTasksStore((s) => s.categoryFilter);
  const queueFilter = useTasksStore((s) => s.queueFilter);
  const setStatusFilter = useTasksStore((s) => s.setStatusFilter);
  const setCategoryFilter = useTasksStore((s) => s.setCategoryFilter);

  const counts = useTasksStore(
    useShallow((s) => computeTaskStatusCounts(s.byId, s.order)),
  );
  const categories = useCategoriesStore((s) => s.categories);
  const grabberCount = useGrabberStore((s) => s.projects.length);
  const connStatus = useConnectionStore((s) => s.status);
  const portableMode = useConnectionStore((s) => s.portableMode);
  const daemonVersion = useConnectionStore((s) => s.daemonVersion);

  useGSAP(
    () => {
      if (!railRef.current) return;
      const targetWidth = sidebarCollapsed ? 62 : 244;
      const instant = firstRender.current || shouldReduceMotion(reducedMotion);
      firstRender.current = false;

      gsap.to(railRef.current, {
        width: targetWidth,
        duration: instant ? 0 : 0.22,
        ease: 'power2.out',
        overwrite: 'auto',
      });
      const labels = railRef.current.querySelectorAll('.rail-label');
      if (labels.length > 0) {
        gsap.fromTo(
          labels,
          { opacity: instant ? 1 : 0 },
          {
            opacity: 1,
            duration: instant ? 0 : 0.16,
            ease: 'power1.out',
            overwrite: 'auto',
          },
        );
      }
    },
    { scope: railRef, dependencies: [sidebarCollapsed, reducedMotion] },
  );

  const statusItems: Array<{
    key: TaskStatusFilter;
    label: string;
    count: number;
    icon: typeof Layers;
  }> = useMemo(
    () => [
      { key: 'all', label: t.nav.all, count: counts.all, icon: Layers },
      {
        key: 'downloading',
        label: t.nav.downloading,
        count: counts.downloading,
        icon: ArrowDownToLine,
      },
      { key: 'queued', label: t.nav.queued, count: counts.queued, icon: Clock },
      {
        key: 'completed',
        label: t.nav.completed,
        count: counts.completed,
        icon: CheckCircle2,
      },
      {
        key: 'paused_failed',
        label: t.nav.pausedFailed,
        count: counts.paused_failed,
        icon: AlertCircle,
      },
    ],
    [counts, t],
  );

  const connDotColor =
    connStatus === 'connected'
      ? 'bg-emerald-500'
      : connStatus === 'connecting'
        ? 'bg-amber-500 animate-pulse'
        : 'bg-red-500';

  return (
    <aside
      ref={railRef}
      data-testid="sidebar"
      data-collapsed={String(sidebarCollapsed)}
      style={{ width: sidebarCollapsed ? 62 : 244 }}
      className="flex h-full shrink-0 flex-col border-r border-[var(--border-subtle)] bg-[var(--bg-canvas)] overflow-hidden"
    >
      {/* Brand header */}
      <div className="flex h-13 shrink-0 items-center gap-2.5 border-b border-[var(--border-subtle)] px-3.5">
        <div className="flex h-7 w-7 shrink-0 items-center justify-center rounded-[7px] bg-[var(--accent-brand)] text-[var(--accent-fg)] shadow-xs">
          <ArrowDownToLine className="h-4 w-4 stroke-[2.25]" />
        </div>
        {!sidebarCollapsed && (
          <div className="rail-label flex min-w-0 flex-1 items-center justify-between gap-1.5">
            <div className="min-w-0">
              <div className="flex items-center gap-1.5">
                <span className="text-[13.5px] font-semibold tracking-tight text-[var(--fg-primary)]">
                  {t.app.name}
                </span>
                {portableMode && (
                  <Badge variant="accent" className="px-1.5 py-0 text-[10px]">
                    <HardDrive className="h-2.5 w-2.5" />
                    {t.app.portableBadge}
                  </Badge>
                )}
              </div>
            </div>
            <span
              title={
                connStatus === 'connected'
                  ? `${t.connection.connected}${daemonVersion ? ` v${daemonVersion}` : ''}`
                  : t.connection.disconnected
              }
              className={cn('h-2 w-2 shrink-0 rounded-full', connDotColor)}
            />
          </div>
        )}
      </div>

      {/* Scrollable navigation groups */}
      <nav className="flex-1 space-y-4 overflow-y-auto px-2 py-3" aria-label="Primary navigation">
        {/* Status views */}
        <div>
          {!sidebarCollapsed && (
            <div className="rail-label mb-1 px-2 text-[11.5px] font-medium text-[var(--fg-muted)]">
              {t.nav.statusSection}
            </div>
          )}
          <div className="space-y-0.5">
            {statusItems.map((item) => {
              const Icon = item.icon;
              const active =
                activeView === 'tasks' &&
                !categoryFilter &&
                !queueFilter &&
                statusFilter === item.key;
              return (
                <button
                  key={item.key}
                  type="button"
                  title={sidebarCollapsed ? `${item.label} (${item.count})` : undefined}
                  onClick={() => {
                    setActiveView('tasks');
                    setStatusFilter(item.key);
                  }}
                  className={cn(
                    'flex w-full items-center gap-2.5 rounded-[var(--radius-control)] px-2.5 py-1.5 text-left text-[12.5px] transition-colors cursor-pointer',
                    active
                      ? 'bg-[var(--accent-soft)] font-medium text-[var(--accent-brand)]'
                      : 'text-[var(--fg-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--fg-primary)]',
                    sidebarCollapsed && 'justify-center px-0',
                  )}
                >
                  <Icon className="h-4 w-4 shrink-0" />
                  {!sidebarCollapsed && (
                    <>
                      <span className="rail-label flex-1 truncate">{item.label}</span>
                      <span
                        className={cn(
                          'rail-label num text-[11px]',
                          active ? 'text-[var(--accent-brand)]' : 'text-[var(--fg-muted)]',
                        )}
                      >
                        {item.count}
                      </span>
                    </>
                  )}
                </button>
              );
            })}
          </div>
        </div>

        {/* Categories */}
        {!sidebarCollapsed && (
          <div className="rail-label">
            <div className="mb-1 px-2 text-[11.5px] font-medium text-[var(--fg-muted)]">
              {t.nav.categoriesSection}
            </div>
            {categories.length === 0 ? (
              <div className="px-2.5 py-1 text-[11.5px] text-[var(--fg-muted)]">
                {t.nav.noCategories}
              </div>
            ) : (
              <div className="space-y-0.5">
                {categories.map((cat) => {
                  const active = activeView === 'tasks' && categoryFilter === cat.name;
                  return (
                    <button
                      key={cat.id}
                      type="button"
                      onClick={() => {
                        setActiveView('tasks');
                        setCategoryFilter(cat.name);
                      }}
                      className={cn(
                        'flex w-full items-center gap-2 rounded-[var(--radius-control)] px-2.5 py-1.5 text-left text-[12.5px] transition-colors cursor-pointer',
                        active
                          ? 'bg-[var(--accent-soft)] font-medium text-[var(--accent-brand)]'
                          : 'text-[var(--fg-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--fg-primary)]',
                      )}
                    >
                      <Folder className="h-3.5 w-3.5 shrink-0 opacity-80" />
                      <span className="flex-1 truncate">{cat.name}</span>
                    </button>
                  );
                })}
              </div>
            )}
          </div>
        )}

        {/* Queues (Download Queue vs Sync Queue) with cross-queue DnD */}
        {!sidebarCollapsed && <QueueNavList />}

        {/* Saved Grabber Projects with right-click context actions */}
        {!sidebarCollapsed && <GrabberNavList />}

        {/* Tools / Workspace */}
        <div>
          {!sidebarCollapsed && (
            <div className="rail-label mb-1 px-2 text-[11.5px] font-medium text-[var(--fg-muted)]">
              {t.nav.toolsSection}
            </div>
          )}
          <div className="space-y-0.5">
            <button
              type="button"
              title={sidebarCollapsed ? t.nav.scheduler : undefined}
              onClick={() => setActiveView('scheduler')}
              className={cn(
                'flex w-full items-center gap-2.5 rounded-[var(--radius-control)] px-2.5 py-1.5 text-left text-[12.5px] transition-colors cursor-pointer',
                activeView === 'scheduler'
                  ? 'bg-[var(--accent-soft)] font-medium text-[var(--accent-brand)]'
                  : 'text-[var(--fg-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--fg-primary)]',
                sidebarCollapsed && 'justify-center px-0',
              )}
            >
              <CalendarClock className="h-4 w-4 shrink-0" />
              {!sidebarCollapsed && (
                <span className="rail-label flex-1 truncate">{t.nav.scheduler}</span>
              )}
            </button>

            <button
              type="button"
              title={sidebarCollapsed ? t.nav.grabber : undefined}
              onClick={() => setActiveView('grabber')}
              className={cn(
                'flex w-full items-center gap-2.5 rounded-[var(--radius-control)] px-2.5 py-1.5 text-left text-[12.5px] transition-colors cursor-pointer',
                activeView === 'grabber'
                  ? 'bg-[var(--accent-soft)] font-medium text-[var(--accent-brand)]'
                  : 'text-[var(--fg-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--fg-primary)]',
                sidebarCollapsed && 'justify-center px-0',
              )}
            >
              <Globe className="h-4 w-4 shrink-0" />
              {!sidebarCollapsed && (
                <>
                  <span className="rail-label flex-1 truncate">{t.nav.grabber}</span>
                  {grabberCount > 0 && (
                    <span className="rail-label num text-[11px] text-[var(--fg-muted)]">
                      {grabberCount}
                    </span>
                  )}
                </>
              )}
            </button>
          </div>
        </div>
      </nav>

      {/* Bottom Quota Mini-Gauge + Settings */}
      <div className="shrink-0 space-y-2 border-t border-[var(--border-subtle)] p-2.5">
        <QuotaMiniGauge collapsed={sidebarCollapsed} />

        <button
          type="button"
          title={sidebarCollapsed ? t.nav.settings : undefined}
          onClick={() => setActiveView('settings')}
          className={cn(
            'flex w-full items-center gap-2.5 rounded-[var(--radius-control)] px-2.5 py-1.5 text-left text-[12.5px] transition-colors cursor-pointer',
            activeView === 'settings'
              ? 'bg-[var(--accent-soft)] font-medium text-[var(--accent-brand)]'
              : 'text-[var(--fg-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--fg-primary)]',
            sidebarCollapsed && 'justify-center px-0',
          )}
        >
          <Settings className="h-4 w-4 shrink-0" />
          {!sidebarCollapsed && (
            <span className="rail-label flex-1 truncate">{t.nav.settings}</span>
          )}
        </button>
      </div>
    </aside>
  );
}
