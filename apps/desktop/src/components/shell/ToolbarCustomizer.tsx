import { useEffect, useRef, useState } from 'react';
import { ArrowDown, ArrowUp, GripVertical, RotateCcw } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { useI18n } from '@/i18n';
import type { TranslationDict } from '@/i18n/zhCN';
import type { ToolbarButtonId } from '@/stores/tablePrefs';
import { useUiStore } from '@/stores/ui';

export function getToolbarButtonLabel(id: ToolbarButtonId, t: TranslationDict): string {
  switch (id) {
    case 'add_url':
      return t.topbar.newDownload;
    case 'add_media':
      return t.topbar.stream;
    case 'batch_clipboard':
      return t.topbar.batch;
    case 'grabber':
      return t.topbar.grabber;
    case 'resume':
      return t.topbar.resume;
    case 'pause':
      return t.topbar.pause;
    case 'stop_all':
      return t.topbar.stopAll;
    case 'clear_completed':
      return t.topbar.clearCompleted;
    case 'delete_selected':
      return t.topbar.deleteSelected;
  }
}

export interface ToolbarCustomizerProps {
  onClose: () => void;
}

export function ToolbarCustomizer({ onClose }: ToolbarCustomizerProps) {
  const { t } = useI18n();
  const panelRef = useRef<HTMLDivElement>(null);
  const [draggedId, setDraggedId] = useState<ToolbarButtonId | null>(null);

  const toolbarButtons = useUiStore((s) => s.toolbarButtons);
  const toggleToolbarButton = useUiStore((s) => s.toggleToolbarButton);
  const reorderToolbarButtons = useUiStore((s) => s.reorderToolbarButtons);
  const moveToolbarButton = useUiStore((s) => s.moveToolbarButton);
  const resetToolbarButtons = useUiStore((s) => s.resetToolbarButtons);

  useEffect(() => {
    const onMouseDown = (event: MouseEvent) => {
      if (panelRef.current && !panelRef.current.contains(event.target as Node)) {
        onClose();
      }
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.stopPropagation();
        onClose();
      }
    };
    window.addEventListener('mousedown', onMouseDown);
    window.addEventListener('keydown', onKeyDown);
    return () => {
      window.removeEventListener('mousedown', onMouseDown);
      window.removeEventListener('keydown', onKeyDown);
    };
  }, [onClose]);

  return (
    <div
      ref={panelRef}
      role="dialog"
      aria-label={t.topbar.customizeTitle}
      data-testid="toolbar-customizer"
      className="absolute left-3 top-12 z-50 w-68 rounded-[var(--radius-panel)] border border-[var(--border-strong)] bg-[var(--bg-elevated)] shadow-xl"
    >
      <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-3 py-2">
        <span className="text-[12px] font-semibold text-[var(--fg-primary)]">
          {t.topbar.customizeTitle}
        </span>
        <Button
          variant="ghost"
          size="xs"
          onClick={resetToolbarButtons}
          className="h-6 px-1.5 text-[11px]"
        >
          <RotateCcw className="h-3 w-3" />
          {t.topbar.resetToolbar}
        </Button>
      </div>

      <div className="max-h-72 overflow-y-auto p-1.5">
        {toolbarButtons.map((btn, idx) => {
          const label = getToolbarButtonLabel(btn.id, t);
          return (
            <div
              key={btn.id}
              draggable
              onDragStart={(e) => {
                setDraggedId(btn.id);
                e.dataTransfer.effectAllowed = 'move';
                e.dataTransfer.setData('text/plain', btn.id);
              }}
              onDragOver={(e) => {
                e.preventDefault();
                e.dataTransfer.dropEffect = 'move';
              }}
              onDrop={(e) => {
                e.preventDefault();
                const from = (e.dataTransfer.getData('text/plain') ||
                  draggedId) as ToolbarButtonId | null;
                if (from && from !== btn.id) {
                  reorderToolbarButtons(from, btn.id);
                }
                setDraggedId(null);
              }}
              onDragEnd={() => setDraggedId(null)}
              className="flex items-center justify-between gap-1.5 rounded-[var(--radius-control)] px-2 py-1 text-[12px] hover:bg-[var(--bg-hover)]"
            >
              <label className="flex min-w-0 flex-1 items-center gap-2 cursor-pointer">
                <GripVertical className="h-3.5 w-3.5 shrink-0 text-[var(--fg-muted)] cursor-grab" />
                <input
                  type="checkbox"
                  checked={btn.visible}
                  onChange={() => toggleToolbarButton(btn.id)}
                  className="h-3.5 w-3.5 rounded accent-[var(--accent-brand)] cursor-pointer"
                />
                <span className="truncate text-[var(--fg-primary)]">{label}</span>
              </label>

              <div className="flex items-center gap-0.5">
                <button
                  type="button"
                  aria-label={`${t.topbar.moveUp} ${label}`}
                  disabled={idx === 0}
                  onClick={() => moveToolbarButton(btn.id, -1)}
                  className="flex h-5 w-5 items-center justify-center rounded text-[var(--fg-muted)] hover:bg-[var(--bg-muted)] hover:text-[var(--fg-primary)] disabled:opacity-30 cursor-pointer"
                >
                  <ArrowUp className="h-3 w-3" />
                </button>
                <button
                  type="button"
                  aria-label={`${t.topbar.moveDown} ${label}`}
                  disabled={idx === toolbarButtons.length - 1}
                  onClick={() => moveToolbarButton(btn.id, 1)}
                  className="flex h-5 w-5 items-center justify-center rounded text-[var(--fg-muted)] hover:bg-[var(--bg-muted)] hover:text-[var(--fg-primary)] disabled:opacity-30 cursor-pointer"
                >
                  <ArrowDown className="h-3 w-3" />
                </button>
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}
