import { useState } from 'react';
import { DatabaseZap } from 'lucide-react';
import { Button } from '@/shared/ui/Button';
import { Dialog } from '@/shared/ui/Dialog';
import { Spinner } from '@/shared/ui/Spinner';
import { useRunSql } from '../../api/useDatabases';
import type { DatabaseServer } from '../../api/database.schema';

const NAME = /^[A-Za-z0-9_$]{1,64}$/;

/** CREATE DATABASE for a local MySQL/MariaDB server — the one thing phpMyAdmin
 * is usually opened for. Identifiers are validated here and backticked in the
 * statement, so a typed name can never escape the query. */
export const CreateDatabaseDialog = ({
  servers,
  open,
  onClose,
}: {
  servers: DatabaseServer[];
  open: boolean;
  onClose: () => void;
}) => {
  const [name, setName] = useState('');
  const run = useRunSql();

  const candidates = servers.filter((server) => server.id === 'mysql' && server.running);
  const server = candidates[0];
  const trimmed = name.trim();
  const valid = NAME.test(trimmed);
  const error = run.error instanceof Error ? run.error.message : null;

  const close = () => {
    setName('');
    run.reset();
    onClose();
  };

  const submit = () => {
    if (!valid || !server) return;
    run.mutate(
      {
        target: { kind: 'server', serverId: server.id, database: '' },
        sql: `CREATE DATABASE \`${trimmed}\``,
      },
      { onSuccess: close },
    );
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!next) close();
      }}
      title="New database"
      description={
        candidates.length > 0
          ? `${server?.label ?? 'MySQL'} · localhost:${server?.port ?? '—'}`
          : 'No running MySQL server found'
      }
    >
      <div className="space-y-3">
        <label className="block space-y-1">
          <span className="text-xs font-medium text-fg-muted">Database name</span>
          <input
            value={name}
            onChange={(event) => setName(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === 'Enter') submit();
            }}
            spellCheck={false}
            placeholder="my_new_db"
            className="h-9 w-full rounded-md border border-border bg-canvas px-3 font-mono text-sm text-fg placeholder:text-fg-subtle focus:ring-2 focus:ring-accent focus:outline-none"
          />
          <span className="block text-[11px] text-fg-subtle">
            Letters, digits, underscore and $ — up to 64 characters.
          </span>
        </label>

        {error && (
          <p className="rounded-lg border border-danger/30 bg-danger-soft px-3 py-2 text-xs text-danger">
            {error}
          </p>
        )}

        <div className="flex justify-end gap-2">
          <Button variant="secondary" size="sm" onClick={close}>
            Cancel
          </Button>
          <Button size="sm" onClick={submit} disabled={!valid || !server || run.isPending}>
            {run.isPending ? (
              <Spinner className="h-3.5 w-3.5" />
            ) : (
              <DatabaseZap className="h-3.5 w-3.5" />
            )}
            Create
          </Button>
        </div>
      </div>
    </Dialog>
  );
};
