import { useState, type ReactNode } from 'react';
import { Check, Copy, KeyRound, Link2 } from 'lucide-react';
import { Button } from '@/shared/ui/Button';
import { Spinner } from '@/shared/ui/Spinner';
import type { TableSchema } from '../../api/database.schema';

const Section = ({
  title,
  count,
  children,
}: {
  title: string;
  count?: number;
  children: ReactNode;
}) => (
  <section className="overflow-hidden rounded-lg border border-border">
    <header className="flex items-center gap-2 border-b border-border bg-list/40 px-3 py-1.5">
      <h3 className="text-xs font-semibold text-fg">{title}</h3>
      {count != null && <span className="text-[11px] text-fg-subtle tabular-nums">{count}</span>}
    </header>
    {children}
  </section>
);

const thCls = 'px-3 py-1.5 text-left text-[11px] font-medium text-fg-subtle';
const tdCls = 'px-3 py-1.5 align-top text-xs text-fg';

const CopyButton = ({ value, label }: { value: string; label: string }) => {
  const [copied, setCopied] = useState(false);
  return (
    <Button
      variant="ghost"
      size="sm"
      className="h-6 px-1.5 text-[11px]"
      onClick={() => {
        void navigator.clipboard.writeText(value).then(() => {
          setCopied(true);
          window.setTimeout(() => setCopied(false), 1_500);
        });
      }}
    >
      {copied ? <Check className="h-3 w-3" /> : <Copy className="h-3 w-3" />}
      {copied ? 'Copied' : `Copy ${label}`}
    </Button>
  );
};

/** Schema structure of one table: columns with their types and keys, indexes,
 * foreign keys, engine facts and the CREATE statement — read-only, exactly as
 * the engine describes it. */
export const SchemaPanel = ({
  schema,
  loading,
  error,
  engine,
}: {
  schema: TableSchema | undefined;
  loading: boolean;
  error: unknown;
  engine: string;
}) => {
  if (loading) {
    return (
      <div className="flex items-center gap-2 px-4 py-6 text-sm text-fg-muted">
        <Spinner /> Reading structure…
      </div>
    );
  }
  if (error) {
    return (
      <p className="px-4 py-4 text-sm text-danger">
        {error instanceof Error ? error.message : 'Could not read this table’s structure'}
      </p>
    );
  }
  if (!schema) {
    return <p className="px-4 py-6 text-sm text-fg-muted">Pick a table to see its structure.</p>;
  }

  return (
    <div className="min-h-0 flex-1 space-y-3 overflow-auto p-3">
      {schema.facts.length > 0 && (
        <div className="flex flex-wrap gap-x-6 gap-y-1.5 rounded-lg border border-border bg-list/30 px-3 py-2">
          {schema.facts.map((entry) => (
            <span key={entry.label} className="text-[11px] text-fg-muted">
              <span className="text-fg-subtle">{entry.label}</span>{' '}
              <span className="font-medium text-fg">{entry.value}</span>
            </span>
          ))}
        </div>
      )}

      <Section title="Columns" count={schema.columns.length}>
        <div className="overflow-x-auto">
          <table className="w-full border-collapse">
            <thead>
              <tr className="border-b border-border">
                <th className={thCls}>Name</th>
                <th className={thCls}>Type</th>
                <th className={thCls}>Null</th>
                <th className={thCls}>Default</th>
                <th className={thCls}>Key</th>
                <th className={thCls}>Extra</th>
              </tr>
            </thead>
            <tbody>
              {schema.columns.map((column) => (
                <tr key={column.name} className="border-b border-border last:border-b-0">
                  <td className={`${tdCls} font-mono whitespace-nowrap`}>{column.name}</td>
                  <td className={`${tdCls} font-mono whitespace-nowrap text-fg-muted`}>
                    {column.dataType || '—'}
                  </td>
                  <td className={tdCls}>{column.nullable ? 'YES' : 'NO'}</td>
                  <td className={`${tdCls} max-w-[18rem] truncate font-mono`}>
                    {column.defaultValue == null ? (
                      <span className="text-fg-subtle italic">NULL</span>
                    ) : (
                      <span title={column.defaultValue}>{column.defaultValue}</span>
                    )}
                  </td>
                  <td className={tdCls}>
                    {column.primaryKey ? (
                      <span className="inline-flex items-center gap-1 rounded border border-border px-1.5 py-0.5 text-[10px] font-medium text-accent">
                        <KeyRound className="h-2.5 w-2.5" aria-hidden />
                        PK
                      </span>
                    ) : (
                      <span className="text-fg-subtle">—</span>
                    )}
                  </td>
                  <td className={`${tdCls} max-w-[16rem] truncate text-fg-muted`}>
                    {column.extra ?? '—'}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </Section>

      <Section title="Indexes" count={schema.indexes.length}>
        {schema.indexes.length === 0 ? (
          <p className="px-3 py-2 text-xs text-fg-muted">No index reported for this table.</p>
        ) : (
          <ul className="divide-y divide-border">
            {schema.indexes.map((index) => (
              <li key={index.name} className="flex flex-wrap items-center gap-2 px-3 py-1.5">
                <span className="font-mono text-xs text-fg">{index.name}</span>
                {index.unique && (
                  <span className="rounded border border-border px-1.5 py-0.5 text-[10px] text-accent">
                    UNIQUE
                  </span>
                )}
                {index.kind && <span className="text-[10px] text-fg-subtle">{index.kind}</span>}
                <span className="ml-auto font-mono text-[11px] text-fg-muted">
                  {index.columns.join(', ') || '—'}
                </span>
              </li>
            ))}
          </ul>
        )}
      </Section>

      <Section title="Foreign keys" count={schema.foreignKeys.length}>
        {schema.foreignKeys.length === 0 ? (
          <p className="px-3 py-2 text-xs text-fg-muted">
            No foreign key — the engine enforces no reference from this table.
          </p>
        ) : (
          <ul className="divide-y divide-border">
            {schema.foreignKeys.map((key, position) => (
              <li
                key={`${key.name ?? 'fk'}-${position}`}
                className="flex flex-wrap items-center gap-2 px-3 py-1.5 text-xs"
              >
                <Link2 className="h-3 w-3 shrink-0 text-fg-subtle" aria-hidden />
                {key.name && <span className="font-mono text-fg-muted">{key.name}</span>}
                <span className="font-mono text-fg">
                  {key.fromColumns.join(', ')} → {key.toTable}({key.toColumns.join(', ')})
                </span>
                <span className="ml-auto flex gap-2 text-[10px] text-fg-subtle">
                  {key.onDelete && <span>ON DELETE {key.onDelete}</span>}
                  {key.onUpdate && <span>ON UPDATE {key.onUpdate}</span>}
                </span>
              </li>
            ))}
          </ul>
        )}
      </Section>

      <Section title="DDL">
        {schema.ddl ? (
          <div>
            <pre className="max-h-64 overflow-auto px-3 py-2 font-mono text-[11px] leading-relaxed text-fg">
              {schema.ddl}
            </pre>
            <div className="flex justify-end border-t border-border px-2 py-1">
              <CopyButton value={schema.ddl} label="DDL" />
            </div>
          </div>
        ) : (
          <p className="px-3 py-2 text-xs text-fg-muted">
            {engine === 'MongoDB'
              ? 'MongoDB has no CREATE statement — the structure above is inferred from a sample of documents.'
              : 'The engine did not report a CREATE statement for this table.'}
          </p>
        )}
      </Section>
    </div>
  );
};
