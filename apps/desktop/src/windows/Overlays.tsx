import { isTauriRuntime } from '@/lib/tauriBridge';
import { useQueuesStore } from '@/stores/queues';
import { useWindowsStore } from '@/stores/windows';
import { CompleteWindow } from './CompleteWindow';
import { DropTargetWindow } from './DropTargetWindow';
import { OfferWindow } from './OfferWindow';
import { ProgressWindow } from './ProgressWindow';

/**
 * In plain browser mode (outside Tauri native multi-window runtime), render the
 * 4 independent windows as crisp floating overlays so every flow works end-to-end.
 */
export function WindowOverlays() {
  const pendingOffers = useQueuesStore((s) => s.pendingOffers);
  const dropTargetOpen = useWindowsStore((s) => s.dropTargetOpen);
  const closeDropTarget = useWindowsStore((s) => s.closeDropTarget);
  const openProgressIds = useWindowsStore((s) => s.openProgressIds);
  const minimizedProgressIds = useWindowsStore((s) => s.minimizedProgressIds);
  const setProgressMinimized = useWindowsStore((s) => s.setProgressMinimized);
  const closeProgress = useWindowsStore((s) => s.closeProgress);
  const openCompleteIds = useWindowsStore((s) => s.openCompleteIds);
  const closeComplete = useWindowsStore((s) => s.closeComplete);
  const dismissedOfferIds = useWindowsStore((s) => s.dismissedOfferIds);
  const dismissOfferOverlay = useWindowsStore((s) => s.dismissOfferOverlay);

  if (isTauriRuntime()) {
    return null;
  }

  const visibleOffers = pendingOffers.filter(
    (o) => !dismissedOfferIds.includes(o.offer_id),
  );
  const activeOffer = visibleOffers[0] ?? null;

  const expandedProgressIds = openProgressIds.filter((id) => !minimizedProgressIds[id]);
  const minimizedIds = openProgressIds.filter((id) => Boolean(minimizedProgressIds[id]));

  return (
    <>
      {/* Window 1: Floating Download Offer modal stack */}
      {activeOffer && (
        <div
          data-testid="offer-overlay-backdrop"
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/45 p-4 backdrop-blur-[1px]"
        >
          <div className="max-h-[88vh] w-full max-w-xl overflow-hidden rounded-[var(--radius-panel)] border border-[var(--border-strong)] bg-[var(--bg-surface)] shadow-2xl">
            <OfferWindow
              offerId={activeOffer.offer_id}
              onClose={() => dismissOfferOverlay(activeOffer.offer_id)}
            />
          </div>
        </div>
      )}

      {/* Window 2: Floating Always-On-Top Drop Target */}
      {dropTargetOpen && (
        <div className="fixed right-5 bottom-5 z-40">
          <DropTargetWindow onClose={closeDropTarget} />
        </div>
      )}

      {/* Window 3: Floating Independent Task Progress windows */}
      {expandedProgressIds.map((taskId, idx) => (
        <div
          key={taskId}
          style={{
            right: `${24 + idx * 24}px`,
            top: `${64 + idx * 24}px`,
          }}
          className="fixed z-40 max-h-[80vh] w-[540px] max-w-[92vw] overflow-hidden rounded-[var(--radius-panel)] border border-[var(--border-strong)] bg-[var(--bg-surface)] shadow-2xl"
        >
          <ProgressWindow
            taskId={taskId}
            minimized={false}
            onToggleMinimize={() => setProgressMinimized(taskId, true)}
            onClose={() => closeProgress(taskId)}
          />
        </div>
      ))}

      {/* Minimized Progress Pills */}
      {minimizedIds.length > 0 && (
        <div className="fixed bottom-4 left-4 z-40 flex flex-wrap gap-2">
          {minimizedIds.map((taskId) => (
            <ProgressWindow
              key={taskId}
              taskId={taskId}
              minimized
              onToggleMinimize={() => setProgressMinimized(taskId, false)}
              onClose={() => closeProgress(taskId)}
            />
          ))}
        </div>
      )}

      {/* Window 4: Floating Download Complete windows */}
      {openCompleteIds.map((taskId, idx) => (
        <div
          key={taskId}
          style={{
            right: `${24 + idx * 20}px`,
            bottom: `${dropTargetOpen ? 184 : 24 + idx * 20}px`,
          }}
          className="fixed z-45 w-[470px] max-w-[92vw] overflow-hidden rounded-[var(--radius-panel)] border border-[var(--border-strong)] bg-[var(--bg-surface)] shadow-2xl"
        >
          <CompleteWindow
            taskId={taskId}
            onClose={() => closeComplete(taskId)}
          />
        </div>
      ))}
    </>
  );
}
