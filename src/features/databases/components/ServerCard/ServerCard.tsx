import { Database } from 'lucide-react';
import { StatusChip } from '@/shared/ui/StatusChip';
import type { DatabaseServer } from '../../api/database.schema';

/** One database server: engine, state, version and port. Its databases live in
 * the unified list below, so this card only reports the engine itself. */
export const ServerCard = ({ server }: { server: DatabaseServer }) => {
  const total = server.databases.length;

  return (
    <section className="flex flex-col rounded-xl border border-border bg-paper">
      <header className="flex items-start justify-between gap-3 px-4 py-3">
        <div className="min-w-0">
          <h2 className="flex items-center gap-2 text-sm font-semibold text-fg">
            <Database className="h-4 w-4 text-fg-subtle" />
            {server.label}
          </h2>
          <p className="mt-0.5 text-xs text-fg-muted tabular-nums">
            {server.version ? `v${server.version}` : 'version unknown'} · port {server.port}
            {total > 0 && ` · ${total} database${total === 1 ? '' : 's'}`}
          </p>
        </div>
        <StatusChip status={server.running ? 'running' : 'stopped'} />
      </header>

      {server.error && <p className="px-4 pb-3 text-xs text-fg-muted">{server.error}</p>}
    </section>
  );
};
