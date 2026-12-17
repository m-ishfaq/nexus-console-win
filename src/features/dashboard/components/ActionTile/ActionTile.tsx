import { ArrowUpRight } from 'lucide-react';
import { cn } from '@/shared/lib/cn';

interface ActionTileProps {
  icon: React.ReactNode;
  title: string;
  hint?: string;
  /** `danger` is for a tile that stops something; `accent` for the one action
   * that changes state right now. Plain tiles are neutral. */
  tone?: 'neutral' | 'accent' | 'danger';
  disabled?: boolean;
  onClick: () => void;
}

/** A quick action as a flat row inside the shortcuts strip: icon, label and
 * hint, with a quiet arrow on hover. No card border or lift — the strip's
 * hairline grid already does the grouping. */
export const ActionTile = ({
  icon,
  title,
  hint,
  tone = 'neutral',
  disabled = false,
  onClick,
}: ActionTileProps) => (
  <button
    type="button"
    onClick={onClick}
    disabled={disabled}
    className={cn(
      'group flex w-full items-center gap-2.5 bg-paper px-3.5 py-2.5 text-left transition-colors duration-150 hover:bg-list/50 focus-visible:z-10 focus-visible:ring-2 focus-visible:ring-accent focus-visible:outline-none focus-visible:ring-inset disabled:pointer-events-none disabled:opacity-50',
      tone === 'danger' && 'text-danger',
      tone === 'accent' && 'text-accent',
    )}
  >
    <span
      aria-hidden
      className={cn(
        'flex h-7 w-7 shrink-0 items-center justify-center rounded-md bg-list/70 transition-colors',
        tone === 'danger'
          ? 'text-danger'
          : tone === 'accent'
            ? 'text-accent'
            : 'text-fg-muted group-hover:text-fg',
      )}
    >
      {icon}
    </span>
    <span className="min-w-0 flex-1">
      <span className="block truncate text-[12.5px] font-medium text-fg">{title}</span>
      {hint && <span className="mt-0.5 block truncate text-[11px] text-fg-subtle">{hint}</span>}
    </span>
    <ArrowUpRight
      aria-hidden
      className="h-3.5 w-3.5 shrink-0 text-fg-subtle opacity-0 transition-opacity duration-150 group-hover:opacity-100"
    />
  </button>
);
