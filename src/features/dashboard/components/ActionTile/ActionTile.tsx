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

/** A quick action as a tile: icon on top, label underneath, so five of them fit
 * in one row instead of a tall stack of full-width buttons. */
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
      'group flex flex-col items-start gap-2 rounded-xl border bg-paper px-3 py-3 text-left shadow-card transition-[border-color,transform,box-shadow] duration-200 hover:-translate-y-0.5 hover:shadow-raised disabled:pointer-events-none disabled:opacity-50',
      tone === 'danger'
        ? 'border-danger/40 hover:border-danger'
        : 'border-border hover:border-border-strong',
    )}
  >
    <span
      aria-hidden
      className={cn(
        'flex h-8 w-8 items-center justify-center rounded-lg ring-1 transition-colors',
        tone === 'danger'
          ? 'bg-danger-soft text-danger ring-danger/20 group-hover:bg-danger group-hover:text-white'
          : tone === 'accent'
            ? 'bg-accent-soft text-accent ring-accent/20 group-hover:bg-accent group-hover:text-accent-fg'
            : 'bg-list text-fg-muted ring-border group-hover:bg-accent group-hover:text-accent-fg',
      )}
    >
      {icon}
    </span>
    <span className="min-w-0">
      <span className="block truncate text-[13px] font-medium text-fg">{title}</span>
      {hint && <span className="mt-0.5 block truncate text-[11px] text-fg-subtle">{hint}</span>}
    </span>
  </button>
);
