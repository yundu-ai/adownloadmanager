import { useEffect, useMemo, useRef } from 'react';
import { useGSAP } from '@gsap/react';
import gsap from 'gsap';
import { X } from 'lucide-react';
import { DialogHost } from '@/components/dialogs/DialogHost';
import { GrabberWorkbench } from '@/components/grabber/Workbench';
import { InspectorDrawer } from '@/components/inspector/Drawer';
import { PowerCountdownModal } from '@/components/scheduler/PowerCountdownModal';
import { SchedulerWorkbench } from '@/components/scheduler/Workbench';
import { Sidebar } from '@/components/shell/Sidebar';
import { TopBar } from '@/components/shell/TopBar';
import { ViewPlaceholder } from '@/components/shell/ViewPlaceholder';
import { TaskTable } from '@/components/tasks/Table';
import { TooltipProvider } from '@/components/ui/tooltip';
import { getSharedWsClient, sendIpcCommand } from '@/ipc/dispatch';
import { useClipboardMonitor } from '@/lib/clipboardMonitor';
import { listenTrayAction } from '@/lib/tauriBridge';
import { cn } from '@/lib/utils';
import { useDialogsStore } from '@/stores/dialogs';
import { useSettingsStore } from '@/stores/settings';
import {
  applyUiPreferencesToDom,
  shouldReduceMotion,
  useUiStore,
} from '@/stores/ui';
import { toggleDropTargetHost } from '@/stores/windows';
import { ChildShell } from '@/windows/ChildShell';
import { WindowOverlays } from '@/windows/Overlays';
import { getCurrentWindowRoute, type WindowRoute } from '@/windows/router';

gsap.registerPlugin(useGSAP);

export interface AppProps {
  autoConnect?: boolean;
  windowRoute?: WindowRoute;
}

export function App({ autoConnect = true, windowRoute }: AppProps) {
  const mainRef = useRef<HTMLDivElement>(null);
  const route = useMemo(
    () => windowRoute ?? getCurrentWindowRoute(),
    [windowRoute],
  );
  const isMain = route.kind === 'main';

  const activeView = useUiStore((s) => s.activeView);
  const reducedMotion = useUiStore((s) => s.reducedMotion);
  const actionBanner = useUiStore((s) => s.actionBanner);
  const actionBannerTone = useUiStore((s) => s.actionBannerTone);
  const setActionBanner = useUiStore((s) => s.setActionBanner);

  // Sync persisted theme/preset/density/language to DOM & react to OS theme changes.
  useEffect(() => {
    applyUiPreferencesToDom(useUiStore.getState());
    if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
      return;
    }
    const mq = window.matchMedia('(prefers-color-scheme: dark)');
    const onSchemeChange = () => {
      if (useUiStore.getState().theme === 'system') {
        applyUiPreferencesToDom(useUiStore.getState());
      }
    };
    mq.addEventListener?.('change', onSchemeChange);
    return () => mq.removeEventListener?.('change', onSchemeChange);
  }, []);

  // Connect to adm-daemon over authenticated local WebSocket.
  useEffect(() => {
    if (!autoConnect) return;
    const client = getSharedWsClient();
    void client.connect();
    return () => {
      client.disconnect();
    };
  }, [autoConnect]);

  // Run background system clipboard URL monitor only in the main window.
  useClipboardMonitor(isMain);

  // Listen for native Tauri system tray events and forward actions to adm-daemon.
  useEffect(() => {
    if (!isMain) return;
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void listenTrayAction((action) => {
      const settings = useSettingsStore.getState().settings;
      switch (action) {
        case 'new_download':
          useUiStore.getState().setActiveView('tasks');
          useDialogsStore.getState().openAddDownload();
          break;
        case 'toggle_speed_limiter':
          sendIpcCommand({
            type: 'set_global_speed_limiter',
            enabled: !(settings?.speed_limiter_enabled ?? false),
            limit_kbps:
              settings && settings.global_speed_limit_kbps > 0
                ? settings.global_speed_limit_kbps
                : 2048,
          });
          break;
        case 'toggle_clipboard':
          if (settings) {
            sendIpcCommand({
              type: 'update_settings',
              settings: {
                ...settings,
                clipboard_monitor_enabled: !settings.clipboard_monitor_enabled,
              },
            });
          }
          break;
        case 'toggle_drop_target':
          void toggleDropTargetHost();
          break;
        case 'stop_all':
          sendIpcCommand({ type: 'pause_all_tasks' });
          break;
      }
    }).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [isMain]);

  // Deliberate, restrained view transition respecting reduced-motion preference.
  useGSAP(
    () => {
      if (!isMain || !mainRef.current || shouldReduceMotion(reducedMotion)) return;
      gsap.fromTo(
        mainRef.current,
        { opacity: 0.72, y: 4 },
        { opacity: 1, y: 0, duration: 0.16, ease: 'power1.out', clearProps: 'transform,opacity' },
      );
    },
    { scope: mainRef, dependencies: [isMain, activeView, reducedMotion] },
  );

  if (route.kind !== 'main') {
    return <ChildShell route={route} />;
  }

  return (
    <TooltipProvider delayDuration={300}>
      <div className="flex h-screen w-screen overflow-hidden bg-[var(--bg-canvas)] text-[var(--fg-primary)]">
        <Sidebar />
        <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
          <TopBar />
          {actionBanner && (
            <div
              role={actionBannerTone === 'warning' ? 'alert' : 'status'}
              data-testid="action-banner"
              className={cn(
                'flex items-center justify-between border-b border-[var(--border-subtle)] px-4 py-1.5 text-[12px]',
                actionBannerTone === 'warning'
                  ? 'bg-amber-500/12 text-[var(--status-warning)]'
                  : actionBannerTone === 'success'
                    ? 'bg-emerald-500/12 text-[var(--status-success)]'
                    : 'bg-[var(--accent-soft)] text-[var(--accent-brand)]',
              )}
            >
              <span>{actionBanner}</span>
              <button
                type="button"
                aria-label="Dismiss"
                onClick={() => setActionBanner(null)}
                className="flex h-5 w-5 items-center justify-center rounded hover:bg-[var(--bg-surface)] cursor-pointer"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            </div>
          )}
          <main ref={mainRef} className="min-h-0 flex-1 overflow-hidden">
            {activeView === 'tasks' ? (
              <div className="flex h-full min-h-0 min-w-0 overflow-hidden">
                <TaskTable />
                <InspectorDrawer />
              </div>
            ) : activeView === 'scheduler' ? (
              <SchedulerWorkbench />
            ) : activeView === 'grabber' ? (
              <GrabberWorkbench />
            ) : (
              <ViewPlaceholder view={activeView} />
            )}
          </main>
        </div>
      </div>
      <DialogHost />
      <PowerCountdownModal />
      <WindowOverlays />
    </TooltipProvider>
  );
}
export default App;
