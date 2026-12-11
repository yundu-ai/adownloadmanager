import { create } from 'zustand';
import type {
  DownloadOfferDto,
  DuplicateUrlPrompt,
  GrabberProjectStatusDto,
  QueueCompletionAction,
  QueueDto,
  QuotaStatusSnapshot,
} from '@/ipc/types';

export interface PowerCountdownState {
  countdown_id: string;
  source: string;
  action: QueueCompletionAction;
  remaining_secs: number;
}

export interface SyncQueueEventEntry {
  queue_id: string;
  task_id: string;
  outcome: string;
  message: string;
  received_at: number;
}

export interface QueuesState {
  queues: QueueDto[];
  quota: QuotaStatusSnapshot;
  powerCountdown: PowerCountdownState | null;
  syncEvents: SyncQueueEventEntry[];
  grabberProjects: GrabberProjectStatusDto[];
  pendingOffers: DownloadOfferDto[];
  duplicatePrompts: DuplicateUrlPrompt[];
  setQueues: (queues: QueueDto[]) => void;
  setQuota: (quota: QuotaStatusSnapshot) => void;
  setPowerCountdown: (countdown: PowerCountdownState | null) => void;
  cancelPowerCountdown: (countdownId: string) => void;
  addSyncEvent: (entry: Omit<SyncQueueEventEntry, 'received_at'>) => void;
  setGrabberProjects: (projects: GrabberProjectStatusDto[]) => void;
  upsertGrabberProject: (project: GrabberProjectStatusDto) => void;
  setPendingOffers: (offers: DownloadOfferDto[]) => void;
  upsertPendingOffer: (offer: DownloadOfferDto) => void;
  removePendingOffer: (offerId: string) => void;
  addDuplicatePrompt: (prompt: DuplicateUrlPrompt) => void;
  removeDuplicatePrompt: (pendingId: string) => void;
  reset: () => void;
}

const defaultQuota: QuotaStatusSnapshot = {
  enabled: false,
  used_bytes: 0,
  limit_bytes: 0,
  remaining_bytes: 0,
  window_secs: 3600,
  reset_in_secs: 0,
  quota_paused_task_ids: [],
};

const initialState = {
  queues: [] as QueueDto[],
  quota: defaultQuota,
  powerCountdown: null as PowerCountdownState | null,
  syncEvents: [] as SyncQueueEventEntry[],
  grabberProjects: [] as GrabberProjectStatusDto[],
  pendingOffers: [] as DownloadOfferDto[],
  duplicatePrompts: [] as DuplicateUrlPrompt[],
};

export const useQueuesStore = create<QueuesState>((set) => ({
  ...initialState,
  setQueues: (queues) => set({ queues }),
  setQuota: (quota) => set({ quota }),
  setPowerCountdown: (powerCountdown) => set({ powerCountdown }),
  cancelPowerCountdown: (countdownId) =>
    set((prev) =>
      prev.powerCountdown?.countdown_id === countdownId
        ? { powerCountdown: null }
        : prev,
    ),
  addSyncEvent: (entry) =>
    set((prev) => ({
      syncEvents: [
        { ...entry, received_at: Date.now() },
        ...prev.syncEvents,
      ].slice(0, 50),
    })),
  setGrabberProjects: (grabberProjects) => set({ grabberProjects }),
  upsertGrabberProject: (project) =>
    set((prev) => {
      const idx = prev.grabberProjects.findIndex(
        (p) => p.config.project_id === project.config.project_id,
      );
      if (idx >= 0) {
        const next = [...prev.grabberProjects];
        next[idx] = project;
        return { grabberProjects: next };
      }
      return {
        grabberProjects: [...prev.grabberProjects, project].sort((a, b) =>
          a.config.name.localeCompare(b.config.name),
        ),
      };
    }),
  setPendingOffers: (pendingOffers) => set({ pendingOffers }),
  upsertPendingOffer: (offer) =>
    set((prev) => {
      const idx = prev.pendingOffers.findIndex((o) => o.offer_id === offer.offer_id);
      if (idx >= 0) {
        const next = [...prev.pendingOffers];
        next[idx] = offer;
        return { pendingOffers: next };
      }
      return { pendingOffers: [...prev.pendingOffers, offer] };
    }),
  removePendingOffer: (offerId) =>
    set((prev) => ({
      pendingOffers: prev.pendingOffers.filter((o) => o.offer_id !== offerId),
    })),
  addDuplicatePrompt: (prompt) =>
    set((prev) => ({
      duplicatePrompts: [
        ...prev.duplicatePrompts.filter((p) => p.pending_id !== prompt.pending_id),
        prompt,
      ],
    })),
  removeDuplicatePrompt: (pendingId) =>
    set((prev) => ({
      duplicatePrompts: prev.duplicatePrompts.filter((p) => p.pending_id !== pendingId),
    })),
  reset: () => set(initialState),
}));
