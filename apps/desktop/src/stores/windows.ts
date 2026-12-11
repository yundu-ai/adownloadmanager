import { create } from 'zustand';
import {
  closeChildWindow,
  isTauriRuntime,
  openChildWindow,
  toggleDropTargetWindow,
} from '@/lib/tauriBridge';

export interface WindowsOverlayState {
  dropTargetOpen: boolean;
  openProgressIds: string[];
  minimizedProgressIds: Record<string, boolean>;
  openCompleteIds: string[];
  dismissedOfferIds: string[];
  autoOpenedProgressIds: Record<string, boolean>;
  openDropTarget: () => void;
  closeDropTarget: () => void;
  toggleDropTarget: () => void;
  openProgress: (taskId: string, options?: { minimized?: boolean }) => void;
  closeProgress: (taskId: string) => void;
  setProgressMinimized: (taskId: string, minimized: boolean) => void;
  openComplete: (taskId: string) => void;
  closeComplete: (taskId: string) => void;
  dismissOfferOverlay: (offerId: string) => void;
  undismissOfferOverlay: (offerId: string) => void;
  markAutoOpenedProgress: (taskId: string) => boolean;
  reset: () => void;
}

const initialState = {
  dropTargetOpen: false,
  openProgressIds: [] as string[],
  minimizedProgressIds: {} as Record<string, boolean>,
  openCompleteIds: [] as string[],
  dismissedOfferIds: [] as string[],
  autoOpenedProgressIds: {} as Record<string, boolean>,
};

export const useWindowsStore = create<WindowsOverlayState>((set, get) => ({
  ...initialState,
  openDropTarget: () => set({ dropTargetOpen: true }),
  closeDropTarget: () => set({ dropTargetOpen: false }),
  toggleDropTarget: () => set((s) => ({ dropTargetOpen: !s.dropTargetOpen })),
  openProgress: (taskId, options) => {
    if (!taskId) return;
    set((prev) => {
      const exists = prev.openProgressIds.includes(taskId);
      const nextIds = exists ? prev.openProgressIds : [...prev.openProgressIds, taskId];
      const nextMin = { ...prev.minimizedProgressIds };
      if (options?.minimized !== undefined) {
        nextMin[taskId] = options.minimized;
      } else if (!exists) {
        nextMin[taskId] = false;
      } else {
        nextMin[taskId] = false;
      }
      return { openProgressIds: nextIds, minimizedProgressIds: nextMin };
    });
  },
  closeProgress: (taskId) =>
    set((prev) => {
      const nextMin = { ...prev.minimizedProgressIds };
      delete nextMin[taskId];
      return {
        openProgressIds: prev.openProgressIds.filter((id) => id !== taskId),
        minimizedProgressIds: nextMin,
      };
    }),
  setProgressMinimized: (taskId, minimized) =>
    set((prev) => ({
      minimizedProgressIds: { ...prev.minimizedProgressIds, [taskId]: minimized },
    })),
  openComplete: (taskId) => {
    if (!taskId) return;
    set((prev) => ({
      openCompleteIds: prev.openCompleteIds.includes(taskId)
        ? prev.openCompleteIds
        : [...prev.openCompleteIds, taskId],
    }));
  },
  closeComplete: (taskId) =>
    set((prev) => ({
      openCompleteIds: prev.openCompleteIds.filter((id) => id !== taskId),
    })),
  dismissOfferOverlay: (offerId) =>
    set((prev) => ({
      dismissedOfferIds: prev.dismissedOfferIds.includes(offerId)
        ? prev.dismissedOfferIds
        : [...prev.dismissedOfferIds, offerId],
    })),
  undismissOfferOverlay: (offerId) =>
    set((prev) => ({
      dismissedOfferIds: prev.dismissedOfferIds.filter((id) => id !== offerId),
    })),
  markAutoOpenedProgress: (taskId) => {
    if (get().autoOpenedProgressIds[taskId]) return false;
    set((prev) => ({
      autoOpenedProgressIds: { ...prev.autoOpenedProgressIds, [taskId]: true },
    }));
    return true;
  },
  reset: () => set(initialState),
}));

export async function launchOfferWindow(offerId: string): Promise<void> {
  useWindowsStore.getState().undismissOfferOverlay(offerId);
  if (isTauriRuntime()) {
    await openChildWindow('offer', offerId);
  }
}

export async function launchDropTargetWindow(): Promise<void> {
  useWindowsStore.getState().openDropTarget();
  if (isTauriRuntime()) {
    await openChildWindow('drop');
  }
}

export async function closeDropTargetHost(): Promise<void> {
  useWindowsStore.getState().closeDropTarget();
  if (isTauriRuntime()) {
    await closeChildWindow('drop-target');
  }
}

export async function toggleDropTargetHost(): Promise<boolean> {
  if (isTauriRuntime()) {
    const next = await toggleDropTargetWindow();
    const isOpen = Boolean(next);
    if (isOpen) {
      useWindowsStore.getState().openDropTarget();
    } else {
      useWindowsStore.getState().closeDropTarget();
    }
    return isOpen;
  }
  useWindowsStore.getState().toggleDropTarget();
  return useWindowsStore.getState().dropTargetOpen;
}

export async function launchProgressWindow(
  taskId: string,
  options?: { minimized?: boolean },
): Promise<void> {
  if (!taskId) return;
  if (isTauriRuntime()) {
    await openChildWindow('progress', taskId, options);
  } else {
    useWindowsStore.getState().openProgress(taskId, options);
  }
}

export async function launchCompleteWindow(taskId: string): Promise<void> {
  if (!taskId) return;
  if (isTauriRuntime()) {
    await openChildWindow('complete', taskId);
  } else {
    useWindowsStore.getState().openComplete(taskId);
  }
}
