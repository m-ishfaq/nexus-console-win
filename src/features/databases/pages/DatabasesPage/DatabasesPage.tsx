import { useState } from 'react';
import { DatabaseZap, HardDrive, RefreshCw, Search, Server } from 'lucide-react';
import { Button } from '@/shared/ui/Button';
import { Spinner } from '@/shared/ui/Spinner';
import { cn } from '@/shared/lib/cn';
import { ServerCard } from '../../components/ServerCard';
import { DatabaseList } from '../../components/DatabaseList';
import { DatabaseBrowser } from '../../components/DatabaseBrowser';
import { CreateDatabaseDialog } from '../../components/CreateDatabaseDialog';
import { SavedConnections } from '../../components/SavedConnections';
import { databaseEntries } from '../../lib/databaseEntries';
import { useDatabases, useDatabaseServers } from '../../api/useDatabases';

/** Databases: every database on this machine in one list — SQLite files and
 * databases inside the local MySQL/MongoDB/PostgreSQL servers. Clicking one
 * opens it in place: tables on the left, rows and a SQL console on the right. */
export const DatabasesPage = () => {
  const servers = useDatabaseServers();
  const databases = useDatabases();
  const [selectedKey, setSelectedKey] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [query, setQuery] = useState('');

  const serversList = servers.data ?? [];
  const all = databaseEntries(serversList, databases.data ?? []);
  const needle = query.trim().toLowerCase();
  const rows = needle
    ? all.filter(
        (entry) =>
          entry.name.toLowerCase().includes(needle) ||
          entry.engine.toLowerCase().includes(needle) ||
          entry.source.toLowerCase().includes(needle),
      )
    : all;

  const active = rows.find((entry) => entry.key === selectedKey) ?? null;
  const runningServers = serversList.filter((server) => server.running).length;
  const sqliteCount = all.filter((entry) => entry.engine === 'SQLite').length;
  const engineCount = new Set(all.map((entry) => entry.engine)).size;
  const canCreate = serversList.some((server) => server.id === 'mysql' && server.running);
  const pending = servers.isPending || databases.isPending;
  const fetching = servers.isFetching || databases.isFetching;

  return (
    <div className="flex h-full flex-col">
      <header className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper/50 px-6 py-4 backdrop-blur-xl">
        <div className="flex min-w-0 items-center gap-3">
          <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-accent-2-soft text-accent-2 shadow-xs">
            <DatabaseZap className="h-5 w-5" aria-hidden />
          </span>
          <div className="min-w-0">
            <h1 className="text-lg font-semibold tracking-tight text-fg">Databases</h1>
            <p className="truncate text-sm text-fg-muted tabular-nums">
              {pending
                ? 'Scanning for databases…'
                : `${all.length} database${all.length === 1 ? '' : 's'} · ${runningServers} server${
                    runningServers === 1 ? '' : 's'
                  } running`}
            </p>
          </div>
        </div>
        <div className="flex items-center gap-2">
          <label className="flex h-9 items-center gap-2 rounded-md border border-border bg-paper px-2.5 focus-within:border-accent/60">
            <Search className="h-4 w-4 shrink-0 text-fg-subtle" />
            <input
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              placeholder="Filter by name, type or path"
              aria-label="Filter databases"
              data-nx-page-search
              className="w-56 bg-transparent text-sm text-fg outline-none placeholder:text-fg-subtle"
            />
          </label>
          {canCreate && (
            <Button variant="secondary" size="sm" onClick={() => setCreating(true)}>
              <DatabaseZap className="h-3.5 w-3.5" />
              New database
            </Button>
          )}
          <Button
            variant="secondary"
            size="sm"
            onClick={() => {
              void servers.refetch();
              void databases.refetch();
            }}
            disabled={fetching}
          >
            <RefreshCw className={cn('h-3.5 w-3.5', fetching && 'animate-spin')} />
            Refresh
          </Button>
        </div>
      </header>

      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper px-6 py-2.5">
        <dl className="flex flex-wrap items-center gap-1.5">
          <div className="flex items-baseline gap-1.5 rounded-lg border border-border/70 bg-list/30 px-2.5 py-1">
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Databases
            </dt>
            <dd className="text-sm font-semibold text-fg tabular-nums">{all.length}</dd>
          </div>
          <div className="flex items-baseline gap-1.5 rounded-lg border border-border/70 bg-list/30 px-2.5 py-1">
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Servers
            </dt>
            <dd className="text-sm font-semibold text-fg tabular-nums">
              {runningServers}
              <span className="text-fg-subtle">/{serversList.length}</span>
            </dd>
          </div>
          <div className="flex items-baseline gap-1.5 rounded-lg border border-border/70 bg-list/30 px-2.5 py-1">
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Engines
            </dt>
            <dd className="text-sm font-semibold text-accent-2 tabular-nums">{engineCount}</dd>
          </div>
          <div className="flex items-baseline gap-1.5 rounded-lg border border-border/70 bg-list/30 px-2.5 py-1">
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              SQLite
            </dt>
            <dd className="text-sm font-semibold text-fg tabular-nums">{sqliteCount}</dd>
          </div>
        </dl>
        <p className="hidden text-[11px] text-fg-subtle lg:block">
          Scans AppData, LocalAppData and your home folders — no server is started from here.
        </p>
      </div>

      <div className="min-h-0 flex-1 space-y-6 overflow-auto p-6">
        <section className="space-y-3">
          <div className="flex items-baseline justify-between gap-3">
            <h2 className="flex items-center gap-2 text-sm font-semibold text-fg">
              <Server className="h-4 w-4 text-fg-subtle" aria-hidden />
              Servers
            </h2>
            <p className="text-xs text-fg-subtle tabular-nums">
              {runningServers} running · {serversList.length} detected
            </p>
          </div>
          {servers.isPending ? (
            <div className="flex items-center gap-2 rounded-xl border border-border bg-paper px-4 py-6 text-sm text-fg-muted">
              <Spinner /> Checking MySQL, MongoDB and PostgreSQL…
            </div>
          ) : servers.isError ? (
            <p className="rounded-xl border border-border bg-paper px-4 py-6 text-sm text-danger">
              {servers.error instanceof Error
                ? servers.error.message
                : 'Could not check database servers'}
            </p>
          ) : serversList.length === 0 ? (
            <p className="rounded-xl border border-border bg-paper px-4 py-6 text-sm text-fg-muted">
              No database server client was found on PATH and nothing is listening on 3306, 27017 or
              5432.
            </p>
          ) : (
            <div className="grid grid-cols-1 gap-4 lg:grid-cols-2 xl:grid-cols-3">
              {serversList.map((server) => (
                <ServerCard key={server.id} server={server} />
              ))}
            </div>
          )}
        </section>

        <SavedConnections />

        <section className="space-y-3">
          <div className="flex items-baseline justify-between gap-3">
            <h2 className="flex items-center gap-2 text-sm font-semibold text-fg">
              <HardDrive className="h-4 w-4 text-fg-subtle" aria-hidden />
              All databases
              <span className="font-normal text-fg-subtle tabular-nums">
                {rows.length} of {all.length}
              </span>
            </h2>
            <p className="text-xs text-fg-subtle">
              Click a database to browse its tables and run SQL against it
            </p>
          </div>

          <div className="overflow-hidden rounded-xl border border-border bg-paper shadow-card">
            {pending ? (
              <div className="flex items-center gap-2 px-4 py-6 text-sm text-fg-muted">
                <Spinner /> Scanning for SQLite files…
              </div>
            ) : databases.isError ? (
              <p className="px-4 py-6 text-sm text-danger">
                {databases.error instanceof Error
                  ? databases.error.message
                  : 'Could not scan for databases'}
              </p>
            ) : (
              <DatabaseList
                rows={rows}
                selected={active?.key ?? null}
                onSelect={(entry) => setSelectedKey(entry.key)}
                emptyTitle={needle ? 'No matches' : 'No databases found'}
                emptyDescription={
                  needle
                    ? 'No database name, type or path contains that text.'
                    : 'No SQLite files were found in your AppData, LocalAppData or home folders, and no local server reported a database.'
                }
              />
            )}
          </div>
        </section>
      </div>

      <DatabaseBrowser
        key={active?.key ?? 'none'}
        selection={active?.selection ?? null}
        onClose={() => setSelectedKey(null)}
      />
      <CreateDatabaseDialog
        servers={serversList}
        open={creating}
        onClose={() => setCreating(false)}
      />
    </div>
  );
};
