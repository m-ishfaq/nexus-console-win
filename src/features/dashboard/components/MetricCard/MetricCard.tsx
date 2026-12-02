import { cn } from '@/shared/lib/cn';

interface MetricCardProps {
  label: string;
  value: string;
  hint?: string;
  /** 0–100. Omit when the metric has no meaningful ratio. */
  percent?: number | null;
  icon: React.ReactNode;
  /** Drag state + handlers, wired by the Dashboard so the order can persist. */
  isDragging?: boolean;
  isOver?: boolean;
  onDragStart?: () => void;
  onDragOver?: () => void;
  onDrop?: () => void;
  onDragEnd?: () => void;
}

export const MetricCard = ({
  label,
  value,
  hint,
  percent,
  icon,
  isDragging = false,
  isOver = false,
  onDragStart,
  onDragOver,
  onDrop,
  onDragEnd,
}: MetricCardProps) => (
  <div
    className={cn(
      'group relative overflow-hidden rounded-xl border border-border bg-paper p-4 shadow-card transition-[box-shadow,transform,border-color] duration-200 hover:-translate-y-0.5 hover:border-border-strong hover:shadow-raised',
      isDragging && 'opacity-40',
      isOver && !isDragging && 'ring-2 ring-accent',
    )}
    draggable
    onDragStart={onDragStart}
    onDragOver={(e) => {
      e.preventDefault();
      onDragOver?.();
    }}
    onDrop={(e) => {
      e.preventDefault();
      onDrop?.();
    }}
    onDragEnd={onDragEnd}
  >
    <div className="flex items-start justify-between gap-2">
      <span className="text-[11px] font-medium tracking-wider text-fg-subtle uppercase">
        {label}
      </span>
      <span
        aria-hidden
        className="flex h-7 w-7 items-center justify-center rounded-lg bg-accent-soft text-accent ring-1 ring-accent/15 transition-colors group-hover:bg-accent group-hover:text-accent-fg"
      >
        {icon}
      </span>
    </div>
    <div className="mt-1.5 text-[26px] leading-8 font-semibold tracking-tight text-fg tabular-nums">
      {value}
    </div>
    {hint && <div className="mt-0.5 text-xs text-fg-muted tabular-nums">{hint}</div>}
    {percent != null && (
      <progress
        className="nx-meter mt-3"
        aria-label={label}
        max={100}
        value={Math.min(100, Math.max(0, percent))}
      >
        {Math.round(percent)}%
      </progress>
    )}
  </div>
);
