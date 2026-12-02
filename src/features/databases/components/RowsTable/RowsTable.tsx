import { Table2 } from 'lucide-react';
import { Spinner } from '@/shared/ui/Spinner';
import type { TableRows } from '../../api/database.schema';

/** Rows of one table, exactly as the engine returned them. NULL is shown as
 * NULL rather than an empty cell so the two stay distinguishable. */
export const RowsTable = ({
  data,
  table,
  loading,
  error,
}: {
  data: TableRows | undefined;
  table: string;
  loading: boolean;
  error: unknown;
}) => {
  if (loading) {
    return (
      <div className="flex items-center gap-2 px-4 py-6 text-sm text-fg-muted">
        <Spinner /> Reading {table}…
      </div>
    );
  }
  if (error) {
    return (
      <p className="px-4 py-4 text-sm text-danger">
        {error instanceof Error ? error.message : 'Could not read this table'}
      </p>
    );
  }
  if (!data || data.rows.length === 0) {
    return (
      <div className="flex flex-col items-center gap-1 px-4 py-10 text-center">
        <Table2 className="h-6 w-6 text-fg-subtle" aria-hidden />
        <p className="text-sm text-fg-muted">This table has no rows yet.</p>
        <p className="text-xs text-fg-subtle">
          Run an INSERT in the SQL tab, or write through the app that owns this database.
        </p>
      </div>
    );
  }

  return (
    <table className="w-full border-collapse text-xs">
      <thead className="sticky top-0 z-[1] bg-paper">
        <tr className="border-b border-border text-left text-fg-subtle">
          <th className="w-10 px-3 py-2 text-right font-medium">#</th>
          {data.columns.map((column) => (
            <th key={column} className="px-3 py-2 font-medium whitespace-nowrap">
              {column}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {data.rows.map((row, index) => (
          <tr key={index} className="border-b border-border last:border-b-0 hover:bg-list/40">
            <td className="px-3 py-1.5 text-right text-fg-subtle tabular-nums">{index + 1}</td>
            {data.columns.map((column, columnIndex) => {
              const value = row[columnIndex];
              return (
                <td
                  key={column}
                  className="max-w-[22rem] truncate px-3 py-1.5 font-mono text-fg"
                  title={value ?? 'NULL'}
                >
                  {value == null ? <span className="text-fg-subtle italic">NULL</span> : value}
                </td>
              );
            })}
          </tr>
        ))}
      </tbody>
    </table>
  );
};
