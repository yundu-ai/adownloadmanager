import { create } from 'zustand';
import type { AppSettings, HealthDiagnosticsDto } from '@/ipc/types';

export interface SettingsState {
  settings: AppSettings | null;
  resolvedProxy: string;
  diagnostics: HealthDiagnosticsDto | null;
  setSettingsSnapshot: (settings: AppSettings, resolvedProxy: string) => void;
  setDiagnostics: (diagnostics: HealthDiagnosticsDto) => void;
  reset: () => void;
}

const initialState = {
  settings: null as AppSettings | null,
  resolvedProxy: '',
  diagnostics: null as HealthDiagnosticsDto | null,
};

export const useSettingsStore = create<SettingsState>((set) => ({
  ...initialState,
  setSettingsSnapshot: (settings, resolvedProxy) =>
    set({ settings, resolvedProxy }),
  setDiagnostics: (diagnostics) => set({ diagnostics }),
  reset: () => set(initialState),
}));
