import { ChevronRight, Database } from 'lucide-react';
import { formatBytes, formatRelative } from '@/shared/lib/format';
import { EmptyState } from '@/shared/ui/EmptyState';
import type { DatabaseEntry } from '../../lib/databaseEntries';

/** Every database on this machine in one list — SQLite files and databases
 * inside the local MySQL/MongoDB/PostgreSQL servers — with its engine type. */
export const DatabaseList = ({
  rows,
  selected,
  onSelect,
  emptyTitle,
  emptyDescription,
}: {
  rows: DatabaseEntry[];
  selected: string | null;
  onSelect: (entry: DatabaseEntry) => void;
  emptyTitle: string;
  emptyDescription: string;
}) => {
  if (rows.length === 0) {
    return (
      <EmptyState
        icon={<Database className="h-8 w-8" />}
        title={emptyTitle}
        description={emptyDescription}
      />
    );
  }

  return (
    <div className="overflow-x-auto">
      <table className="w-full border-collapse text-sm">
        <thead>
          <tr className="border-b border-border text-left text-xs text-fg-subtle">
            <th className="px-4 py-2 font-medium">Database</th>
            <th className="px-3 py-2 font-medium">Type</th>
            <th className="px-3 py-2 text-right font-medium">Tables</th>
            <th className="px-3 py-2 text-right font-medium">Size</th>
            <th className="w-28 px-3 py-2 text-right font-medium">Modified</th>
            <th className="w-8 px-2 py-2" aria-label="Open" />
          </tr>
        </thead>
        <tbody>
          {rows.map((entry) => {
            const isSelected = entry.key === selected;
            return (
              <tr
                key={entry.key}
                onClick={() => onSelect(entry)}
                aria-selected={isSelected}
                className={`cursor-pointer border-b border-border last:border-b-0 ${
                  isSelected ? 'bg-list' : 'hover:bg-list/60'
                }`}
              >
                <td className="max-w-0 px-4 py-2">
                  <p className="truncate text-fg">{entry.name}</p>
                  <p className="truncate font-mono text-xs text-fg-subtle" title={entry.source}>
                    {entry.source}
                  </p>
                </td>
                <td className="px-3 py-2 whitespace-nowrap">
                  <span className="rounded-md border border-border bg-list px-1.5 py-0.5 text-xs text-fg-muted">
                    {entry.engine}
                  </span>
                </td>
                <td className="px-3 py-2 text-right text-fg-muted tabular-nums">
                  {entry.tables ?? '—'}
                </td>
                <td className="px-3 py-2 text-right text-fg-muted tabular-nums">
                  {formatBytes(entry.sizeBytes)}
                </td>
                <td className="px-3 py-2 text-right text-xs text-fg-subtle tabular-nums">
                  {entry.modifiedMs != null ? formatRelative(entry.modifiedMs) : '—'}
                </td>
                <td className="px-2 py-2 text-fg-subtle">
                  <ChevronRight className="h-4 w-4" aria-hidden />
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
};
