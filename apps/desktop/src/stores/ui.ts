import { create } from 'zustand';
import type { AppSettings, RowDensity, ThemeMode, VisualPreset } from '@/ipc/types';
import {
  clampColumnWidth,
  createDefaultTableColumns,
  createDefaultToolbarButtons,
  MAX_URL_HISTORY,
  moveById,
  normalizeTableColumns,
  normalizeToolbarButtons,
  normalizeUrlHistory,
  reorderById,
  type TaskColumnConfig,
  type TaskColumnId,
  type ToolbarButtonConfig,
  type ToolbarButtonId,
} from './tablePrefs';

export type ActiveView = 'tasks' | 'scheduler' | 'grabber' | 'settings';
export type SchedulerTab = 'schedule' | 'files' | 'quota';
export type ActionBannerTone = 'info' | 'warning' | 'success';
export type LanguageCode = 'zh-CN' | 'en';

export const UI_STORAGE_KEY = 'adm.desktop.ui.v1';

export interface PersistedUiPreferences {
  sidebarCollapsed: boolean;
  theme: ThemeMode;
  preset: VisualPreset;
  accentColor: string;
  density: RowDensity;
  fontFamily: string;
  fontSize: number;
  reducedMotion: boolean;
  language: LanguageCode;
  showCompleteWindow: boolean;
  startProgressMinimized: boolean;
  tableColumns: TaskColumnConfig[];
  toolbarButtons: ToolbarButtonConfig[];
  urlHistory: string[];
}

export interface UiState extends PersistedUiPreferences {
  activeView: ActiveView;
  schedulerTab: SchedulerTab;
  selectedSchedulerQueueId: string | null;
  actionBanner: string | null;
  actionBannerTone: ActionBannerTone;
  setSidebarCollapsed: (collapsed: boolean) => void;
  toggleSidebar: () => void;
  setActiveView: (view: ActiveView) => void;
  setSchedulerTab: (tab: SchedulerTab) => void;
  setSelectedSchedulerQueueId: (queueId: string | null) => void;
  openQuotaPanel: () => void;
  setTheme: (theme: ThemeMode) => void;
  cycleTheme: () => void;
  setPreset: (preset: VisualPreset) => void;
  setAccentColor: (color: string) => void;
  setDensity: (density: RowDensity) => void;
  setReducedMotion: (reduced: boolean) => void;
  setLanguage: (lang: LanguageCode) => void;
  toggleLanguage: () => void;
  setShowCompleteWindow: (enabled: boolean) => void;
  setStartProgressMinimized: (enabled: boolean) => void;
  setActionBanner: (msg: string | null, tone?: ActionBannerTone) => void;
  toggleColumnVisibility: (id: TaskColumnId) => void;
  setColumnWidth: (id: TaskColumnId, width: number) => void;
  reorderColumns: (fromId: TaskColumnId, toId: TaskColumnId) => void;
  moveColumn: (id: TaskColumnId, delta: -1 | 1) => void;
  resetColumns: () => void;
  toggleToolbarButton: (id: ToolbarButtonId) => void;
  reorderToolbarButtons: (fromId: ToolbarButtonId, toId: ToolbarButtonId) => void;
  moveToolbarButton: (id: ToolbarButtonId, delta: -1 | 1) => void;
  resetToolbarButtons: () => void;
  addUrlHistory: (url: string) => void;
  clearUrlHistory: () => void;
  syncFromSettings: (settings: AppSettings) => void;
  reset: () => void;
}

function createDefaultUiPrefs(): PersistedUiPreferences {
  return {
    sidebarCollapsed: false,
    theme: 'system',
    preset: 'modern',
    accentColor: '#2563eb',
    density: 'comfortable',
    fontFamily: '',
    fontSize: 13,
    reducedMotion: false,
    language: 'zh-CN',
    showCompleteWindow: true,
    startProgressMinimized: false,
    tableColumns: createDefaultTableColumns(),
    toolbarButtons: createDefaultToolbarButtons(),
    urlHistory: [],
  };
}

function normalizeTheme(raw: string | undefined): ThemeMode {
  return raw === 'light' || raw === 'dark' || raw === 'system' ? raw : 'system';
}

function normalizePreset(raw: string | undefined): VisualPreset {
  return raw === 'modern' || raw === 'classic' || raw === 'high_contrast'
    ? raw
    : 'modern';
}

function normalizeDensity(raw: string | undefined): RowDensity {
  return raw === 'comfortable' || raw === 'compact' || raw === 'spacious'
    ? raw
    : 'comfortable';
}

function normalizeLanguage(raw: string | undefined): LanguageCode {
  if (!raw) return 'zh-CN';
  return raw.toLowerCase().startsWith('en') ? 'en' : 'zh-CN';
}

export function loadPersistedUi(): PersistedUiPreferences {
  const defaults = createDefaultUiPrefs();
  if (typeof window === 'undefined' || !window.localStorage) {
    return defaults;
  }
  try {
    const raw = window.localStorage.getItem(UI_STORAGE_KEY);
    if (!raw) return defaults;
    const parsed = JSON.parse(raw) as Partial<PersistedUiPreferences>;
    return {
      sidebarCollapsed: Boolean(parsed.sidebarCollapsed),
      theme: normalizeTheme(parsed.theme),
      preset: normalizePreset(parsed.preset),
      accentColor:
        typeof parsed.accentColor === 'string' && /^#[0-9a-fA-F]{6}$/.test(parsed.accentColor)
          ? parsed.accentColor
          : defaults.accentColor,
      density: normalizeDensity(parsed.density),
      fontFamily: typeof parsed.fontFamily === 'string' ? parsed.fontFamily : '',
      fontSize:
        typeof parsed.fontSize === 'number' && parsed.fontSize >= 11 && parsed.fontSize <= 18
          ? parsed.fontSize
          : defaults.fontSize,
      reducedMotion: Boolean(parsed.reducedMotion),
      language: normalizeLanguage(parsed.language),
      showCompleteWindow:
        typeof parsed.showCompleteWindow === 'boolean'
          ? parsed.showCompleteWindow
          : defaults.showCompleteWindow,
      startProgressMinimized: Boolean(parsed.startProgressMinimized),
      tableColumns: normalizeTableColumns(parsed.tableColumns),
      toolbarButtons: normalizeToolbarButtons(parsed.toolbarButtons),
      urlHistory: normalizeUrlHistory(parsed.urlHistory),
    };
  } catch {
    return defaults;
  }
}

function savePersistedUi(prefs: PersistedUiPreferences): void {
  if (typeof window === 'undefined' || !window.localStorage) return;
  try {
    window.localStorage.setItem(UI_STORAGE_KEY, JSON.stringify(prefs));
  } catch {
    // Ignore storage quota / private mode failures.
  }
}

export function prefersSystemDark(): boolean {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
    return false;
  }
  return window.matchMedia('(prefers-color-scheme: dark)').matches;
}

export function prefersSystemReducedMotion(): boolean {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
    return false;
  }
  return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
}

export function resolveEffectiveTheme(theme: ThemeMode): 'light' | 'dark' {
  if (theme === 'system') {
    return prefersSystemDark() ? 'dark' : 'light';
  }
  return theme;
}

export function shouldReduceMotion(storeReducedMotion: boolean): boolean {
  return storeReducedMotion || prefersSystemReducedMotion();
}

export function applyUiPreferencesToDom(prefs: PersistedUiPreferences): void {
  if (typeof document === 'undefined') return;
  const root = document.documentElement;
  const resolved = resolveEffectiveTheme(prefs.theme);
  root.classList.toggle('dark', resolved === 'dark');
  root.dataset.theme = resolved;
  root.dataset.themeMode = prefs.theme;
  root.dataset.preset = prefs.preset;
  root.dataset.density = prefs.density;
  root.dataset.reducedMotion = String(shouldReduceMotion(prefs.reducedMotion));
  root.lang = prefs.language;
  root.style.setProperty('--accent-brand', prefs.accentColor);
  root.style.setProperty('--font-ui-size', `${prefs.fontSize}px`);
  if (prefs.fontFamily.trim()) {
    root.style.setProperty('--font-ui-custom', prefs.fontFamily.trim());
  } else {
    root.style.removeProperty('--font-ui-custom');
  }
}

function extractPersisted(state: UiState): PersistedUiPreferences {
  return {
    sidebarCollapsed: state.sidebarCollapsed,
    theme: state.theme,
    preset: state.preset,
    accentColor: state.accentColor,
    density: state.density,
    fontFamily: state.fontFamily,
    fontSize: state.fontSize,
    reducedMotion: state.reducedMotion,
    language: state.language,
    showCompleteWindow: state.showCompleteWindow,
    startProgressMinimized: state.startProgressMinimized,
    tableColumns: state.tableColumns,
    toolbarButtons: state.toolbarButtons,
    urlHistory: state.urlHistory,
  };
}

export const useUiStore = create<UiState>((set, get) => {
  const updatePersisted = (patch: Partial<PersistedUiPreferences>) => {
    set(patch);
    const next = extractPersisted(get());
    savePersistedUi(next);
    applyUiPreferencesToDom(next);
  };

  return {
    ...loadPersistedUi(),
    activeView: 'tasks',
    schedulerTab: 'schedule',
    selectedSchedulerQueueId: null,
    actionBanner: null,
    actionBannerTone: 'info',
    setSidebarCollapsed: (sidebarCollapsed) => updatePersisted({ sidebarCollapsed }),
    toggleSidebar: () => updatePersisted({ sidebarCollapsed: !get().sidebarCollapsed }),
    setActiveView: (activeView) => set({ activeView }),
    setSchedulerTab: (schedulerTab) => set({ schedulerTab }),
    setSelectedSchedulerQueueId: (selectedSchedulerQueueId) => set({ selectedSchedulerQueueId }),
    openQuotaPanel: () => set({ activeView: 'scheduler', schedulerTab: 'quota' }),
    setTheme: (theme) => updatePersisted({ theme }),
    cycleTheme: () => {
      const order: ThemeMode[] = ['system', 'light', 'dark'];
      const idx = order.indexOf(get().theme);
      updatePersisted({ theme: order[(idx + 1) % order.length] });
    },
    setPreset: (preset) => updatePersisted({ preset }),
    setAccentColor: (accentColor) => updatePersisted({ accentColor }),
    setDensity: (density) => updatePersisted({ density }),
    setReducedMotion: (reducedMotion) => updatePersisted({ reducedMotion }),
    setLanguage: (language) => updatePersisted({ language }),
    toggleLanguage: () =>
      updatePersisted({ language: get().language === 'zh-CN' ? 'en' : 'zh-CN' }),
    setShowCompleteWindow: (showCompleteWindow) =>
      updatePersisted({ showCompleteWindow }),
    setStartProgressMinimized: (startProgressMinimized) =>
      updatePersisted({ startProgressMinimized }),
    setActionBanner: (actionBanner, tone = 'info') =>
      set({ actionBanner, actionBannerTone: actionBanner ? tone : 'info' }),
    toggleColumnVisibility: (id) => {
      const cols = get().tableColumns;
      const visibleCount = cols.filter((c) => c.visible).length;
      const target = cols.find((c) => c.id === id);
      if (!target) return;
      if (target.visible && visibleCount <= 1) return;
      updatePersisted({
        tableColumns: cols.map((c) => (c.id === id ? { ...c, visible: !c.visible } : c)),
      });
    },
    setColumnWidth: (id, width) => {
      const clamped = clampColumnWidth(id, width);
      updatePersisted({
        tableColumns: get().tableColumns.map((c) =>
          c.id === id ? { ...c, width: clamped } : c,
        ),
      });
    },
    reorderColumns: (fromId, toId) => {
      updatePersisted({
        tableColumns: reorderById(get().tableColumns, fromId, toId),
      });
    },
    moveColumn: (id, delta) => {
      updatePersisted({
        tableColumns: moveById(get().tableColumns, id, delta),
      });
    },
    resetColumns: () => updatePersisted({ tableColumns: createDefaultTableColumns() }),
    toggleToolbarButton: (id) => {
      updatePersisted({
        toolbarButtons: get().toolbarButtons.map((b) =>
          b.id === id ? { ...b, visible: !b.visible } : b,
        ),
      });
    },
    reorderToolbarButtons: (fromId, toId) => {
      updatePersisted({
        toolbarButtons: reorderById(get().toolbarButtons, fromId, toId),
      });
    },
    moveToolbarButton: (id, delta) => {
      updatePersisted({
        toolbarButtons: moveById(get().toolbarButtons, id, delta),
      });
    },
    resetToolbarButtons: () =>
      updatePersisted({ toolbarButtons: createDefaultToolbarButtons() }),
    addUrlHistory: (url) => {
      const trimmed = url.trim();
      if (!trimmed) return;
      const next = [trimmed, ...get().urlHistory.filter((u) => u !== trimmed)].slice(
        0,
        MAX_URL_HISTORY,
      );
      updatePersisted({ urlHistory: next });
    },
    clearUrlHistory: () => updatePersisted({ urlHistory: [] }),
    syncFromSettings: (settings) => {
      const ui = settings.ui_preferences;
      if (!ui) return;
      const defaults = createDefaultUiPrefs();
      updatePersisted({
        theme: normalizeTheme(ui.theme),
        preset: normalizePreset(ui.preset),
        accentColor:
          typeof ui.accent_color === 'string' && /^#[0-9a-fA-F]{6}$/.test(ui.accent_color)
            ? ui.accent_color
            : defaults.accentColor,
        density: normalizeDensity(ui.density),
        fontFamily: ui.font_family ?? '',
        fontSize:
          typeof ui.font_size === 'number' && ui.font_size >= 11 && ui.font_size <= 18
            ? ui.font_size
            : defaults.fontSize,
        reducedMotion: Boolean(ui.reduced_motion),
        language: normalizeLanguage(settings.language),
      });
    },
    reset: () => {
      if (typeof window !== 'undefined' && window.localStorage) {
        window.localStorage.removeItem(UI_STORAGE_KEY);
      }
      const defaults = createDefaultUiPrefs();
      set({
        ...defaults,
        activeView: 'tasks',
        schedulerTab: 'schedule',
        selectedSchedulerQueueId: null,
        actionBanner: null,
        actionBannerTone: 'info',
      });
      applyUiPreferencesToDom(defaults);
    },
  };
});
