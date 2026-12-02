import { cn } from '@/shared/lib/cn';
import { Sparkline } from '../Sparkline';

interface MetricCardProps {
  label: string;
  value: string;
  hint?: string;
  /** 0–100, shown as a small readout in the card's top-right corner. */
  percent?: number | null;
  /** Recent samples, oldest first. Omit while the first poll is in flight. */
  series?: number[];
  /** Fixed chart bounds for a metric that really has them (0–100 for a percent). */
  seriesMin?: number;
  seriesMax?: number;
  icon: React.ReactNode;
  /** Drag state + handlers, wired by the Dashboard so the order can persist. */
  isDragging?: boolean;
  isOver?: boolean;
  onDragStart?: () => void;
  onDragOver?: () => void;
  onDrop?: () => void;
  onDragEnd?: () => void;
}

/** One live reading: icon, label and share, the value, one line of context, and
 * the shape of the last minute across the full card width. The line is what
 * turns a number into a reading rather than a statistic. */
export const MetricCard = ({
  label,
  value,
  hint,
  percent,
  series,
  seriesMin,
  seriesMax,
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
      'group relative flex min-h-[124px] cursor-grab flex-col overflow-hidden rounded-xl border border-border bg-paper p-3.5 shadow-card transition-[box-shadow,transform,border-color] duration-200 hover:-translate-y-0.5 hover:border-border-strong hover:shadow-raised active:cursor-grabbing',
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
    <div className="flex items-center gap-2">
      <span
        aria-hidden
        className="flex h-7 w-7 shrink-0 items-center justify-center rounded-md bg-accent-soft/70 text-accent ring-1 ring-accent/15 transition-colors group-hover:bg-accent group-hover:text-accent-fg"
      >
        {icon}
      </span>
      <span className="min-w-0 flex-1 truncate text-[12px] font-medium text-fg-muted">{label}</span>
      {percent != null && (
        <span className="shrink-0 rounded-md bg-list/70 px-1.5 py-0.5 text-[10px] font-medium text-fg-muted tabular-nums">
          {Math.round(percent)}%
        </span>
      )}
    </div>

    <div className="mt-2 truncate text-[23px] leading-tight font-semibold tracking-tight text-fg tabular-nums">
      {value}
    </div>
    {hint && <div className="mt-0.5 truncate text-[11px] text-fg-subtle tabular-nums">{hint}</div>}

    <Sparkline
      values={series ?? []}
      min={seriesMin}
      max={seriesMax}
      className="mt-auto h-8 w-full pt-2"
    />
  </div>
);
