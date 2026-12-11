import { CalendarClock, Globe, ListOrdered, RefreshCw, Settings } from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { useI18n } from '@/i18n';
import { sendIpcCommand } from '@/ipc/dispatch';
import type { RowDensity, ThemeMode, VisualPreset } from '@/ipc/types';
import { cn } from '@/lib/utils';
import { useConnectionStore } from '@/stores/connection';
import { useQueuesStore } from '@/stores/queues';
import { useSettingsStore } from '@/stores/settings';
import { useUiStore, type ActiveView } from '@/stores/ui';
import { toggleDropTargetHost, useWindowsStore } from '@/stores/windows';

const ACCENT_SWATCHES = ['#2563eb', '#0284c7', '#059669', '#7c3aed', '#d97706', '#dc2626'];

export function ViewPlaceholder({ view }: { view: Exclude<ActiveView, 'tasks'> }) {
  const { t } = useI18n();
  const queues = useQueuesStore((s) => s.queues);
  const grabberProjects = useQueuesStore((s) => s.grabberProjects);
  const conn = useConnectionStore();
  const resolvedProxy = useSettingsStore((s) => s.resolvedProxy);
  const settings = useSettingsStore((s) => s.settings);
  const dropTargetOpen = useWindowsStore((s) => s.dropTargetOpen);

  const theme = useUiStore((s) => s.theme);
  const preset = useUiStore((s) => s.preset);
  const density = useUiStore((s) => s.density);
  const accentColor = useUiStore((s) => s.accentColor);
  const reducedMotion = useUiStore((s) => s.reducedMotion);
  const showCompleteWindow = useUiStore((s) => s.showCompleteWindow);
  const startProgressMinimized = useUiStore((s) => s.startProgressMinimized);
  const setTheme = useUiStore((s) => s.setTheme);
  const setPreset = useUiStore((s) => s.setPreset);
  const setDensity = useUiStore((s) => s.setDensity);
  const setAccentColor = useUiStore((s) => s.setAccentColor);
  const setReducedMotion = useUiStore((s) => s.setReducedMotion);
  const setShowCompleteWindow = useUiStore((s) => s.setShowCompleteWindow);
  const setStartProgressMinimized = useUiStore((s) => s.setStartProgressMinimized);

  if (view === 'scheduler') {
    return (
      <div className="h-full overflow-auto bg-[var(--bg-surface)] p-6">
        <div className="max-w-3xl space-y-5">
          <div>
            <div className="flex items-center gap-2">
              <CalendarClock className="h-5 w-5 text-[var(--accent-brand)]" />
              <h1 className="text-[16px] font-semibold">{t.views.schedulerTitle}</h1>
            </div>
            <p className="mt-1 text-[12.5px] text-[var(--fg-secondary)]">
              {t.views.schedulerHint}
            </p>
          </div>

          <div className="divide-y divide-[var(--border-subtle)] rounded-[var(--radius-panel)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)]">
            {queues.length === 0 ? (
              <div className="p-4 text-[12.5px] text-[var(--fg-muted)]">
                0 {t.views.queuesCount}
              </div>
            ) : (
              queues.map((q) => (
                <div
                  key={q.queue_id}
                  className="flex items-center justify-between gap-4 px-4 py-3"
                >
                  <div className="flex items-center gap-2.5">
                    {q.queue_type === 'sync' ? (
                      <RefreshCw className="h-4 w-4 text-emerald-500" />
                    ) : (
                      <ListOrdered className="h-4 w-4 text-[var(--fg-secondary)]" />
                    )}
                    <div>
                      <div className="flex items-center gap-2 font-medium">
                        <span>{q.name}</span>
                        <Badge variant={q.queue_type === 'sync' ? 'success' : 'neutral'}>
                          {q.queue_type === 'sync'
                            ? t.nav.syncQueueBadge
                            : t.nav.downloadQueueBadge}
                        </Badge>
                      </div>
                      <div className="num text-[11.5px] text-[var(--fg-muted)]">
                        max_concurrent={q.max_concurrent} | retry={q.max_retries}x/{q.retry_interval_secs}s
                      </div>
                    </div>
                  </div>
                  <Button
                    variant={q.running ? 'secondary' : 'primary'}
                    size="xs"
                    onClick={() =>
                      sendIpcCommand({
                        type: q.running ? 'stop_queue' : 'start_queue',
                        queue_id: q.queue_id,
                      })
                    }
                  >
                    {q.running ? t.nav.stopQueue : t.nav.startQueue}
                  </Button>
                </div>
              ))
            )}
          </div>
        </div>
      </div>
    );
  }

  if (view === 'grabber') {
    return (
      <div className="h-full overflow-auto bg-[var(--bg-surface)] p-6">
        <div className="max-w-3xl space-y-5">
          <div>
            <div className="flex items-center gap-2">
              <Globe className="h-5 w-5 text-[var(--accent-brand)]" />
              <h1 className="text-[16px] font-semibold">{t.views.grabberTitle}</h1>
            </div>
            <p className="mt-1 text-[12.5px] text-[var(--fg-secondary)]">
              {t.views.grabberHint}
            </p>
          </div>
          <div className="divide-y divide-[var(--border-subtle)] rounded-[var(--radius-panel)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)]">
            {grabberProjects.length === 0 ? (
              <div className="p-4 text-[12.5px] text-[var(--fg-muted)]">
                0 {t.views.grabberProjectsCount}
              </div>
            ) : (
              grabberProjects.map((p) => (
                <div
                  key={p.config.project_id}
                  className="flex items-center justify-between px-4 py-3"
                >
                  <div>
                    <div className="font-medium">{p.config.name || p.config.start_url}</div>
                    <div className="num text-[11.5px] text-[var(--fg-muted)]">
                      {p.config.start_url} — {p.resources.length} resources
                    </div>
                  </div>
                  <Badge variant="neutral">{p.state}</Badge>
                </div>
              ))
            )}
          </div>
        </div>
      </div>
    );
  }

  const themes: Array<{ value: ThemeMode; label: string }> = [
    { value: 'system', label: t.topbar.themeSystem },
    { value: 'light', label: t.topbar.themeLight },
    { value: 'dark', label: t.topbar.themeDark },
  ];

  const presets: Array<{ value: VisualPreset; label: string }> = [
    { value: 'modern', label: t.topbar.presetModern },
    { value: 'classic', label: t.topbar.presetClassic },
    { value: 'high_contrast', label: t.topbar.presetHighContrast },
  ];

  const densities: Array<{ value: RowDensity; label: string }> = [
    { value: 'compact', label: t.views.densityCompact },
    { value: 'comfortable', label: t.views.densityComfortable },
    { value: 'spacious', label: t.views.densitySpacious },
  ];

  return (
    <div className="h-full overflow-auto bg-[var(--bg-surface)] p-6">
      <div className="max-w-2xl space-y-6">
        <div>
          <div className="flex items-center gap-2">
            <Settings className="h-5 w-5 text-[var(--accent-brand)]" />
            <h1 className="text-[16px] font-semibold">{t.views.settingsTitle}</h1>
          </div>
          <p className="mt-1 text-[12.5px] text-[var(--fg-secondary)]">
            {t.views.settingsHint}
          </p>
        </div>

        <section className="space-y-4 rounded-[var(--radius-panel)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-4">
          <h2 className="text-[13.5px] font-semibold">{t.views.appearanceCard}</h2>

          <div className="space-y-1.5">
            <div className="text-[12px] text-[var(--fg-secondary)]">{t.views.themeLabel}</div>
            <div className="flex flex-wrap gap-1.5">
              {themes.map((item) => (
                <Button
                  key={item.value}
                  variant={theme === item.value ? 'primary' : 'outline'}
                  size="sm"
                  onClick={() => setTheme(item.value)}
                >
                  {item.label}
                </Button>
              ))}
            </div>
          </div>

          <div className="space-y-1.5">
            <div className="text-[12px] text-[var(--fg-secondary)]">{t.views.presetLabel}</div>
            <div className="flex flex-wrap gap-1.5">
              {presets.map((item) => (
                <Button
                  key={item.value}
                  variant={preset === item.value ? 'primary' : 'outline'}
                  size="sm"
                  onClick={() => setPreset(item.value)}
                >
                  {item.label}
                </Button>
              ))}
            </div>
          </div>

          <div className="space-y-1.5">
            <div className="text-[12px] text-[var(--fg-secondary)]">{t.views.densityLabel}</div>
            <div className="flex flex-wrap gap-1.5">
              {densities.map((item) => (
                <Button
                  key={item.value}
                  variant={density === item.value ? 'primary' : 'outline'}
                  size="sm"
                  onClick={() => setDensity(item.value)}
                >
                  {item.label}
                </Button>
              ))}
            </div>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-4 pt-1">
            <div className="flex items-center gap-2">
              {ACCENT_SWATCHES.map((hex) => (
                <button
                  key={hex}
                  type="button"
                  aria-label={`Accent ${hex}`}
                  onClick={() => setAccentColor(hex)}
                  style={{ backgroundColor: hex }}
                  className={cn(
                    'h-5 w-5 rounded-full transition-transform cursor-pointer',
                    accentColor.toLowerCase() === hex
                      ? 'ring-2 ring-[var(--fg-primary)] ring-offset-2 ring-offset-[var(--bg-canvas)]'
                      : 'opacity-80 hover:opacity-100',
                  )}
                />
              ))}
            </div>

            <label className="flex items-center gap-2 text-[12.5px] text-[var(--fg-primary)] cursor-pointer">
              <input
                type="checkbox"
                checked={reducedMotion}
                onChange={(e) => setReducedMotion(e.target.checked)}
                className="h-3.5 w-3.5 rounded accent-[var(--accent-brand)]"
              />
              <span>{t.views.reducedMotionLabel}</span>
            </label>
          </div>
        </section>

        <section className="space-y-3 rounded-[var(--radius-panel)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-4 text-[12.5px]">
          <h2 className="text-[13.5px] font-semibold">{t.windows.windowsPrefsCard}</h2>
          <label className="flex items-center justify-between gap-3 cursor-pointer">
            <span>{t.windows.dropTargetToggleLabel}</span>
            <input
              type="checkbox"
              checked={dropTargetOpen}
              onChange={() => {
                void toggleDropTargetHost().then((nextOpen) => {
                  if (settings) {
                    sendIpcCommand({
                      type: 'update_settings',
                      settings: { ...settings, drop_target_enabled: nextOpen },
                    });
                  }
                });
              }}
              className="h-3.5 w-3.5 rounded accent-[var(--accent-brand)]"
            />
          </label>
          <label className="flex items-center justify-between gap-3 cursor-pointer">
            <span>{t.windows.showCompleteWindowLabel}</span>
            <input
              type="checkbox"
              checked={showCompleteWindow}
              onChange={(e) => setShowCompleteWindow(e.target.checked)}
              className="h-3.5 w-3.5 rounded accent-[var(--accent-brand)]"
            />
          </label>
          <label className="flex items-center justify-between gap-3 cursor-pointer">
            <span>{t.windows.startMinimized}</span>
            <input
              type="checkbox"
              checked={startProgressMinimized}
              onChange={(e) => setStartProgressMinimized(e.target.checked)}
              className="h-3.5 w-3.5 rounded accent-[var(--accent-brand)]"
            />
          </label>
          {settings && (
            <label className="flex items-center justify-between gap-3 cursor-pointer">
              <span>{t.windows.clipboardMonitorLabel}</span>
              <input
                type="checkbox"
                checked={settings.clipboard_monitor_enabled}
                onChange={(e) =>
                  sendIpcCommand({
                    type: 'update_settings',
                    settings: {
                      ...settings,
                      clipboard_monitor_enabled: e.target.checked,
                    },
                  })
                }
                className="h-3.5 w-3.5 rounded accent-[var(--accent-brand)]"
              />
            </label>
          )}
        </section>

        <section className="space-y-2 rounded-[var(--radius-panel)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-4 text-[12.5px]">
          <h2 className="text-[13.5px] font-semibold">{t.views.daemonInfoCard}</h2>
          <div className="flex justify-between text-[var(--fg-secondary)]">
            <span>WebSocket</span>
            <span className="num text-[var(--fg-primary)]">{conn.wsUrl || '—'}</span>
          </div>
          <div className="flex justify-between text-[var(--fg-secondary)]">
            <span>{t.views.proxyLabel}</span>
            <span className="num text-[var(--fg-primary)]">{resolvedProxy || '—'}</span>
          </div>
        </section>
      </div>
    </div>
  );
}
