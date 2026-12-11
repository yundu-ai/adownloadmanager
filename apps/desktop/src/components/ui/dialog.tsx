import { useEffect, useId, useRef } from 'react';
import { useGSAP } from '@gsap/react';
import gsap from 'gsap';
import { X } from 'lucide-react';
import { cn } from '@/lib/utils';
import { shouldReduceMotion, useUiStore } from '@/stores/ui';

gsap.registerPlugin(useGSAP);

export interface ModalDialogProps {
  open: boolean;
  title: string;
  onClose: () => void;
  maxWidth?: 'sm' | 'md' | 'lg';
  testId?: string;
  children: React.ReactNode;
  footer?: React.ReactNode;
}

const WIDTH_CLASS: Record<'sm' | 'md' | 'lg', string> = {
  sm: 'max-w-md',
  md: 'max-w-xl',
  lg: 'max-w-2xl',
};

export function ModalDialog({
  open,
  title,
  onClose,
  maxWidth = 'md',
  testId,
  children,
  footer,
}: ModalDialogProps) {
  const titleId = useId();
  const scopeRef = useRef<HTMLDivElement>(null);
  const panelRef = useRef<HTMLDivElement>(null);
  const reducedMotion = useUiStore((s) => s.reducedMotion);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.stopPropagation();
        onClose();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [open, onClose]);

  useGSAP(
    () => {
      if (!open || !panelRef.current || shouldReduceMotion(reducedMotion)) return;
      gsap.fromTo(
        panelRef.current,
        { opacity: 0, y: 10, scale: 0.985 },
        {
          opacity: 1,
          y: 0,
          scale: 1,
          duration: 0.16,
          ease: 'power2.out',
          clearProps: 'transform,opacity',
        },
      );
    },
    { scope: scopeRef, dependencies: [open, reducedMotion] },
  );

  if (!open) return null;

  return (
    <div
      ref={scopeRef}
      data-testid={testId}
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/45 p-4 backdrop-blur-[1px]"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        ref={panelRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        className={cn(
          'flex max-h-[88vh] w-full flex-col overflow-hidden rounded-[var(--radius-panel)] border border-[var(--border-strong)] bg-[var(--bg-elevated)] shadow-2xl',
          WIDTH_CLASS[maxWidth],
        )}
      >
        <div className="flex shrink-0 items-center justify-between border-b border-[var(--border-subtle)] px-4 py-3">
          <h2 id={titleId} className="text-[14px] font-semibold text-[var(--fg-primary)]">
            {title}
          </h2>
          <button
            type="button"
            aria-label="Close"
            onClick={onClose}
            className="flex h-7 w-7 items-center justify-center rounded-[var(--radius-control)] text-[var(--fg-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--fg-primary)] cursor-pointer"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="min-h-0 flex-1 overflow-y-auto px-4 py-3.5">{children}</div>

        {footer && (
          <div className="flex shrink-0 items-center justify-end gap-2 border-t border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-4 py-2.5">
            {footer}
          </div>
        )}
      </div>
    </div>
  );
}
