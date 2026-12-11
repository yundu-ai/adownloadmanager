import * as React from 'react';
import { cn } from '@/lib/utils';

export const Input = React.forwardRef<
  HTMLInputElement,
  React.InputHTMLAttributes<HTMLInputElement>
>(({ className, ...props }, ref) => (
  <input
    ref={ref}
    className={cn(
      'h-8 w-full rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-[12.5px] text-[var(--fg-primary)] placeholder:text-[var(--fg-muted)] transition-colors focus:border-[var(--accent-brand)] focus:outline-none',
      className,
    )}
    {...props}
  />
));
Input.displayName = 'Input';
