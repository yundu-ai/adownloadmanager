import { useRef, useState } from 'react';
import { useGSAP } from '@gsap/react';
import gsap from 'gsap';
import { ArrowLeft, ArrowRight, Play, Save } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { useI18n } from '@/i18n';
import type { GrabberProjectConfigDto } from '@/ipc/types';
import { cn } from '@/lib/utils';
import type { GrabberWizardStep } from '@/stores/grabber';
import { shouldReduceMotion, useUiStore } from '@/stores/ui';
import { isValidHttpUrl } from './helpers';
import { StepFilters } from './StepFilters';
import { StepSave } from './StepSave';
import { StepScope } from './StepScope';
import { StepStart } from './StepStart';

gsap.registerPlugin(useGSAP);

export interface WizardProps {
  draft: GrabberProjectConfigDto;
  step: GrabberWizardStep;
  onStepChange: (step: GrabberWizardStep) => void;
  onChange: (next: GrabberProjectConfigDto) => void;
  onPatch: (patch: Partial<GrabberProjectConfigDto>) => void;
  onSave: (startAfter: boolean) => void;
}

export function Wizard({
  draft,
  step,
  onStepChange,
  onChange,
  onPatch,
  onSave,
}: WizardProps) {
  const { t } = useI18n();
  const g = t.grabber;
  const reducedMotion = useUiStore((s) => s.reducedMotion);
  const bodyRef = useRef<HTMLDivElement>(null);
  const [urlError, setUrlError] = useState<string | null>(null);

  useGSAP(
    () => {
      if (!bodyRef.current || shouldReduceMotion(reducedMotion)) return;
      gsap.fromTo(
        bodyRef.current,
        { opacity: 0.72, x: 6 },
        { opacity: 1, x: 0, duration: 0.14, ease: 'power1.out', clearProps: 'transform,opacity' },
      );
    },
    { scope: bodyRef, dependencies: [step, reducedMotion] },
  );

  const steps: Array<{ num: GrabberWizardStep; label: string }> = [
    { num: 1, label: g.step1Short },
    { num: 2, label: g.step2Short },
    { num: 3, label: g.step3Short },
    { num: 4, label: g.step4Short },
  ];

  const validateAndSubmit = (startAfter: boolean) => {
    if (!isValidHttpUrl(draft.start_url)) {
      setUrlError(g.invalidUrlError);
      onStepChange(1);
      return;
    }
    setUrlError(null);
    onSave(startAfter);
  };

  const handleNext = () => {
    if (step === 1 && draft.start_url.trim() && !isValidHttpUrl(draft.start_url)) {
      setUrlError(g.invalidUrlError);
      return;
    }
    setUrlError(null);
    if (step < 4) {
      onStepChange((step + 1) as GrabberWizardStep);
    }
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden" data-testid="grabber-wizard">
      {/* 4-Step Linear Rail */}
      <div
        role="tablist"
        aria-label={g.viewWizard}
        className="flex shrink-0 flex-wrap items-center gap-1.5 border-b border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-6 py-2.5"
      >
        {steps.map((item, idx) => {
          const active = step === item.num;
          const completed = step > item.num;
          return (
            <div key={item.num} className="flex items-center gap-1.5">
              <button
                type="button"
                role="tab"
                aria-selected={active}
                data-testid={`grabber-step-btn-${item.num}`}
                onClick={() => onStepChange(item.num)}
                className={cn(
                  'inline-flex items-center gap-2 rounded-[var(--radius-control)] border px-2.5 py-1 text-[12px] font-medium transition-colors cursor-pointer',
                  active
                    ? 'border-[var(--accent-brand)] bg-[var(--accent-soft)] text-[var(--accent-brand)]'
                    : completed
                      ? 'border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--fg-primary)] hover:border-[var(--border-strong)]'
                      : 'border-transparent bg-transparent text-[var(--fg-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--fg-primary)]',
                )}
              >
                <span
                  className={cn(
                    'num flex h-4.5 w-4.5 items-center justify-center rounded-full text-[10.5px] font-semibold',
                    active
                      ? 'bg-[var(--accent-brand)] text-[var(--accent-fg)]'
                      : completed
                        ? 'bg-emerald-500/15 text-[var(--status-success)]'
                        : 'bg-[var(--bg-muted)] text-[var(--fg-muted)]',
                  )}
                >
                  {item.num}
                </span>
                <span>{item.label}</span>
              </button>
              {idx < steps.length - 1 && (
                <span className="h-px w-4 bg-[var(--border-subtle)]" aria-hidden="true" />
              )}
            </div>
          );
        })}
      </div>

      {/* Scrollable Step Canvas */}
      <div className="min-h-0 flex-1 overflow-y-auto px-6 py-5">
        <div ref={bodyRef} className="max-w-3xl">
          {step === 1 && (
            <StepStart
              draft={draft}
              urlError={urlError}
              onChange={(next) => {
                setUrlError(null);
                onChange(next);
              }}
              onPatch={(patch) => {
                if ('start_url' in patch) setUrlError(null);
                onPatch(patch);
              }}
            />
          )}
          {step === 2 && <StepSave draft={draft} onPatch={onPatch} />}
          {step === 3 && <StepScope draft={draft} onPatch={onPatch} />}
          {step === 4 && <StepFilters draft={draft} onPatch={onPatch} />}
        </div>
      </div>

      {/* Sticky Bottom Wizard Bar */}
      <div className="flex shrink-0 items-center justify-between gap-3 border-t border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-6 py-2.5">
        <div>
          {step > 1 && (
            <Button
              variant="outline"
              size="sm"
              data-testid="grabber-wizard-prev"
              onClick={() => onStepChange((step - 1) as GrabberWizardStep)}
            >
              <ArrowLeft className="h-3.5 w-3.5" />
              <span>{g.backStep}</span>
            </Button>
          )}
        </div>

        <div className="flex items-center gap-2">
          <Button
            variant="outline"
            size="sm"
            data-testid="grabber-save-project"
            onClick={() => validateAndSubmit(false)}
          >
            <Save className="h-3.5 w-3.5" />
            <span>{g.saveProject}</span>
          </Button>

          {step < 4 ? (
            <Button
              variant="primary"
              size="sm"
              data-testid="grabber-wizard-next"
              onClick={handleNext}
            >
              <span>{g.nextStep}</span>
              <ArrowRight className="h-3.5 w-3.5" />
            </Button>
          ) : (
            <Button
              variant="primary"
              size="sm"
              data-testid="grabber-save-and-start"
              onClick={() => validateAndSubmit(true)}
            >
              <Play className="h-3.5 w-3.5 fill-current" />
              <span>{g.saveAndStart}</span>
            </Button>
          )}
        </div>
      </div>
    </div>
  );
}
