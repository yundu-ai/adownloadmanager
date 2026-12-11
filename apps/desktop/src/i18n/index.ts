import { useUiStore, type LanguageCode } from '@/stores/ui';
import { en } from './en';
import { zhCN, type TranslationDict } from './zhCN';

const DICTIONARIES: Record<LanguageCode, TranslationDict> = {
  'zh-CN': zhCN,
  en,
};

export function getTranslations(lang: LanguageCode): TranslationDict {
  return DICTIONARIES[lang] ?? zhCN;
}

export function useI18n(): {
  lang: LanguageCode;
  t: TranslationDict;
  setLanguage: (lang: LanguageCode) => void;
  toggleLanguage: () => void;
} {
  const lang = useUiStore((s) => s.language);
  const setLanguage = useUiStore((s) => s.setLanguage);
  const toggleLanguage = useUiStore((s) => s.toggleLanguage);
  return {
    lang,
    t: DICTIONARIES[lang] ?? zhCN,
    setLanguage,
    toggleLanguage,
  };
}

export function translateTaskStatus(status: string, t: TranslationDict): string {
  const lower = status.toLowerCase();
  if (lower.startsWith('downloading')) return t.status.downloading;
  if (lower.startsWith('probing') || lower === 'fetching manifest') return t.status.probing;
  if (lower.startsWith('recording')) return t.status.recording;
  if (lower === 'remuxing') return t.status.remuxing;
  if (lower === 'queued') return t.status.queued;
  if (lower === 'completed') return t.status.completed;
  if (lower === 'skipped') return t.status.skipped;
  if (lower === 'paused') return t.status.paused;
  if (lower === 'quota_paused') return t.status.quota_paused;
  if (lower === 'conflict') return t.status.conflict;
  if (lower === 'cancelled') return t.status.cancelled;
  if (lower.startsWith('failed')) return t.status.failed;
  return status;
}
