import { useEffect, useRef, useState } from 'react';
import {
  ArrowDown,
  CheckCheck,
  Gauge,
  Globe,
  Languages,
  ListPlus,
  Monitor,
  Moon,
  OctagonX,
  PanelLeftClose,
  PanelLeftOpen,
  Pause,
  Play,
  Plus,
  Radio,
  Search,
  SlidersHorizontal,
  Sun,
  Target,
  Trash2,
  X,
} from 'lucide-react';
import { useShallow } from 'zustand/react/shallow';
import { Button } from '@/components/ui/button';
import { useI18n } from '@/i18n';
import { sendIpcCommand } from '@/ipc/dispatch';
import { formatSpeed } from '@/lib/format';
import { cn } from '@/lib/utils';
import { useDialogsStore } from '@/stores/dialogs';
import { useQueuesStore } from '@/stores/queues';
import { useSettingsStore } from '@/stores/settings';
import type { ToolbarButtonId } from '@/stores/tablePrefs';
import { computeAggregateProgress, useTasksStore } from '@/stores/tasks';
import { useUiStore } from '@/stores/ui';
import { toggleDropTargetHost, useWindowsStore } from '@/stores/windows';
import { getToolbarButtonLabel, ToolbarCustomizer } from './ToolbarCustomizer';

export function TopBar() {
  const { lang, t, toggleLanguage } = useI18n();
  const searchInputRef = useRef<HTMLInputElement>(null);
  const [customizerOpen, setCustomizerOpen] = useState(false);

  const sidebarCollapsed = useUiStore((s) => s.sidebarCollapsed);
  const toggleSidebar = useUiStore((s) => s.toggleSidebar);
  const theme = useUiStore((s) => s.theme);
  const cycleTheme = useUiStore((s) => s.cycleTheme);
  const setActiveView = useUiStore((s) => s.setActiveView);
  const toolbarButtons = useUiStore((s) => s.toolbarButtons);

  const searchQuery = useTasksStore((s) => s.searchQuery);
  const setSearchQuery = useTasksStore((s) => s.setSearchQuery);
  const selectedIds = useTasksStore((s) => s.selectedIds);
  const { totalSpeedBps } = useTasksStore(
    useShallow((s) => {
      const agg = computeAggregateProgress(s.byId, s.order);
      return { totalSpeedBps: agg.totalSpeedBps };
    }),
  );

  const openAddDownload = useDialogsStore((s) => s.openAddDownload);
  const openAddMedia = useDialogsStore((s) => s.openAddMedia);
  const openClipboardImport = useDialogsStore((s) => s.openClipboardImport);
  const openDeleteConfirm = useDialogsStore((s) => s.openDeleteConfirm);

  const speedLimiterEnabled = useSettingsStore(
    (s) => s.settings?.speed_limiter_enabled ?? false,
  );
  const globalLimitKbps = useSettingsStore(
    (s) => s.settings?.global_speed_limit_kbps ?? 0,
  );
  const quotaPausedCount = useQueuesStore(
    (s) => s.quota.quota_paused_task_ids.length,
  );
  const dropTargetOpen = useWindowsStore((s) => s.dropTargetOpen);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'f') {
        event.preventDefault();
        searchInputRef.current?.focus();
        searchInputRef.current?.select();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, []);

  const handleToggleSpeedLimiter = () => {
    const nextEnabled = !speedLimiterEnabled;
    const limit = globalLimitKbps > 0 ? globalLimitKbps : 2048;
    sendIpcCommand({
      type: 'set_global_speed_limiter',
      enabled: nextEnabled,
      limit_kbps: limit,
    });
  };

  const renderToolbarButton = (id: ToolbarButtonId) => {
    const label = getToolbarButtonLabel(id, t);
    const hasSelection = selectedIds.length > 0;

    switch (id) {
      case 'add_url':
        return (
          <Button
            key={id}
            variant="primary"
            size="sm"
            data-testid="toolbar-btn-add_url"
            onClick={() => {
              setActiveView('tasks');
              openAddDownload();
            }}
          >
            <Plus className="h-3.5 w-3.5 stroke-[2.5]" />
            <span>{label}</span>
          </Button>
        );
      case 'add_media':
        return (
          <Button
            key={id}
            variant="ghost"
            size="sm"
            title={label}
            data-testid="toolbar-btn-add_media"
            onClick={() => {
              setActiveView('tasks');
              openAddMedia();
            }}
          >
            <Radio className="h-3.5 w-3.5" />
            <span className="hidden xl:inline">{label}</span>
          </Button>
        );
      case 'batch_clipboard':
        return (
          <Button
            key={id}
            variant="ghost"
            size="sm"
            title={label}
            data-testid="toolbar-btn-batch_clipboard"
            onClick={() => {
              setActiveView('tasks');
              openClipboardImport();
            }}
          >
            <ListPlus className="h-3.5 w-3.5" />
            <span className="hidden xl:inline">{label}</span>
          </Button>
        );
      case 'grabber':
        return (
          <Button
            key={id}
            variant="ghost"
            size="sm"
            title={label}
            data-testid="toolbar-btn-grabber"
            onClick={() => setActiveView('grabber')}
          >
            <Globe className="h-3.5 w-3.5" />
            <span className="hidden xl:inline">{label}</span>
          </Button>
        );
      case 'resume':
        return (
          <Button
            key={id}
            variant="ghost"
            size="icon"
            aria-label={label}
            title={label}
            disabled={!hasSelection}
            data-testid="toolbar-btn-resume"
            onClick={() => {
              for (const taskId of selectedIds) {
                sendIpcCommand({ type: 'resume_task', task_id: taskId });
              }
            }}
          >
            <Play className="h-3.5 w-3.5" />
          </Button>
        );
      case 'pause':
        return (
          <Button
            key={id}
            variant="ghost"
            size="icon"
            aria-label={label}
            title={label}
            disabled={!hasSelection}
            data-testid="toolbar-btn-pause"
            onClick={() => {
              for (const taskId of selectedIds) {
                sendIpcCommand({ type: 'cancel_task', task_id: taskId });
              }
            }}
          >
            <Pause className="h-3.5 w-3.5" />
          </Button>
        );
      case 'stop_all':
        return (
          <Button
            key={id}
            variant="ghost"
            size="icon"
            aria-label={label}
            title={label}
            data-testid="toolbar-btn-stop_all"
            onClick={() => sendIpcCommand({ type: 'pause_all_tasks' })}
          >
            <OctagonX className="h-3.5 w-3.5" />
          </Button>
        );
      case 'clear_completed':
        return (
          <Button
            key={id}
            variant="ghost"
            size="icon"
            aria-label={label}
            title={label}
            data-testid="toolbar-btn-clear_completed"
            onClick={() =>
              sendIpcCommand({ type: 'clear_completed_tasks', delete_files: false })
            }
          >
            <CheckCheck className="h-3.5 w-3.5" />
          </Button>
        );
      case 'delete_selected':
        return (
          <Button
            key={id}
            variant="ghost"
            size="icon"
            aria-label={label}
            title={label}
            disabled={!hasSelection}
            data-testid="toolbar-btn-delete_selected"
            className="hover:text-[var(--status-danger)]"
            onClick={() => openDeleteConfirm(selectedIds)}
          >
            <Trash2 className="h-3.5 w-3.5" />
          </Button>
        );
    }
  };

  const ThemeIcon = theme === 'light' ? Sun : theme === 'dark' ? Moon : Monitor;
  const themeTitle =
    theme === 'light'
      ? t.topbar.themeLight
      : theme === 'dark'
        ? t.topbar.themeDark
        : t.topbar.themeSystem;

  const visibleButtons = toolbarButtons.filter((b) => b.visible);

  return (
    <header
      data-tauri-drag-region
      className="relative flex h-13 shrink-0 items-center justify-between gap-3 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3"
    >
      {/* Left: Rail toggle + customizable toolbar actions */}
      <div className="flex items-center gap-1" data-testid="topbar-actions">
        <Button
          variant="ghost"
          size="icon"
          aria-label={sidebarCollapsed ? t.nav.expandSidebar : t.nav.collapseSidebar}
          title={sidebarCollapsed ? t.nav.expandSidebar : t.nav.collapseSidebar}
          onClick={toggleSidebar}
        >
          {sidebarCollapsed ? (
            <PanelLeftOpen className="h-4 w-4" />
          ) : (
            <PanelLeftClose className="h-4 w-4" />
          )}
        </Button>

        <div className="flex items-center gap-1">
          {visibleButtons.map((btn) => renderToolbarButton(btn.id))}
        </div>

        <Button
          variant="ghost"
          size="icon"
          aria-label={t.topbar.customizeToolbar}
          title={t.topbar.customizeToolbar}
          onClick={() => setCustomizerOpen((open) => !open)}
        >
          <SlidersHorizontal className="h-3.5 w-3.5" />
        </Button>
      </div>

      {customizerOpen && (
        <ToolbarCustomizer onClose={() => setCustomizerOpen(false)} />
      )}

      {/* Center: Global Search (Ctrl/Cmd+F, Escape clears) */}
      <div className="relative flex max-w-md flex-1 items-center">
        <Search className="pointer-events-none absolute left-2.5 h-3.5 w-3.5 text-[var(--fg-muted)]" />
        <input
          ref={searchInputRef}
          type="text"
          role="searchbox"
          aria-label={t.topbar.searchPlaceholder}
          value={searchQuery}
          onChange={(e) => {
            setActiveView('tasks');
            setSearchQuery(e.target.value);
          }}
          onKeyDown={(e) => {
            if (e.key === 'Escape') {
              setSearchQuery('');
              e.currentTarget.blur();
            }
          }}
          placeholder={t.topbar.searchPlaceholder}
          className="h-8 w-full rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] pl-8 pr-16 text-[12.5px] text-[var(--fg-primary)] placeholder:text-[var(--fg-muted)] transition-colors focus:border-[var(--accent-brand)] focus:bg-[var(--bg-surface)] focus:outline-none"
        />
        {searchQuery ? (
          <button
            type="button"
            aria-label={t.topbar.clearSearch}
            onClick={() => setSearchQuery('')}
            className="absolute right-2 flex h-5 w-5 items-center justify-center rounded text-[var(--fg-muted)] hover:bg-[var(--bg-muted)] hover:text-[var(--fg-primary)] cursor-pointer"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        ) : (
          <span className="pointer-events-none absolute right-2.5 hidden rounded border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-1.5 py-0.5 text-[10px] text-[var(--fg-muted)] md:inline">
            {t.topbar.searchShortcut}
          </span>
        )}
      </div>

      {/* Right: Live Telemetry Speed/Quota Capsule + Theme & Language */}
      <div className="flex items-center gap-1.5">
        <button
          type="button"
          data-testid="speed-quota-capsule"
          title={t.topbar.toggleSpeedLimiter}
          onClick={handleToggleSpeedLimiter}
          className={cn(
            'flex h-8 items-center gap-2 rounded-full border px-3 text-[12px] transition-colors cursor-pointer',
            speedLimiterEnabled
              ? 'border-[var(--status-warning)] bg-amber-500/10 text-[var(--status-warning)]'
              : 'border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--fg-primary)] hover:bg-[var(--bg-hover)]',
          )}
        >
          <ArrowDown className="h-3.5 w-3.5 text-[var(--accent-brand)]" />
          <span className="num font-medium">{formatSpeed(totalSpeedBps)}</span>
          <span className="h-3.5 w-px bg-[var(--border-subtle)]" />
          <Gauge className="h-3.5 w-3.5 opacity-80" />
          <span className="hidden text-[11.5px] lg:inline">
            {speedLimiterEnabled
              ? `${t.topbar.speedLimiterOn} ${globalLimitKbps > 0 ? `${globalLimitKbps} KB/s` : ''}`.trim()
              : t.topbar.speedLimiterOff}
          </span>
          {quotaPausedCount > 0 && (
            <span
              title={t.quota.pausedPill}
              className="h-2 w-2 rounded-full bg-[var(--status-warning)]"
            />
          )}
        </button>

        <Button
          variant={dropTargetOpen ? 'secondary' : 'ghost'}
          size="icon"
          aria-label={t.windows.toggleDropTarget}
          title={t.windows.toggleDropTarget}
          data-testid="topbar-drop-target-toggle"
          onClick={() => void toggleDropTargetHost()}
        >
          <Target className="h-4 w-4" />
        </Button>

        <Button
          variant="ghost"
          size="icon"
          aria-label={themeTitle}
          title={themeTitle}
          onClick={cycleTheme}
        >
          <ThemeIcon className="h-4 w-4" />
        </Button>

        <Button
          variant="ghost"
          size="sm"
          aria-label={t.topbar.switchLanguage}
          title={t.topbar.switchLanguage}
          onClick={toggleLanguage}
          className="px-2 text-[12px]"
        >
          <Languages className="h-3.5 w-3.5" />
          <span>{lang === 'zh-CN' ? '中文' : 'EN'}</span>
        </Button>
      </div>
    </header>
  );
}
