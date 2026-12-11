import { TooltipProvider } from '@/components/ui/tooltip';
import { CompleteWindow } from './CompleteWindow';
import { DropTargetWindow } from './DropTargetWindow';
import { OfferWindow } from './OfferWindow';
import { ProgressWindow } from './ProgressWindow';
import type { WindowRoute } from './router';

export interface ChildShellProps {
  route: Exclude<WindowRoute, { kind: 'main' }>;
}

/** Full-viewport host rendered when a Tauri native child window opens via `?window=...`. */
export function ChildShell({ route }: ChildShellProps) {
  return (
    <TooltipProvider delayDuration={300}>
      <div className="h-screen w-screen overflow-hidden bg-[var(--bg-canvas)] text-[var(--fg-primary)]">
        {route.kind === 'offer' && (
          <OfferWindow offerId={route.offerId || undefined} standalone />
        )}
        {route.kind === 'drop' && <DropTargetWindow standalone />}
        {route.kind === 'progress' && (
          <ProgressWindow taskId={route.taskId} standalone />
        )}
        {route.kind === 'complete' && (
          <CompleteWindow taskId={route.taskId} standalone />
        )}
      </div>
    </TooltipProvider>
  );
}
