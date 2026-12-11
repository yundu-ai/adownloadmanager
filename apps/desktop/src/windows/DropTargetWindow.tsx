import { useCallback, useEffect, useRef, useState } from 'react';
import { useGSAP } from '@gsap/react';
import gsap from 'gsap';
import {
  ArrowDownToLine,
  EyeOff,
  Gauge,
  LayoutGrid,
  Sparkles,
} from 'lucide-react';
import { useI18n } from '@/i18n';
import { sendIpcCommand } from '@/ipc/dispatch';
import { extractUrlsFromText } from '@/lib/headers';
import {
  extractUrlsFromDataTransfer,
  extractUrlsFromLinkFileContent,
} from '@/lib/linkExtract';
import {
  closeCurrentWindow,
  focusMainWindow,
  listenWebviewDragDrop,
  readLocalLinkFile,
} from '@/lib/tauriBridge';
import { cn } from '@/lib/utils';
import { useSettingsStore } from '@/stores/settings';
import { shouldReduceMotion, useUiStore } from '@/stores/ui';
import { closeDropTargetHost } from '@/stores/windows';

gsap.registerPlugin(useGSAP);

export interface DropTargetWindowProps {
  standalone?: boolean;
  onClose?: () => void;
}

function readDroppedFileText(file: File): Promise<string> {
  if (typeof file.text === 'function') {
    return file.text();
  }
  return new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result ?? ''));
    reader.onerror = () => reject(reader.error ?? new Error('Failed to read dropped file'));
    reader.readAsText(file);
  });
}

export function DropTargetWindow({
  standalone = false,
  onClose,
}: DropTargetWindowProps) {
  const { t } = useI18n();
  const cardRef = useRef<HTMLDivElement>(null);
  const iconRef = useRef<HTMLDivElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const feedbackTimerRef = useRef<number | null>(null);

  const reducedMotion = useUiStore((s) => s.reducedMotion);
  const settings = useSettingsStore((s) => s.settings);

  const [dragOver, setDragOver] = useState(false);
  const [capturedCount, setCapturedCount] = useState<number | null>(null);
  const [menuPos, setMenuPos] = useState<{ x: number; y: number } | null>(null);

  const { contextSafe } = useGSAP(
    () => {
      if (!cardRef.current || shouldReduceMotion(reducedMotion)) return;
      gsap.to(cardRef.current, {
        scale: dragOver ? 1.04 : 1,
        duration: 0.16,
        ease: 'power2.out',
      });
    },
    { scope: cardRef, dependencies: [dragOver, reducedMotion] },
  );

  const animateCaptureSuccess = contextSafe(() => {
    if (!iconRef.current || shouldReduceMotion(reducedMotion)) return;
    gsap.fromTo(
      iconRef.current,
      { scale: 0.88 },
      { scale: 1.12, duration: 0.14, yoyo: true, repeat: 1, ease: 'power2.out' },
    );
  });

  const submitUrls = useCallback(
    (urls: string[]) => {
      const unique = Array.from(new Set(urls.map((u) => u.trim()).filter(Boolean)));
      if (unique.length === 0) return;

      for (const url of unique) {
        sendIpcCommand({
          type: 'offer_download',
          browser_download_id: null,
          url,
        });
      }

      setCapturedCount(unique.length);
      animateCaptureSuccess();

      if (feedbackTimerRef.current !== null) {
        window.clearTimeout(feedbackTimerRef.current);
      }
      feedbackTimerRef.current = window.setTimeout(() => {
        setCapturedCount(null);
      }, 2200);
    },
    [animateCaptureSuccess],
  );

  useEffect(() => {
    return () => {
      if (feedbackTimerRef.current !== null) {
        window.clearTimeout(feedbackTimerRef.current);
      }
    };
  }, []);

  // Listen to native Tauri OS file drops (.url / .webloc / .txt).
  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;

    void listenWebviewDragDrop((event) => {
      if (event.type === 'enter' || event.type === 'over') {
        setDragOver(true);
      } else if (event.type === 'leave') {
        setDragOver(false);
      } else if (event.type === 'drop') {
        setDragOver(false);
        void (async () => {
          const collected: string[] = [];
          for (const path of event.paths) {
            const content = await readLocalLinkFile(path);
            if (content) {
              collected.push(...extractUrlsFromLinkFileContent(path, content));
            }
          }
          submitUrls(collected);
        })();
      }
    }).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [submitUrls]);

  // In standalone mode, capture global Ctrl/Cmd+V paste events anywhere in the window.
  useEffect(() => {
    if (!standalone) return;
    const onWindowPaste = (e: ClipboardEvent) => {
      const text = e.clipboardData?.getData('text/plain') ?? '';
      const urls = extractUrlsFromText(text);
      if (urls.length > 0) {
        e.preventDefault();
        submitUrls(urls);
      }
    };
    window.addEventListener('paste', onWindowPaste);
    return () => window.removeEventListener('paste', onWindowPaste);
  }, [standalone, submitUrls]);

  // Dismiss quick context menu on outside click or Escape.
  useEffect(() => {
    if (!menuPos) return;
    const onDown = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        setMenuPos(null);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setMenuPos(null);
    };
    window.addEventListener('mousedown', onDown);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('mousedown', onDown);
      window.removeEventListener('keydown', onKey);
    };
  }, [menuPos]);

  const handleDrop = (e: React.DragEvent<HTMLDivElement>) => {
    e.preventDefault();
    e.stopPropagation();
    setDragOver(false);

    const directUrls = extractUrlsFromDataTransfer(e.dataTransfer);
    const files = Array.from(e.dataTransfer.files ?? []);
    if (files.length === 0) {
      submitUrls(directUrls);
      return;
    }

    void (async () => {
      const collected = [...directUrls];
      for (const file of files) {
        try {
          const text = await readDroppedFileText(file);
          collected.push(...extractUrlsFromLinkFileContent(file.name, text));
        } catch {
          // Ignore unreadable dropped binary files.
        }
      }
      submitUrls(collected);
    })();
  };

  const handlePaste = (e: React.ClipboardEvent<HTMLDivElement>) => {
    const text = e.clipboardData?.getData('text/plain') ?? '';
    const urls = extractUrlsFromText(text);
    if (urls.length > 0) {
      e.preventDefault();
      submitUrls(urls);
    }
  };

  const handleHide = () => {
    setMenuPos(null);
    if (settings?.drop_target_enabled) {
      sendIpcCommand({
        type: 'update_settings',
        settings: { ...settings, drop_target_enabled: false },
      });
    }
    onClose?.();
    if (standalone) {
      void closeCurrentWindow();
    } else {
      void closeDropTargetHost();
    }
  };

  const handleToggleLimiter = () => {
    setMenuPos(null);
    sendIpcCommand({
      type: 'set_global_speed_limiter',
      enabled: !(settings?.speed_limiter_enabled ?? false),
      limit_kbps:
        settings && settings.global_speed_limit_kbps > 0
          ? settings.global_speed_limit_kbps
          : 2048,
    });
  };

  const handleShowMain = () => {
    setMenuPos(null);
    void focusMainWindow();
  };

  return (
    <div
      ref={cardRef}
      tabIndex={0}
      role="region"
      aria-label={t.windows.dropTitle}
      data-testid="drop-target-window"
      data-drag-over={String(dragOver)}
      data-tauri-drag-region={standalone ? '' : undefined}
      onDragEnter={(e) => {
        e.preventDefault();
        setDragOver(true);
      }}
      onDragOver={(e) => {
        e.preventDefault();
        if (!dragOver) setDragOver(true);
      }}
      onDragLeave={() => setDragOver(false)}
      onDrop={handleDrop}
      onPaste={handlePaste}
      onContextMenu={(e) => {
        e.preventDefault();
        setMenuPos({ x: e.clientX, y: e.clientY });
      }}
      className={cn(
        'relative flex select-none flex-col items-center justify-center gap-2 rounded-2xl border-2 border-dashed p-3 text-center transition-colors outline-none',
        standalone ? 'h-full w-full rounded-none' : 'h-38 w-44 shadow-2xl',
        dragOver
          ? 'border-[var(--accent-brand)] bg-[var(--accent-soft)] text-[var(--accent-brand)]'
          : 'border-[var(--border-strong)] bg-[var(--bg-elevated)]/95 text-[var(--fg-primary)] hover:border-[var(--accent-brand)]/70',
      )}
    >
      <div
        ref={iconRef}
        className={cn(
          'flex h-11 w-11 items-center justify-center rounded-full border transition-colors',
          dragOver
            ? 'border-[var(--accent-brand)] bg-[var(--accent-brand)] text-white'
            : 'border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--accent-brand)]',
        )}
      >
        {capturedCount !== null ? (
          <Sparkles className="h-5 w-5" />
        ) : (
          <ArrowDownToLine className="h-5 w-5" />
        )}
      </div>

      <div className="space-y-0.5">
        <div className="text-[12.5px] font-semibold leading-tight">
          {t.windows.dropTitle}
        </div>
        <div className="text-[10.5px] leading-snug text-[var(--fg-secondary)]">
          {capturedCount !== null
            ? `+${capturedCount} ${t.windows.dropCapturedSuffix}`
            : dragOver
              ? t.windows.dropActiveHint
              : t.windows.dropHint}
        </div>
      </div>

      {menuPos && (
        <div
          ref={menuRef}
          role="menu"
          data-testid="drop-target-menu"
          style={{
            left: Math.min(menuPos.x, Math.max(8, (typeof window !== 'undefined' ? window.innerWidth : 400) - 180)),
            top: Math.min(menuPos.y, Math.max(8, (typeof window !== 'undefined' ? window.innerHeight : 300) - 130)),
          }}
          className="fixed z-50 w-44 rounded-[var(--radius-panel)] border border-[var(--border-strong)] bg-[var(--bg-elevated)] p-1 text-left shadow-xl"
        >
          <button
            type="button"
            role="menuitem"
            onClick={handleToggleLimiter}
            className="flex w-full items-center gap-2 rounded-[var(--radius-control)] px-2 py-1.5 text-[12px] text-[var(--fg-primary)] hover:bg-[var(--bg-hover)] cursor-pointer"
          >
            <Gauge className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
            <span>{t.windows.dropMenuToggleLimiter}</span>
          </button>
          <button
            type="button"
            role="menuitem"
            onClick={handleShowMain}
            className="flex w-full items-center gap-2 rounded-[var(--radius-control)] px-2 py-1.5 text-[12px] text-[var(--fg-primary)] hover:bg-[var(--bg-hover)] cursor-pointer"
          >
            <LayoutGrid className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
            <span>{t.windows.dropMenuShowMain}</span>
          </button>
          <div className="my-1 h-px bg-[var(--border-subtle)]" />
          <button
            type="button"
            role="menuitem"
            onClick={handleHide}
            className="flex w-full items-center gap-2 rounded-[var(--radius-control)] px-2 py-1.5 text-[12px] text-[var(--status-danger)] hover:bg-red-500/10 cursor-pointer"
          >
            <EyeOff className="h-3.5 w-3.5" />
            <span>{t.windows.dropMenuHide}</span>
          </button>
        </div>
      )}
    </div>
  );
}
