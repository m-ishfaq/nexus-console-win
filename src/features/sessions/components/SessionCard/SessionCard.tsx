import { useState } from 'react';
import { ChevronDown, ChevronRight, Clock } from 'lucide-react';
import { formatDuration, formatRelative, formatTime } from '@/shared/lib/format';
import { useLiveUptime } from '@/features/sessions/hooks/useLiveUptime';
import { iconFor } from '@/features/services/components/ServiceCard';
import { cn } from '@/shared/lib/cn';
import type { Run } from '@/shared/state/sessionsSlice';

interface Props {
  formula: string;
  displayName: string;
  runs: Run[];
}

const runSecs = (run: Run, now: number) =>
  Math.max(0, Math.floor(((run.endMs ?? now) - run.startMs) / 1000));

/** One service's run history, sized for a grid column: identity and live state
 * on top, the total underneath, and the individual runs on demand. */
export const SessionCard = ({ formula, displayName, runs }: Props) => {
  const [open, setOpen] = useState(false);
  const liveUptime = useLiveUptime(formula);
  const now = Date.now();
  const totalSecs = runs.reduce((sum, r) => sum + runSecs(r, now), 0);
  const live = liveUptime !== null;
  const lastRun = runs.at(-1);
  const Icon = iconFor(formula);

  return (
    <div
      className={cn(
        'flex h-full flex-col rounded-xl border bg-paper shadow-card transition-[border-color,box-shadow] hover:border-border-strong hover:shadow-raised',
        live ? 'border-running/35' : 'border-border',
      )}
    >
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
        aria-label={`${displayName} session history`}
        className="flex flex-1 flex-col gap-3 p-4 text-left"
      >
        <div className="flex items-center gap-3">
          <div
            aria-hidden
            className={cn(
              'flex h-9 w-9 shrink-0 items-center justify-center rounded-lg ring-1',
              live
                ? 'bg-running-soft text-running ring-running/20'
                : 'bg-list text-fg-muted ring-border',
            )}
          >
            <Icon className="h-4 w-4" />
          </div>
          <div className="min-w-0 flex-1">
            <p className="truncate text-sm font-semibold text-fg" title={displayName}>
              {displayName}
            </p>
            <p className="text-[11px] text-fg-subtle tabular-nums">
              {runs.length} {runs.length === 1 ? 'run' : 'runs'}
              {lastRun && ` · last start ${formatRelative(lastRun.startMs, now)}`}
            </p>
          </div>
          {live ? (
            <span className="inline-flex shrink-0 items-center gap-1 rounded-full bg-running-soft px-2 py-0.5 text-[11px] font-medium text-running">
              <Clock className="h-3 w-3" />
              live {formatDuration(liveUptime)}
            </span>
          ) : (
            <span className="shrink-0 rounded-full bg-stopped-soft px-2 py-0.5 text-[11px] font-medium text-stopped">
              idle
            </span>
          )}
        </div>

        <div className="mt-auto flex items-end justify-between gap-2">
          <div className="min-w-0">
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

        {runs.length === 0 && (
          <p className="text-[11px] text-fg-subtle">
            Start it from Services and its first run appears here.
          </p>
        )}
      </button>

      {open && runs.length > 0 && (
        <div className="selectable max-h-56 overflow-auto border-t border-border px-4 py-2.5">
          <ol className="relative space-y-1.5 before:absolute before:top-1 before:bottom-1 before:left-[3px] before:w-px before:bg-border">
            {[...runs].reverse().map((r) => {
              const isLive = r.endMs === null;
              return (
                <li key={r.startMs} className="relative flex items-center gap-2.5 pl-3.5 text-xs">
                  <span
                    aria-hidden
                    className={cn(
                      'absolute left-0 h-[7px] w-[7px] rounded-full ring-2 ring-paper',
                      isLive ? 'bg-running-dot' : 'bg-stopped-dot',
                    )}
                  />
                  <span className="min-w-0 flex-1 truncate text-fg-muted tabular-nums">
                    {formatTime(r.startMs)} → {r.endMs ? formatTime(r.endMs) : 'now'}
                  </span>
                  <span
                    className={cn(
                      'shrink-0 rounded px-1.5 py-0.5 tabular-nums',
                      isLive ? 'bg-running-soft text-running' : 'bg-list text-fg-subtle',
                    )}
                  >
                    {formatDuration(runSecs(r, now))}
                  </span>
                </li>
              );
            })}
          </ol>
        </div>
      )}
    </div>
  );
};
