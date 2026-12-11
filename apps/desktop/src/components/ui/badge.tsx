import * as React from 'react';
import { cva, type VariantProps } from 'class-variance-authority';
import { cn } from '@/lib/utils';

const badgeVariants = cva(
  'inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[11px] font-medium leading-tight whitespace-nowrap',
  {
    variants: {
      variant: {
        neutral:
          'bg-[var(--bg-muted)] text-[var(--fg-secondary)] border border-transparent',
        accent:
          'bg-[var(--accent-soft)] text-[var(--accent-brand)]',
        success:
          'bg-emerald-500/12 text-[var(--status-success)]',
        warning:
          'bg-amber-500/14 text-[var(--status-warning)]',
        danger:
          'bg-red-500/14 text-[var(--status-danger)]',
      },
    },
    defaultVariants: {
      variant: 'neutral',
    },
  },
);

export interface BadgeProps
  extends React.HTMLAttributes<HTMLSpanElement>,
    VariantProps<typeof badgeVariants> {}

export function Badge({ className, variant, ...props }: BadgeProps) {
  return <span className={cn(badgeVariants({ variant, className }))} {...props} />;
}
