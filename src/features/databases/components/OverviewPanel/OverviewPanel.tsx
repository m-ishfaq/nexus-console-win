import { Spinner } from '@/shared/ui/Spinner';
import type { Fact } from '../../api/database.schema';

/** Database-level properties, as the engine reports them (character set,
 * collation, page size, journal mode, sizes…). Facts are whatever the engine
 * exposes — nothing here is computed by the UI. */
export const OverviewPanel = ({
  facts,
  loading,
  error,
  engine,
}: {
  facts: Fact[] | undefined;
  loading: boolean;
  error: unknown;
  engine: string;
}) => {
  if (loading) {
    return (
      <div className="flex items-center gap-2 px-4 py-6 text-sm text-fg-muted">
        <Spinner /> Reading database properties…
      </div>
    );
  }
  if (error) {
    return (
      <p className="px-4 py-4 text-sm text-danger">
        {error instanceof Error ? error.message : 'Could not read database properties'}
      </p>
    );
  }
  if (!facts || facts.length === 0) {
    return (
      <p className="px-4 py-6 text-sm text-fg-muted">
        {engine} did not report any property for this database.
      </p>
    );
  }

  return (
    <div className="min-h-0 flex-1 overflow-auto p-4">
      <dl className="grid grid-cols-1 gap-x-8 gap-y-0 rounded-lg border border-border sm:grid-cols-2">
        {facts.map((entry) => (
          <div
            key={entry.label}
            className="flex items-baseline justify-between gap-3 border-b border-border px-3 py-2 last:border-b-0 sm:[&:nth-last-child(2)]:border-b-0"
          >
            <dt className="text-xs text-fg-muted">{entry.label}</dt>
            <dd className="truncate font-mono text-xs text-fg" title={entry.value}>
              {entry.value}
            </dd>
          </div>
        ))}
      </dl>
      <p className="mt-3 text-xs text-fg-subtle">
        Pick a table on the left to browse its rows, inspect its structure or run SQL.
      </p>
    </div>
  );
};
