import { Database } from 'lucide-react';
import { StatusChip } from '@/shared/ui/StatusChip';
import { cn } from '@/shared/lib/cn';
import type { DatabaseServer } from '../../api/database.schema';

/** One database server: engine, state, version and port. Its databases live in
 * the unified list below, so this card only reports the engine itself. */
export const ServerCard = ({ server }: { server: DatabaseServer }) => {
  const total = server.databases.length;

  return (
    <section className="flex flex-col rounded-xl border border-border bg-paper p-4 shadow-card transition-[border-color,box-shadow] hover:border-border-strong hover:shadow-raised">
      <header className="flex items-start justify-between gap-3">
        <div className="flex min-w-0 items-start gap-2.5">
          <span
            aria-hidden
            className={cn(
              'flex h-9 w-9 shrink-0 items-center justify-center rounded-lg ring-1',
              server.running
                ? 'bg-running-soft text-running ring-running/20'
                : 'bg-list text-fg-muted ring-border',
            )}
          >
            <Database className="h-4 w-4" />
          </span>
          <div className="min-w-0">
            <h2 className="truncate text-sm font-semibold text-fg">{server.label}</h2>
            <p className="truncate font-mono text-[11px] text-fg-subtle tabular-nums">
              {server.version ? `v${server.version}` : 'version unknown'} · :{server.port}
            </p>
          </div>
        </div>
        <StatusChip status={server.running ? 'running' : 'stopped'} />
      </header>

      <div className="mt-3 flex flex-wrap items-center gap-1.5 text-[10.5px] text-fg-subtle tabular-nums">
        <span className="rounded bg-list px-1.5 py-0.5">
          {total} database{total === 1 ? '' : 's'}
        </span>
        <span className="rounded bg-list px-1.5 py-0.5">localhost:{server.port}</span>
      </div>

      {server.error && (
        <p className="mt-2 text-[11px] leading-snug text-fg-muted">{server.error}</p>
      )}
    </section>
  );
};
