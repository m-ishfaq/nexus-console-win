import { cn } from '@/shared/lib/cn';
import { Sparkline } from '../Sparkline';

interface MetricCardProps {
  label: string;
  value: string;
  hint?: string;
  /** 0–100, shown as a plain readout in the card's top-right corner. */
  percent?: number | null;
  /** Recent samples, oldest first. Omit while the first poll is in flight. */
  series?: number[];
  /** Fixed chart bounds for a metric that really has them (0–100 for a percent). */
  seriesMin?: number;
  seriesMax?: number;
  /** Drag state + handlers, wired by the Dashboard so the order can persist. */
  isDragging?: boolean;
  isOver?: boolean;
  onDragStart?: () => void;
  onDragOver?: () => void;
  onDrop?: () => void;
  onDragEnd?: () => void;
}

/** One live reading as a flat cell in the vitals strip: label, value, one line
 * of context and the shape of the last minute. No icon chip, no badge, no
 * hover lift — the reading itself is the only thing that moves. */
export const MetricCard = ({
  label,
  value,
  hint,
  percent,
  series,
  seriesMin,
  seriesMax,
  isDragging = false,
  isOver = false,
  onDragStart,
  onDragOver,
  onDrop,
  onDragEnd,
}: MetricCardProps) => (
  <div
    className={cn(
      'group relative flex min-h-[112px] cursor-grab flex-col bg-paper p-3.5 transition-colors duration-150 hover:bg-list/30 active:cursor-grabbing',
      isDragging && 'opacity-40',
      isOver && !isDragging && 'bg-accent-soft/40 ring-1 ring-accent ring-inset',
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
    <div className="flex items-baseline justify-between gap-2">
      <span className="min-w-0 truncate text-[11.5px] font-medium text-fg-muted">{label}</span>
      {percent != null && (
        <span className="shrink-0 text-[11px] text-fg-subtle tabular-nums">
          {Math.round(percent)}%
        </span>
      )}
    </div>

    <div className="mt-1.5 truncate text-[22px] leading-none font-semibold tracking-tight text-fg tabular-nums">
      {value}
    </div>
    {hint && <div className="mt-1 truncate text-[11px] text-fg-subtle tabular-nums">{hint}</div>}

    <Sparkline
      values={series ?? []}
      min={seriesMin}
      max={seriesMax}
      className="mt-auto h-7 w-full pt-2"
    />
  </div>
);
