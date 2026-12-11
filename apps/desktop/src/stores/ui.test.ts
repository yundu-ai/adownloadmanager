import { beforeEach, describe, expect, it } from 'vitest';
import { getTranslations } from '@/i18n';
import { UI_STORAGE_KEY, useUiStore } from './ui';

describe('uiStore theme, visual presets, reduced motion, and i18n', () => {
  beforeEach(() => {
    useUiStore.getState().reset();
  });

  it('cycles theme modes and applies dark class / dataset to documentElement', () => {
    expect(useUiStore.getState().theme).toBe('system');

    useUiStore.getState().setTheme('dark');
    expect(document.documentElement.classList.contains('dark')).toBe(true);
    expect(document.documentElement.dataset.theme).toBe('dark');

    useUiStore.getState().setTheme('light');
    expect(document.documentElement.classList.contains('dark')).toBe(false);
    expect(document.documentElement.dataset.theme).toBe('light');

    useUiStore.getState().cycleTheme();
    expect(useUiStore.getState().theme).toBe('dark');
  });

  it('persists visual preset, reduced motion, and language in localStorage', () => {
    useUiStore.getState().setPreset('high_contrast');
    useUiStore.getState().setReducedMotion(true);
    useUiStore.getState().setLanguage('en');
    useUiStore.getState().setAccentColor('#0ea5e9');

    expect(document.documentElement.dataset.preset).toBe('high_contrast');
    expect(document.documentElement.dataset.reducedMotion).toBe('true');
    expect(document.documentElement.lang).toBe('en');
    expect(document.documentElement.style.getPropertyValue('--accent-brand')).toBe('#0ea5e9');

    const persisted = JSON.parse(window.localStorage.getItem(UI_STORAGE_KEY) || '{}');
    expect(persisted).toMatchObject({
      preset: 'high_contrast',
      reducedMotion: true,
      language: 'en',
      accentColor: '#0ea5e9',
    });

    expect(getTranslations('en').topbar.newDownload).toBe('New download');
    expect(getTranslations('zh-CN').topbar.newDownload).toBe('新建下载');
  });
});
