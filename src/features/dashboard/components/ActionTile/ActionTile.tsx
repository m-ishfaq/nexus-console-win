import { ChevronRight } from 'lucide-react';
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

/** A quick action as a row: icon, label, chevron. Rows stack in a narrow rail
 * beside the services list, so the page keeps two clear columns at desktop
 * widths instead of one full-width band of tiles. */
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
      'group flex w-full items-center gap-3 rounded-xl border bg-paper px-3 py-2.5 text-left shadow-card transition-[border-color,box-shadow,transform] duration-200 hover:-translate-y-px hover:border-border-strong hover:shadow-raised focus-visible:ring-2 focus-visible:ring-accent focus-visible:outline-none disabled:pointer-events-none disabled:opacity-50',
      tone === 'danger' && 'border-danger/35 hover:border-danger/70',
      tone === 'accent' && 'border-accent/35 hover:border-accent/70',
    )}
  >
    <span
      aria-hidden
      className={cn(
        'flex h-8 w-8 shrink-0 items-center justify-center rounded-lg ring-1 transition-colors',
        tone === 'danger'
          ? 'bg-danger-soft text-danger ring-danger/20 group-hover:bg-danger group-hover:text-white'
          : tone === 'accent'
            ? 'bg-accent-soft text-accent ring-accent/20 group-hover:bg-accent group-hover:text-accent-fg'
            : 'bg-list text-fg-muted ring-border group-hover:bg-accent group-hover:text-accent-fg',
      )}
    >
      {icon}
    </span>
    <span className="min-w-0 flex-1">
      <span className="block truncate text-[13px] font-medium text-fg">{title}</span>
      {hint && <span className="mt-0.5 block truncate text-[11px] text-fg-subtle">{hint}</span>}
    </span>
    <ChevronRight
      aria-hidden
      className="h-3.5 w-3.5 shrink-0 text-fg-subtle transition-transform duration-200 group-hover:translate-x-0.5"
    />
  </button>
);
