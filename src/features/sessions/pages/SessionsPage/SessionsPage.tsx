import { useMemo } from 'react';
import { Clock } from 'lucide-react';
import { useAppDispatch, useAppSelector } from '@/shared/state/hooks';
import { clearAllSessions } from '@/shared/state/sessionsSlice';
import { setCardOrder } from '@/shared/state/settingsSlice';
import { useReconciledServices } from '@/shared/brew';
// Deep import — the services barrel re-exports ServicesPage and would chain it
// into this chunk (defeats the per-tab lazy split).
import { applyCardOrder } from '@/features/services/pages/ServicesPage/cardOrder';
import { useDragReorder } from '@/shared/lib/useDragReorder';
import { cn } from '@/shared/lib/cn';
import { Button } from '@/shared/ui/Button';
import { EmptyState } from '@/shared/ui/EmptyState';
import { SessionCard } from '@/features/sessions/components/SessionCard';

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

  const totalRuns = Object.values(runs).reduce((sum, list) => sum + list.length, 0);
  const liveCount = ordered.filter((s) => (runs[s.formula] ?? []).some((r) => !r.endMs)).length;

  return (
    <div className="flex h-full flex-col">
      <header className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper/50 px-6 py-4 backdrop-blur-xl">
        <div>
          <h1 className="text-lg font-semibold tracking-tight text-fg">Sessions</h1>
          <p className="text-sm text-fg-muted">
            How long each service has run
            {!hasRuns && ' — nothing recorded yet in this session'}
          </p>
        </div>
        {hasRuns && (
          <Button variant="secondary" size="sm" onClick={() => dispatch(clearAllSessions())}>
            Clear all
          </Button>
        )}
      </header>

      <div className="min-h-0 flex-1 overflow-auto p-6">
        <div className="mb-4 flex flex-wrap items-center gap-x-6 gap-y-1 text-xs text-fg-muted">
          <span className="tabular-nums">
            <span className="font-semibold text-fg">{ordered.length}</span> services tracked
          </span>
          <span className="tabular-nums">
            <span className="font-semibold text-fg">{liveCount}</span> running now
          </span>
          <span className="tabular-nums">
            <span className="font-semibold text-fg">{totalRuns}</span> runs recorded
          </span>
          <span className="text-fg-subtle">
            Recorded while Nexus Console is open; live uptime comes from the process.
            {ordered.length > 1 && ' Drag a card to reorder.'}
          </span>
        </div>

        {ordered.length === 0 ? (
          <EmptyState
            icon={<Clock className="h-8 w-8" />}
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
