import { useEffect, useRef } from 'react';
import { useGSAP } from '@gsap/react';
import gsap from 'gsap';
import { AlertTriangle, LogOut, MoonStar, Power, ShieldOff } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { useI18n } from '@/i18n';
import { sendIpcCommand } from '@/ipc/dispatch';
import type { QueueCompletionAction } from '@/ipc/types';
import { useQueuesStore } from '@/stores/queues';
import { shouldReduceMotion, useUiStore } from '@/stores/ui';

gsap.registerPlugin(useGSAP);

const RING_RADIUS = 38;
const RING_CIRCUMFERENCE = 2 * Math.PI * RING_RADIUS;

function resolvePowerMeta(
  action: QueueCompletionAction,
  t: ReturnType<typeof useI18n>['t'],
) {
  switch (action) {
    case 'shutdown':
      return { label: t.scheduler.powerShutdown, Icon: Power };
    case 'sleep':
      return { label: t.scheduler.powerSleep, Icon: MoonStar };
    case 'exit_app':
      return { label: t.scheduler.powerExitApp, Icon: LogOut };
    default:
      return { label: t.scheduler.powerNone, Icon: AlertTriangle };
  }
}

export function PowerCountdownModal() {
  const { t } = useI18n();
  const s = t.scheduler;
  const scopeRef = useRef<HTMLDivElement>(null);
  const cardRef = useRef<HTMLDivElement>(null);
  const initialMaxRef = useRef<{ id: string; maxSecs: number }>({
    id: '',
    maxSecs: 30,
  });

  const countdown = useQueuesStore((state) => state.powerCountdown);
  const cancelPowerCountdown = useQueuesStore((state) => state.cancelPowerCountdown);
  const queues = useQueuesStore((state) => state.queues);
  const reducedMotion = useUiStore((state) => state.reducedMotion);

  if (countdown) {
    if (initialMaxRef.current.id !== countdown.countdown_id) {
      initialMaxRef.current = {
        id: countdown.countdown_id,
        maxSecs: Math.max(countdown.remaining_secs, 1),
      };
    } else if (countdown.remaining_secs > initialMaxRef.current.maxSecs) {
      initialMaxRef.current.maxSecs = countdown.remaining_secs;
    }
  }

  const handleCancel = () => {
    if (!countdown) return;
    sendIpcCommand({
      type: 'cancel_power_action',
      countdown_id: countdown.countdown_id,
    });
    cancelPowerCountdown(countdown.countdown_id);
  };

  useEffect(() => {
    if (!countdown) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        sendIpcCommand({
          type: 'cancel_power_action',
          countdown_id: countdown.countdown_id,
        });
        cancelPowerCountdown(countdown.countdown_id);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [countdown, cancelPowerCountdown]);

  useGSAP(
    () => {
      if (!countdown || !cardRef.current || shouldReduceMotion(reducedMotion)) return;
      gsap.fromTo(
        cardRef.current,
        { opacity: 0, y: 12, scale: 0.97 },
        {
          opacity: 1,
          y: 0,
          scale: 1,
          duration: 0.2,
          ease: 'power2.out',
          clearProps: 'transform,opacity',
        },
      );
    },
    { scope: scopeRef, dependencies: [countdown?.countdown_id, reducedMotion] },
  );

  if (!countdown) return null;

  const { label: actionLabel, Icon } = resolvePowerMeta(countdown.action, t);
  const matchedQueue = queues.find((q) => q.queue_id === countdown.source);
  const sourceLabel = matchedQueue ? matchedQueue.name : countdown.source;

  const maxSecs = Math.max(initialMaxRef.current.maxSecs, countdown.remaining_secs, 1);
  const ratio = Math.max(0, Math.min(1, countdown.remaining_secs / maxSecs));
  const strokeOffset = RING_CIRCUMFERENCE * (1 - ratio);

  return (
    <div
      ref={scopeRef}
      data-testid="power-countdown-modal"
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4 backdrop-blur-[2px]"
    >
      <div
        ref={cardRef}
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="power-countdown-heading"
        className="w-full max-w-sm overflow-hidden rounded-[var(--radius-panel)] border border-[var(--border-strong)] bg-[var(--bg-elevated)] shadow-2xl"
      >
        <div className="flex items-center gap-2.5 border-b border-[var(--border-subtle)] bg-amber-500/10 px-4 py-3">
          <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-full bg-amber-500/20 text-[var(--status-warning)]">
            <Icon className="h-4 w-4" />
          </div>
          <div className="min-w-0">
            <h2
              id="power-countdown-heading"
              className="text-[14px] font-semibold text-[var(--fg-primary)]"
            >
              {s.countdownTitle}
            </h2>
            <p className="truncate text-[11.5px] text-[var(--fg-secondary)]">
              {s.countdownSourceLabel}: {sourceLabel}
            </p>
          </div>
        </div>

        <div className="flex flex-col items-center px-5 py-5 text-center">
          <p className="text-[12.5px] text-[var(--fg-secondary)]">
            {s.countdownSubtitle}
          </p>
          <div className="mt-1 text-[15px] font-semibold text-[var(--fg-primary)]">
            {actionLabel}
          </div>

          {/* Circular countdown ring */}
          <div className="relative my-4 flex h-24 w-24 items-center justify-center">
            <svg className="h-24 w-24 -rotate-90" viewBox="0 0 96 96" aria-hidden="true">
              <circle
                cx="48"
                cy="48"
                r={RING_RADIUS}
                fill="none"
                stroke="var(--bg-muted)"
                strokeWidth="6"
              />
              <circle
                cx="48"
                cy="48"
                r={RING_RADIUS}
                fill="none"
                stroke="var(--status-warning)"
                strokeWidth="6"
                strokeLinecap="round"
                strokeDasharray={RING_CIRCUMFERENCE}
                strokeDashoffset={strokeOffset}
                className="transition-[stroke-dashoffset] duration-300"
              />
            </svg>
            <div
              data-testid="power-countdown-remaining"
              className="num absolute inset-0 flex flex-col items-center justify-center"
            >
              <span className="text-[24px] font-semibold leading-none text-[var(--fg-primary)]">
                {countdown.remaining_secs}
              </span>
              <span className="mt-0.5 text-[11px] text-[var(--fg-muted)]">
                {s.countdownSecsSuffix}
              </span>
            </div>
          </div>

          {/* Linear progress bar */}
          <div className="mb-4 h-1.5 w-full overflow-hidden rounded-full bg-[var(--bg-muted)]">
            <div
              className="h-full rounded-full bg-[var(--status-warning)] transition-[width] duration-300"
              style={{ width: `${Math.round(ratio * 100)}%` }}
            />
          </div>

          <Button
            variant="primary"
            size="md"
            data-testid="power-countdown-cancel"
            onClick={handleCancel}
            className="w-full"
          >
            <ShieldOff className="h-4 w-4" />
            <span>{s.countdownCancelBtn}</span>
          </Button>
          <p className="mt-2 text-[11px] text-[var(--fg-muted)]">
            {s.countdownEscHint}
          </p>
        </div>
      </div>
    </div>
  );
}
