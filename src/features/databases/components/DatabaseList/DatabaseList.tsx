import { ChevronRight, Database } from 'lucide-react';
import { formatBytes, formatRelative } from '@/shared/lib/format';
import { cn } from '@/shared/lib/cn';
import { EmptyState } from '@/shared/ui/EmptyState';
import type { DatabaseEntry } from '../../lib/databaseEntries';

const ENGINE_TONE: Record<string, string> = {
  SQLite: 'bg-accent-2-soft text-accent-2',
  MySQL: 'bg-warn-soft text-warn',
  PostgreSQL: 'bg-accent-soft text-accent',
  MongoDB: 'bg-running-soft text-running',
};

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
          <tr className="border-b border-border bg-list/30 text-left text-[10.5px] font-medium tracking-wider text-fg-subtle uppercase">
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
                className={cn(
                  'cursor-pointer border-b border-border transition-colors last:border-b-0',
                  isSelected ? 'bg-accent-soft/40' : 'hover:bg-list/40',
                )}
              >
                <td className="max-w-0 px-4 py-2.5">
                  <div className="flex items-center gap-2">
                    {isSelected && (
                      <span aria-hidden className="h-4 w-0.5 shrink-0 rounded bg-accent" />
                    )}
                    <div className="min-w-0">
                      <p
                        className={cn(
                          'truncate',
                          isSelected ? 'font-medium text-accent' : 'text-fg',
                        )}
                      >
                        {entry.name}
                      </p>
                      <p className="truncate font-mono text-xs text-fg-subtle" title={entry.source}>
                        {entry.source}
                      </p>
                    </div>
                  </div>
                </td>
                <td className="px-3 py-2.5 whitespace-nowrap">
                  <span
                    className={cn(
                      'rounded-md px-1.5 py-0.5 text-[11px] font-medium',
                      ENGINE_TONE[entry.engine] ?? 'bg-list text-fg-muted',
                    )}
                  >
                    {entry.engine}
                  </span>
                </td>
                <td className="px-3 py-2.5 text-right text-fg-muted tabular-nums">
                  {entry.tables ?? '—'}
                </td>
                <td className="px-3 py-2.5 text-right text-fg-muted tabular-nums">
                  {formatBytes(entry.sizeBytes)}
                </td>
                <td
                  className="px-3 py-2.5 text-right text-xs text-fg-subtle tabular-nums"
                  title={
                    entry.modifiedMs != null
                      ? new Date(entry.modifiedMs).toLocaleString()
                      : undefined
                  }
                >
                  {entry.modifiedMs != null ? formatRelative(entry.modifiedMs) : '—'}
                </td>
                <td className="px-2 py-2.5 text-fg-subtle">
                  <ChevronRight
                    className={cn('h-4 w-4', isSelected && 'text-accent')}
                    aria-hidden
                  />
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
};
