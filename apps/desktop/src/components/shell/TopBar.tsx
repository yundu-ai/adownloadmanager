import { useEffect, useRef } from 'react';
import {
  ArrowDown,
  Gauge,
  Globe,
  Languages,
  ListPlus,
  Monitor,
  Moon,
  PanelLeftClose,
  PanelLeftOpen,
  Plus,
  Radio,
  Search,
  Sun,
  X,
} from 'lucide-react';
import { useShallow } from 'zustand/react/shallow';
import { Button } from '@/components/ui/button';
import { useI18n } from '@/i18n';
import { sendIpcCommand } from '@/ipc/dispatch';
import { formatSpeed } from '@/lib/format';
import { cn } from '@/lib/utils';
import { useQueuesStore } from '@/stores/queues';
import { useSettingsStore } from '@/stores/settings';
import { computeAggregateProgress, useTasksStore } from '@/stores/tasks';
import { useUiStore } from '@/stores/ui';

export function TopBar() {
  const { lang, t, toggleLanguage } = useI18n();
  const searchInputRef = useRef<HTMLInputElement>(null);

  const sidebarCollapsed = useUiStore((s) => s.sidebarCollapsed);
  const toggleSidebar = useUiStore((s) => s.toggleSidebar);
  const theme = useUiStore((s) => s.theme);
  const cycleTheme = useUiStore((s) => s.cycleTheme);
  const setActiveView = useUiStore((s) => s.setActiveView);
  const setActionBanner = useUiStore((s) => s.setActionBanner);

  const searchQuery = useTasksStore((s) => s.searchQuery);
  const setSearchQuery = useTasksStore((s) => s.setSearchQuery);
  const { totalSpeedBps } = useTasksStore(
    useShallow((s) => {
      const agg = computeAggregateProgress(s.byId, s.order);
      return { totalSpeedBps: agg.totalSpeedBps };
    }),
  );

  const speedLimiterEnabled = useSettingsStore(
    (s) => s.settings?.speed_limiter_enabled ?? false,
  );
  const globalLimitKbps = useSettingsStore(
    (s) => s.settings?.global_speed_limit_kbps ?? 0,
  );
  const quotaPausedCount = useQueuesStore(
    (s) => s.quota.quota_paused_task_ids.length,
  );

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

  const ThemeIcon = theme === 'light' ? Sun : theme === 'dark' ? Moon : Monitor;
  const themeTitle =
    theme === 'light'
      ? t.topbar.themeLight
      : theme === 'dark'
        ? t.topbar.themeDark
        : t.topbar.themeSystem;

  return (
    <header
      data-tauri-drag-region
      className="flex h-13 shrink-0 items-center justify-between gap-3 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3"
    >
      {/* Left: Rail toggle + primary task CTAs */}
      <div className="flex items-center gap-1.5">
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

        <Button
          variant="primary"
          size="sm"
          onClick={() => {
            setActiveView('tasks');
            setActionBanner(t.topbar.newDownload);
          }}
        >
          <Plus className="h-3.5 w-3.5 stroke-[2.5]" />
          <span>{t.topbar.newDownload}</span>
        </Button>

        <div className="hidden items-center gap-1 sm:flex">
          <Button
            variant="ghost"
            size="sm"
            onClick={() => {
              setActiveView('tasks');
              setActionBanner(t.topbar.stream);
            }}
          >
            <Radio className="h-3.5 w-3.5" />
            <span>{t.topbar.stream}</span>
          </Button>
          <Button
            variant="ghost"
            size="sm"
            onClick={() => {
              setActiveView('tasks');
              setActionBanner(t.topbar.batch);
            }}
          >
            <ListPlus className="h-3.5 w-3.5" />
            <span>{t.topbar.batch}</span>
          </Button>
          <Button
            variant="ghost"
            size="sm"
            onClick={() => setActiveView('grabber')}
          >
            <Globe className="h-3.5 w-3.5" />
            <span>{t.topbar.grabber}</span>
          </Button>
        </div>
      </div>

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
