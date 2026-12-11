import { create } from 'zustand';
import type { AppSettings, RowDensity, ThemeMode, VisualPreset } from '@/ipc/types';

export type ActiveView = 'tasks' | 'scheduler' | 'grabber' | 'settings';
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
}

export interface UiState extends PersistedUiPreferences {
  activeView: ActiveView;
  actionBanner: string | null;
  setSidebarCollapsed: (collapsed: boolean) => void;
  toggleSidebar: () => void;
  setActiveView: (view: ActiveView) => void;
  setTheme: (theme: ThemeMode) => void;
  cycleTheme: () => void;
  setPreset: (preset: VisualPreset) => void;
  setAccentColor: (color: string) => void;
  setDensity: (density: RowDensity) => void;
  setReducedMotion: (reduced: boolean) => void;
  setLanguage: (lang: LanguageCode) => void;
  toggleLanguage: () => void;
  setActionBanner: (msg: string | null) => void;
  syncFromSettings: (settings: AppSettings) => void;
  reset: () => void;
}

const DEFAULT_UI_PREFS: PersistedUiPreferences = {
  sidebarCollapsed: false,
  theme: 'system',
  preset: 'modern',
  accentColor: '#2563eb',
  density: 'comfortable',
  fontFamily: '',
  fontSize: 13,
  reducedMotion: false,
  language: 'zh-CN',
};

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

function loadPersistedUi(): PersistedUiPreferences {
  if (typeof window === 'undefined' || !window.localStorage) {
    return { ...DEFAULT_UI_PREFS };
  }
  try {
    const raw = window.localStorage.getItem(UI_STORAGE_KEY);
    if (!raw) return { ...DEFAULT_UI_PREFS };
    const parsed = JSON.parse(raw) as Partial<PersistedUiPreferences>;
    return {
      sidebarCollapsed: Boolean(parsed.sidebarCollapsed),
      theme: normalizeTheme(parsed.theme),
      preset: normalizePreset(parsed.preset),
      accentColor:
        typeof parsed.accentColor === 'string' && /^#[0-9a-fA-F]{6}$/.test(parsed.accentColor)
          ? parsed.accentColor
          : DEFAULT_UI_PREFS.accentColor,
      density: normalizeDensity(parsed.density),
      fontFamily: typeof parsed.fontFamily === 'string' ? parsed.fontFamily : '',
      fontSize:
        typeof parsed.fontSize === 'number' && parsed.fontSize >= 11 && parsed.fontSize <= 18
          ? parsed.fontSize
          : DEFAULT_UI_PREFS.fontSize,
      reducedMotion: Boolean(parsed.reducedMotion),
      language: normalizeLanguage(parsed.language),
    };
  } catch {
    return { ...DEFAULT_UI_PREFS };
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
    actionBanner: null,
    setSidebarCollapsed: (sidebarCollapsed) => updatePersisted({ sidebarCollapsed }),
    toggleSidebar: () => updatePersisted({ sidebarCollapsed: !get().sidebarCollapsed }),
    setActiveView: (activeView) => set({ activeView }),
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
    setActionBanner: (actionBanner) => set({ actionBanner }),
    syncFromSettings: (settings) => {
      const ui = settings.ui_preferences;
      if (!ui) return;
      updatePersisted({
        theme: normalizeTheme(ui.theme),
        preset: normalizePreset(ui.preset),
        accentColor:
          typeof ui.accent_color === 'string' && /^#[0-9a-fA-F]{6}$/.test(ui.accent_color)
            ? ui.accent_color
            : DEFAULT_UI_PREFS.accentColor,
        density: normalizeDensity(ui.density),
        fontFamily: ui.font_family ?? '',
        fontSize:
          typeof ui.font_size === 'number' && ui.font_size >= 11 && ui.font_size <= 18
            ? ui.font_size
            : DEFAULT_UI_PREFS.fontSize,
        reducedMotion: Boolean(ui.reduced_motion),
        language: normalizeLanguage(settings.language),
      });
    },
    reset: () => {
      if (typeof window !== 'undefined' && window.localStorage) {
        window.localStorage.removeItem(UI_STORAGE_KEY);
      }
      set({ ...DEFAULT_UI_PREFS, activeView: 'tasks', actionBanner: null });
      applyUiPreferencesToDom(DEFAULT_UI_PREFS);
    },
  };
});
