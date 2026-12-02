import { useState } from 'react';
import { Table2 } from 'lucide-react';
import { Dialog } from '@/shared/ui/Dialog';
import { Spinner } from '@/shared/ui/Spinner';
import type { DatabaseConnection } from '../../api/database.schema';
import {
  useConnectionDatabases,
  useConnectionRows,
  useConnectionTables,
} from '../../api/useDatabases';
import { RowsTable } from '../RowsTable';

const errorText = (error: unknown) =>
  error instanceof Error ? error.message : 'Could not read this database';

/** Read-only browser for a saved PostgreSQL connection: pick a database, a table
 * in the public schema, then preview its rows. Nothing here writes, and the
 * password never leaves Rust. */
export const ConnectionBrowser = ({
  connection,
  onClose,
}: {
  connection: DatabaseConnection;
  onClose: () => void;
}) => {
  const databases = useConnectionDatabases(connection.id);
  const listed = databases.data ?? [];
  const preferred =
    connection.database && listed.includes(connection.database)
      ? connection.database
      : (listed[0] ?? connection.database ?? 'postgres');
  const [picked, setPicked] = useState<string | null>(null);
  const database = picked ?? preferred;
  const tables = useConnectionTables(connection.id, database);
  const [table, setTable] = useState<string | null>(null);
  const rows = useConnectionRows(connection.id, database, table);

  const selectClass =
    'rounded-md border border-border bg-paper px-2 py-1 text-xs text-fg focus-visible:ring-2 focus-visible:ring-accent focus-visible:outline-none';

  return (
    <Dialog
      open
      size="xl"
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={`Browse “${connection.name}”`}
      description="Read-only. Tables come from the public schema; the password stays in the credential vault."
    >
      <div className="flex min-h-0 flex-1 flex-col gap-3">
        <div className="flex flex-wrap items-center gap-2">
          <label className="text-xs font-medium text-fg-muted" htmlFor="connection-database">
            Database
          </label>
          <select
            id="connection-database"
            className={selectClass}
            value={database}
            onChange={(event) => {
              setPicked(event.target.value);
              setTable(null);
            }}
          >
            {(listed.length > 0 ? listed : [database]).map((name) => (
              <option key={name} value={name}>
                {name}
              </option>
            ))}
          </select>
          <span className="text-xs text-fg-subtle tabular-nums">
            {tables.isPending
              ? 'Reading tables…'
              : `${tables.data?.length ?? 0} table${tables.data?.length === 1 ? '' : 's'}`}
          </span>
          {databases.isError && (
            <span className="text-xs text-danger">{errorText(databases.error)}</span>
          )}
        </div>

        <div className="grid min-h-0 flex-1 grid-cols-1 gap-3 sm:grid-cols-[15rem_1fr]">
          <div className="min-h-0 overflow-auto rounded-lg border border-border bg-paper">
            {tables.isPending ? (
              <p className="flex items-center gap-2 px-3 py-4 text-sm text-fg-muted">
                <Spinner /> Reading tables…
              </p>
            ) : tables.isError ? (
              <p className="px-3 py-4 text-sm text-danger">{errorText(tables.error)}</p>
            ) : (tables.data ?? []).length === 0 ? (
              <p className="px-3 py-4 text-sm text-fg-muted">
                No tables in the public schema of {database}.
              </p>
            ) : (
              <ul className="divide-y divide-border">
                {(tables.data ?? []).map((entry) => (
                  <li key={entry.name}>
                    <button
                      type="button"
                      onClick={() => setTable(entry.name)}
                      className={`flex w-full items-center gap-2 px-3 py-2 text-left text-sm transition-colors hover:bg-list ${
                        table === entry.name ? 'bg-accent-soft text-fg' : 'text-fg-muted'
                      }`}
                    >
                      <Table2 className="h-3.5 w-3.5 shrink-0 text-fg-subtle" aria-hidden />
                      <span className="truncate font-mono text-xs">{entry.name}</span>
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </div>

          <div className="min-h-0 overflow-auto rounded-lg border border-border bg-paper">
            {table ? (
              <RowsTable
                data={rows.data}
                table={table}
                loading={rows.isPending}
                error={rows.error}
              />
            ) : (
              <p className="px-3 py-4 text-sm text-fg-muted">
                Choose a table to preview its first rows.
              </p>
            )}
          </div>
        </div>
      </div>
    </Dialog>
  );
};
