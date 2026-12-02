import { useState } from 'react';
import { ChevronDown, ChevronRight, Clock } from 'lucide-react';
import { formatDuration, formatTime } from '@/shared/lib/format';
import { useLiveUptime } from '@/features/sessions/hooks/useLiveUptime';
import { iconFor } from '@/features/services/components/ServiceCard';
import type { Run } from '@/shared/state/sessionsSlice';

interface Props {
  formula: string;
  displayName: string;
  runs: Run[];
}

/** One service's run history, sized for a grid column: identity and live state
 * on top, the total underneath, and the individual runs on demand. */
export const SessionCard = ({ formula, displayName, runs }: Props) => {
  const [open, setOpen] = useState(false);
  const liveUptime = useLiveUptime(formula);
  const now = Date.now();
  const totalSecs = Math.floor(
    runs.reduce((sum, r) => sum + ((r.endMs ?? now) - r.startMs), 0) / 1000,
  );
  const Icon = iconFor(formula);

  return (
    <div className="flex h-full flex-col rounded-xl border border-border bg-paper shadow-card transition-[border-color,box-shadow] hover:border-border-strong hover:shadow-raised">
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
        className="flex flex-1 flex-col gap-3 p-4 text-left"
      >
        <div className="flex items-center gap-3">
          <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-list text-fg-muted">
            <Icon className="h-4 w-4" />
          </div>
          <div className="min-w-0 flex-1">
            <p className="truncate text-sm font-semibold text-fg" title={displayName}>
              {displayName}
            </p>
            <p className="text-[11px] text-fg-subtle tabular-nums">
              {runs.length} {runs.length === 1 ? 'run' : 'runs'}
            </p>
          </div>
          {liveUptime !== null && (
            <span className="inline-flex shrink-0 items-center gap-1 rounded-full bg-running-soft px-2 py-0.5 text-[11px] text-running">
              <Clock className="h-3 w-3" />
              up {formatDuration(liveUptime)}
            </span>
          )}
        </div>

        <div className="mt-auto flex items-end justify-between gap-2">
          <div>
            <div className="text-xl leading-7 font-semibold text-fg tabular-nums">
              {formatDuration(totalSecs)}
            </div>
            <div className="text-[11px] text-fg-subtle">total uptime</div>
          </div>
          {runs.length > 0 &&
            (open ? (
              <ChevronDown className="h-4 w-4 shrink-0 text-fg-subtle" />
            ) : (
              <ChevronRight className="h-4 w-4 shrink-0 text-fg-subtle" />
            ))}
        </div>
      </button>

      {open && runs.length > 0 && (
        <div className="selectable max-h-56 overflow-auto border-t border-border px-4 py-2">
          {[...runs].reverse().map((r) => (
            <div
              key={r.startMs}
              className="flex items-center justify-between gap-3 py-1 text-xs text-fg-muted tabular-nums"
            >
              <span className="truncate">
                {formatTime(r.startMs)} → {r.endMs ? formatTime(r.endMs) : 'now'}
              </span>
              <span className="shrink-0">
                {formatDuration(Math.floor(((r.endMs ?? now) - r.startMs) / 1000))}
              </span>
            </div>
          ))}
        </div>
      )}
    </div>
  );
};
