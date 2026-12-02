import { useState } from 'react';
import { Database, FlaskConical, Pencil, Plus, ShieldCheck, Table2, Trash2 } from 'lucide-react';
import { toast } from 'sonner';
import { Button } from '@/shared/ui/Button';
import { Dialog } from '@/shared/ui/Dialog';
import { Spinner } from '@/shared/ui/Spinner';
import type {
  DatabaseConnection,
  DatabaseConnectionEngine,
  DatabaseConnectionInput,
} from '../../api/database.schema';
import { ConnectionBrowser } from '../ConnectionBrowser';
import {
  useDatabaseConnections,
  useDeleteDatabaseConnection,
  useSaveDatabaseConnection,
  useTestDatabaseConnection,
} from '../../api/useDatabases';

const ENGINE_LABEL: Record<DatabaseConnectionEngine, string> = {
  mysql: 'MySQL / MariaDB',
  postgres: 'PostgreSQL',
  mongodb: 'MongoDB',
};

const ENGINE_PORT: Record<DatabaseConnectionEngine, number> = {
  mysql: 3306,
  postgres: 5432,
  mongodb: 27017,
};

const errorText = (error: unknown) =>
  error instanceof Error ? error.message : 'The command failed';

/** Hosts, users and engines the user saved. The password goes to the OS
 * credential vault, so it is written here but never read back — editing shows a
 * blank field that means "keep the stored password". */
const ConnectionForm = ({
  connection,
  pending,
  onCancel,
  onSave,
}: {
  connection: DatabaseConnection | null;
  pending: boolean;
  onCancel: () => void;
  onSave: (input: DatabaseConnectionInput) => void;
}) => {
  const [engine, setEngine] = useState<DatabaseConnectionEngine>(connection?.engine ?? 'mysql');
  const [name, setName] = useState(connection?.name ?? '');
  const [host, setHost] = useState(connection?.host ?? '127.0.0.1');
  const [port, setPort] = useState(String(connection?.port ?? ENGINE_PORT.mysql));
  const [user, setUser] = useState(connection?.user ?? '');
  const [database, setDatabase] = useState(connection?.database ?? '');
  const [password, setPassword] = useState('');

  const submit = () => {
    onSave({
      id: connection?.id,
      name,
      engine,
      host,
      port: Number(port),
      user,
      database: database.trim() ? database.trim() : null,
      ...(password ? { password } : {}),
    });
  };

  const field =
    'w-full rounded-lg border border-border bg-paper px-2.5 py-1.5 text-sm text-fg outline-none focus-visible:ring-2 focus-visible:ring-accent';
  const label = 'text-xs font-medium text-fg-muted';

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onCancel();
      }}
      title={connection ? `Edit “${connection.name}”` : 'Save a database connection'}
      description="The password is stored in the Windows credential vault, never in the configuration file."
    >
      <div className="min-h-0 flex-1 space-y-3 overflow-auto">
        <label className="block space-y-1">
          <span className={label}>Name</span>
          <input
            className={field}
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder="Local MariaDB"
          />
        </label>

        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <label className="block space-y-1">
            <span className={label}>Engine</span>
            <select
              className={field}
              value={engine}
              onChange={(e) => {
                const next = e.target.value as DatabaseConnectionEngine;
                setEngine(next);
                if (port === String(ENGINE_PORT[engine])) setPort(String(ENGINE_PORT[next]));
              }}
            >
              {(Object.keys(ENGINE_LABEL) as DatabaseConnectionEngine[]).map((id) => (
                <option key={id} value={id}>
                  {ENGINE_LABEL[id]}
                </option>
              ))}
            </select>
          </label>
          <label className="block space-y-1">
            <span className={label}>Port</span>
            <input
              className={field}
              inputMode="numeric"
              value={port}
              onChange={(e) => setPort(e.target.value.replace(/[^0-9]/g, ''))}
            />
          </label>
        </div>

        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <label className="block space-y-1">
            <span className={label}>Host</span>
            <input className={field} value={host} onChange={(e) => setHost(e.target.value)} />
          </label>
          <label className="block space-y-1">
            <span className={label}>User</span>
            <input className={field} value={user} onChange={(e) => setUser(e.target.value)} />
          </label>
        </div>

        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <label className="block space-y-1">
            <span className={label}>Database (optional)</span>
            <input
              className={field}
              value={database}
              onChange={(e) => setDatabase(e.target.value)}
              placeholder={engine === 'postgres' ? 'postgres' : 'admin'}
            />
          </label>
          <label className="block space-y-1">
            <span className={label}>
              Password{' '}
              {connection?.hasPassword ? '(leave blank to keep the saved one)' : '(optional)'}
            </span>
            <input
              className={field}
              type="password"
              autoComplete="new-password"
              value={password}
              onChange={(e) => setPassword(e.target.value)}
            />
          </label>
        </div>
      </div>

      <div className="mt-4 flex items-center justify-end gap-2">
        <Button variant="ghost" size="sm" onClick={onCancel}>
          Cancel
        </Button>
        <Button
          size="sm"
          disabled={pending || !name.trim() || !host.trim() || !user.trim() || !port}
          onClick={submit}
        >
          {pending ? <Spinner /> : <ShieldCheck className="h-3.5 w-3.5" />}
          {pending ? 'Saving…' : 'Save connection'}
        </Button>
      </div>
    </Dialog>
  );
};

export const SavedConnections = () => {
  const connections = useDatabaseConnections();
  const save = useSaveDatabaseConnection();
  const remove = useDeleteDatabaseConnection();
  const test = useTestDatabaseConnection();
  const [editing, setEditing] = useState<DatabaseConnection | 'new' | null>(null);
  const [browsing, setBrowsing] = useState<DatabaseConnection | null>(null);
  const [testingId, setTestingId] = useState<string | null>(null);

  const runTest = (connection: DatabaseConnection) => {
    setTestingId(connection.id);
    test.mutate(connection.id, {
      onSuccess: (version) =>
        toast.success(`Connected to ${connection.name}`, {
          description: version || 'The server answered but reported no version.',
        }),
      onError: (error) =>
        toast.error(`Could not reach ${connection.name}`, {
          description: errorText(error),
        }),
      onSettled: () => setTestingId(null),
    });
  };

  const runDelete = (connection: DatabaseConnection) => {
    remove.mutate(connection.id, {
      onSuccess: () => toast.success(`Deleted ${connection.name}`),
      onError: (error) => {
        if (/cancel/i.test(errorText(error))) return;
        toast.error(errorText(error));
      },
    });
  };

  const rows = connections.data ?? [];

  return (
    <section className="space-y-3">
      <div className="flex items-baseline justify-between gap-3">
        <h2 className="flex items-center gap-2 text-sm font-semibold text-fg">
          <Database className="h-4 w-4 text-fg-subtle" aria-hidden />
          Saved connections
          <span className="font-normal text-fg-subtle">{rows.length}</span>
        </h2>
        <Button variant="secondary" size="sm" onClick={() => setEditing('new')}>
          <Plus className="h-3.5 w-3.5" />
          Add connection
        </Button>
      </div>

      <div className="overflow-hidden rounded-xl border border-border bg-paper">
        {connections.isPending ? (
          <div className="flex items-center gap-2 px-4 py-5 text-sm text-fg-muted">
            <Spinner /> Reading saved connections…
          </div>
        ) : connections.isError ? (
          <p className="px-4 py-5 text-sm text-danger">{errorText(connections.error)}</p>
        ) : rows.length === 0 ? (
          <p className="px-4 py-5 text-sm text-fg-muted">
            None yet. Save a host once and test it without retyping credentials — the password stays
            in the credential vault.
          </p>
        ) : (
          <ul className="divide-y divide-border">
            {rows.map((connection) => (
              <li
                key={connection.id}
                className="flex flex-wrap items-center justify-between gap-3 px-4 py-3 transition-colors hover:bg-list/30"
              >
                <div className="flex min-w-0 items-center gap-2.5">
                  <span
                    aria-hidden
                    className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-accent-2-soft text-accent-2 ring-1 ring-accent-2/15"
                  >
                    <Database className="h-4 w-4" />
                  </span>
                  <div className="min-w-0">
                    <p className="flex flex-wrap items-center gap-1.5 text-sm font-medium text-fg">
                      {connection.name}
                      <span className="rounded bg-list px-1.5 py-0.5 text-[10.5px] font-normal text-fg-muted">
                        {ENGINE_LABEL[connection.engine]}
                      </span>
                      {connection.hasPassword && (
                        <span
                          className="inline-flex items-center gap-1 rounded bg-running-soft px-1.5 py-0.5 text-[10.5px] font-normal text-running"
                          title="The password is stored in the Windows credential vault."
                        >
                          <ShieldCheck className="h-2.5 w-2.5" aria-hidden />
                          saved
                        </span>
                      )}
                    </p>
                    <p
                      className="truncate font-mono text-xs text-fg-subtle"
                      title={`${connection.user}@${connection.host}:${connection.port}`}
                    >
                      {connection.user}@{connection.host}:{connection.port}
                      {connection.database ? `/${connection.database}` : ''}
                    </p>
                  </div>
                </div>
                <div className="flex shrink-0 items-center gap-1">
                  {connection.engine === 'postgres' && (
                    <Button variant="ghost" size="sm" onClick={() => setBrowsing(connection)}>
                      <Table2 className="h-3.5 w-3.5" />
                      Browse
                    </Button>
                  )}
                  <Button
                    variant="ghost"
                    size="sm"
                    onClick={() => runTest(connection)}
                    disabled={testingId === connection.id || test.isPending}
                  >
                    {testingId === connection.id ? (
                      <Spinner />
                    ) : (
                      <FlaskConical className="h-3.5 w-3.5" />
                    )}
                    Test
                  </Button>
                  <Button variant="ghost" size="sm" onClick={() => setEditing(connection)}>
                    <Pencil className="h-3.5 w-3.5" />
                    Edit
                  </Button>
                  <Button
                    variant="ghost"
                    size="sm"
                    onClick={() => runDelete(connection)}
                    disabled={remove.isPending}
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                    Delete
                  </Button>
                </div>
              </li>
            ))}
          </ul>
        )}
      </div>

      {browsing && <ConnectionBrowser connection={browsing} onClose={() => setBrowsing(null)} />}

      {editing && (
        <ConnectionForm
          connection={editing === 'new' ? null : editing}
          pending={save.isPending}
          onCancel={() => setEditing(null)}
          onSave={(input) =>
            save.mutate(input, {
              onSuccess: (saved) => {
                setEditing(null);
                toast.success(`Saved ${saved.name}`);
              },
              onError: (error) => toast.error(errorText(error)),
            })
          }
        />
      )}
    </section>
  );
};
