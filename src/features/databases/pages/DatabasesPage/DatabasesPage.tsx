import { useState } from 'react';
import { DatabaseZap, RefreshCw, Search } from 'lucide-react';
import { Button } from '@/shared/ui/Button';
import { Spinner } from '@/shared/ui/Spinner';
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
  const canCreate = serversList.some((server) => server.id === 'mysql' && server.running);
  const pending = servers.isPending || databases.isPending;
  const fetching = servers.isFetching || databases.isFetching;

  return (
    <div className="flex h-full flex-col">
      <header className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper/50 px-6 py-4 backdrop-blur-xl">
        <div>
          <h1 className="text-lg font-semibold tracking-tight text-fg">Databases</h1>
          <p className="text-sm text-fg-muted tabular-nums">
            {pending
              ? 'Scanning for databases…'
              : `${all.length} database${all.length === 1 ? '' : 's'} · ${runningServers} server${
                  runningServers === 1 ? '' : 's'
                } running`}
          </p>
        </div>
        <div className="flex items-center gap-2">
          <label className="flex items-center gap-2 rounded-lg border border-border bg-paper px-3 py-1.5">
            <Search className="h-3.5 w-3.5 text-fg-subtle" />
            <input
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              placeholder="Filter by name, type or path"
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
            <RefreshCw className={`h-3.5 w-3.5 ${fetching ? 'animate-spin' : ''}`} />
            Refresh
          </Button>
        </div>
      </header>

      <div className="min-h-0 flex-1 space-y-6 overflow-auto p-6">
        <section className="space-y-3">
          <h2 className="text-sm font-semibold text-fg">Servers</h2>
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
            <h2 className="text-sm font-semibold text-fg">
              All databases
              <span className="ml-2 font-normal text-fg-subtle">
                {rows.length} of {all.length}
              </span>
            </h2>
            <p className="text-xs text-fg-subtle">
              Click a database to browse its tables and run SQL against it
            </p>
          </div>

          <div className="overflow-hidden rounded-xl border border-border bg-paper">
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
