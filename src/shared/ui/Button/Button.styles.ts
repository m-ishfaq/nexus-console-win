import { cva, type VariantProps } from 'class-variance-authority';

export const buttonStyles = cva(
  'inline-flex items-center justify-center gap-2 rounded-lg text-sm font-medium transition-[color,background-color,border-color,box-shadow,filter,transform] duration-150 active:scale-[0.985] focus:outline-none focus-visible:ring-2 focus-visible:ring-accent focus-visible:ring-offset-2 focus-visible:ring-offset-canvas disabled:pointer-events-none disabled:opacity-50',
  {
    variants: {
      variant: {
        primary:
          'bg-linear-to-b from-accent to-accent-hover text-accent-fg shadow-sm hover:brightness-110',
        primaryOutline: 'border border-accent/50 text-accent hover:bg-accent-soft',
        secondary:
          'border border-border bg-paper/90 text-fg shadow-xs hover:border-border-strong hover:bg-list',
        ghost: 'text-fg-muted hover:bg-list hover:text-fg',
        dangerGhost: 'text-fg-muted hover:bg-danger-soft hover:text-danger',
        dangerOutline: 'border border-danger text-danger hover:bg-danger-soft',
        danger: 'bg-danger text-white hover:opacity-90',
      },
      size: {
        sm: 'h-8 px-3',
        md: 'h-9 px-4',
        icon: 'h-9 w-9',
      },
    },
    defaultVariants: { variant: 'primary', size: 'md' },
  },
);

export type ButtonVariants = VariantProps<typeof buttonStyles>;
