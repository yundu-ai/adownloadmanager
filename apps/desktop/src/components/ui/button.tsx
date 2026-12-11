import * as React from 'react';
import { Slot } from '@radix-ui/react-slot';
import { cva, type VariantProps } from 'class-variance-authority';
import { cn } from '@/lib/utils';

const buttonVariants = cva(
  'inline-flex items-center justify-center gap-1.5 whitespace-nowrap font-medium transition-colors disabled:pointer-events-none disabled:opacity-45 cursor-pointer select-none',
  {
    variants: {
      variant: {
        primary:
          'bg-[var(--accent-brand)] text-[var(--accent-fg)] hover:brightness-105 active:brightness-95 shadow-xs',
        secondary:
          'bg-[var(--bg-muted)] text-[var(--fg-primary)] hover:bg-[var(--bg-hover)] border border-[var(--border-subtle)]',
        outline:
          'bg-transparent text-[var(--fg-primary)] border border-[var(--border-subtle)] hover:bg-[var(--bg-hover)]',
        ghost:
          'bg-transparent text-[var(--fg-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--fg-primary)]',
        destructive:
          'bg-[var(--status-danger)] text-white hover:brightness-105',
      },
      size: {
        xs: 'h-6 px-2 text-[11.5px] rounded-[var(--radius-control)]',
        sm: 'h-7.5 px-2.5 text-[12.5px] rounded-[var(--radius-control)]',
        md: 'h-8.5 px-3 text-[13px] rounded-[var(--radius-control)]',
        icon: 'h-7.5 w-7.5 rounded-[var(--radius-control)]',
      },
    },
    defaultVariants: {
      variant: 'ghost',
      size: 'sm',
    },
  },
);

export interface ButtonProps
  extends React.ButtonHTMLAttributes<HTMLButtonElement>,
    VariantProps<typeof buttonVariants> {
  asChild?: boolean;
}

export const Button = React.forwardRef<HTMLButtonElement, ButtonProps>(
  ({ className, variant, size, asChild = false, type = 'button', ...props }, ref) => {
    const Comp = asChild ? Slot : 'button';
    return (
      <Comp
        ref={ref}
        type={asChild ? undefined : type}
        className={cn(buttonVariants({ variant, size, className }))}
        {...props}
      />
    );
  },
);
Button.displayName = 'Button';
