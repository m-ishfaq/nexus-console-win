import { useMemo } from 'react';
import { Activity, Clock, History } from 'lucide-react';
import { useAppDispatch, useAppSelector } from '@/shared/state/hooks';
import { clearAllSessions } from '@/shared/state/sessionsSlice';
import { setCardOrder } from '@/shared/state/settingsSlice';
import { useReconciledServices } from '@/shared/brew';
// Deep import — the services barrel re-exports ServicesPage and would chain it
// into this chunk (defeats the per-tab lazy split).
import { applyCardOrder } from '@/features/services/pages/ServicesPage/cardOrder';
import { useDragReorder } from '@/shared/lib/useDragReorder';
import { formatDuration } from '@/shared/lib/format';
import { cn } from '@/shared/lib/cn';
import { Button } from '@/shared/ui/Button';
import { EmptyState } from '@/shared/ui/EmptyState';
import { SessionCard } from '@/features/sessions/components/SessionCard';

const statCard = 'rounded-lg border border-border/70 bg-list/30 px-2.5 py-1';

export const SessionsPage = () => {
  const { services } = useReconciledServices();
  const runs = useAppSelector((s) => s.sessions.runs);
  const cardOrder = useAppSelector((s) => s.settings.cardOrder);
  const dispatch = useAppDispatch();
  const hasRuns = Object.values(runs).some((r) => r.length > 0);

  // Shares the dashboard's card order — reordering here reflects there and back.
  const ordered = useMemo(() => applyCardOrder(services, cardOrder), [services, cardOrder]);
  const { dragId, overId, getItemProps } = useDragReorder(
    ordered.map((s) => s.formula),
    (next) => dispatch(setCardOrder(next)),
  );

  const now = Date.now();
  const totalRuns = Object.values(runs).reduce((sum, list) => sum + list.length, 0);
  const liveCount = ordered.filter((s) => (runs[s.formula] ?? []).some((r) => !r.endMs)).length;
  const totalSecs = ordered.reduce(
    (sum, s) =>
      sum +
      (runs[s.formula] ?? []).reduce(
        (acc, r) => acc + Math.floor(((r.endMs ?? now) - r.startMs) / 1000),
        0,
      ),
    0,
  );

  return (
    <div className="flex h-full flex-col">
      <header className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper/50 px-6 py-4 backdrop-blur-xl">
        <div className="flex min-w-0 items-center gap-3">
          <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-accent-soft text-accent shadow-xs">
            <Clock className="h-5 w-5" aria-hidden />
          </span>
          <div className="min-w-0">
            <h1 className="text-lg font-semibold tracking-tight text-fg">Sessions</h1>
            <p className="truncate text-sm text-fg-muted tabular-nums">
              How long each service has run · {ordered.length} tracked · {liveCount} running now
              {!hasRuns && ' · nothing recorded yet'}
            </p>
          </div>
        </div>
        {hasRuns && (
          <Button variant="secondary" size="sm" onClick={() => dispatch(clearAllSessions())}>
            Clear all
          </Button>
        )}
      </header>

      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper px-6 py-2.5">
        <dl className="flex flex-wrap items-center gap-1.5">
          <div className={cn(statCard, 'flex items-baseline gap-1.5')}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Tracked
            </dt>
            <dd className="text-sm font-semibold text-fg tabular-nums">{ordered.length}</dd>
          </div>
          <div className={cn(statCard, 'flex items-baseline gap-1.5')}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Running now
            </dt>
            <dd className="text-sm font-semibold text-running tabular-nums">{liveCount}</dd>
          </div>
          <div className={cn(statCard, 'flex items-baseline gap-1.5')}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Runs
            </dt>
            <dd className="text-sm font-semibold text-fg tabular-nums">{totalRuns}</dd>
          </div>
          <div className={cn(statCard, 'flex items-baseline gap-1.5')}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Total uptime
            </dt>
            <dd className="text-sm font-semibold text-accent tabular-nums">
              {formatDuration(totalSecs)}
            </dd>
          </div>
        </dl>
        <p className="hidden text-[11px] text-fg-subtle lg:block">
          <Activity className="mr-1 inline h-3 w-3" aria-hidden />
          Recorded while Nexus Console is open · live uptime comes from the process
          {ordered.length > 1 && ' · drag a card to reorder'}
        </p>
      </div>

      <div className="min-h-0 flex-1 overflow-auto p-6">
        {ordered.length === 0 ? (
          <EmptyState
            icon={<History className="h-8 w-8" />}
            title="No services"
            description="Add a service to start tracking sessions."
          />
        ) : (
          <div className="grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-3">
            {ordered.map((s, i) => (
              <div
                key={s.formula}
                {...getItemProps(i, s.formula)}
                className={cn(
                  'cursor-grab transition active:cursor-grabbing',
                  dragId === s.formula && 'opacity-40',
                  overId === s.formula && dragId !== s.formula && 'rounded-xl ring-2 ring-accent',
                )}
              >
                <SessionCard
                  formula={s.formula}
                  displayName={s.displayName}
                  runs={runs[s.formula] ?? []}
                />
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
};
