import { useState } from 'react';
import { Play, Table2 } from 'lucide-react';
import { Button } from '@/shared/ui/Button';
import { Spinner } from '@/shared/ui/Spinner';
import { useRunSql, type DatabaseTarget } from '../../api/useDatabases';

const TEMPLATES: { label: string; sql: string }[] = [
  { label: 'SELECT rows', sql: 'SELECT * FROM `table_name` LIMIT 50;' },
  { label: 'INSERT row', sql: "INSERT INTO `table_name` (`column`) VALUES ('value');" },
  { label: 'UPDATE rows', sql: "UPDATE `table_name` SET `column` = 'value' WHERE `id` = 1;" },
  { label: 'CREATE TABLE', sql: 'CREATE TABLE `new_table` (\n  `id` INTEGER PRIMARY KEY\n);' },
];

/** Write path for one database: one statement per run, results shown inline.
 * DROP/ALTER/DELETE trigger a native confirmation in Rust before they execute. */
export const SqlConsole = ({
  target,
  onRan,
}: {
  target: DatabaseTarget;
  /** Called after a successful statement that returned no rows, so the table
   * list / current rows can be re-read. */
  onRan: () => void;
}) => {
  const [sql, setSql] = useState('');
  const run = useRunSql();
  const result = run.data;
  const failed = run.error;

  const submit = () => {
    if (!sql.trim()) return;
    run.mutate(
      { target, sql },
      {
        onSuccess: (data) => {
          if (data.columns.length === 0) onRan();
        },
      },
    );
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex shrink-0 flex-wrap items-center gap-1.5 border-b border-border px-3 py-2">
        <span className="mr-auto text-xs text-fg-subtle">One statement per run</span>
        {TEMPLATES.map((template) => (
          <Button
            key={template.label}
            variant="ghost"
            size="sm"
            onClick={() => setSql(template.sql)}
            className="h-7 px-2 text-xs"
          >
            {template.label}
          </Button>
        ))}
      </div>

      <div className="shrink-0 p-3">
        <textarea
          value={sql}
          onChange={(event) => setSql(event.target.value)}
          onKeyDown={(event) => {
            if ((event.ctrlKey || event.metaKey) && event.key === 'Enter') {
              event.preventDefault();
              submit();
            }
          }}
          spellCheck={false}
          rows={5}
          placeholder="SELECT * FROM …"
          aria-label="SQL statement"
          className="w-full resize-y rounded-lg border border-border bg-canvas p-2.5 font-mono text-xs text-fg placeholder:text-fg-subtle focus:ring-2 focus:ring-accent focus:outline-none"
        />
        <div className="mt-2 flex items-center justify-between gap-2">
          <p className="text-[11px] text-fg-subtle">
            Ctrl+Enter runs · DROP, ALTER and DELETE ask first
          </p>
          <Button size="sm" onClick={submit} disabled={run.isPending || !sql.trim()}>
            {run.isPending ? <Spinner className="h-3.5 w-3.5" /> : <Play className="h-3.5 w-3.5" />}
            Run
          </Button>
        </div>
      </div>

      <div className="min-h-0 flex-1 overflow-auto border-t border-border">
        {failed ? (
          <p className="px-3 py-3 text-sm text-danger">
            {failed instanceof Error ? failed.message : 'The statement failed'}
          </p>
        ) : !result ? (
          <div className="flex flex-col items-center gap-1 px-4 py-8 text-center">
            <Table2 className="h-6 w-6 text-fg-subtle" aria-hidden />
            <p className="text-xs text-fg-subtle">Results appear here.</p>
          </div>
        ) : result.columns.length === 0 ? (
          <p className="px-3 py-3 text-sm text-fg-muted">
            Statement executed.
            {result.rowsAffected > 0 &&
              ` ${result.rowsAffected.toLocaleString()} row${result.rowsAffected === 1 ? '' : 's'} changed.`}
          </p>
        ) : (
          <RowsResult columns={result.columns} rows={result.rows} />
        )}
      </div>
    </div>
  );
};

const RowsResult = ({ columns, rows }: { columns: string[]; rows: (string | null)[][] }) => (
  <table className="w-full border-collapse text-xs">
    <thead className="sticky top-0 bg-paper">
      <tr className="border-b border-border text-left text-fg-subtle">
        {columns.map((column) => (
          <th key={column} className="px-3 py-2 font-medium whitespace-nowrap">
            {column}
          </th>
        ))}
      </tr>
    </thead>
    <tbody>
      {rows.map((row, index) => (
        <tr key={index} className="border-b border-border last:border-b-0">
          {row.map((value, cellIndex) => (
            <td
              key={columns[cellIndex] ?? cellIndex}
              className="max-w-[22rem] truncate px-3 py-1.5 font-mono text-fg"
              title={value ?? 'NULL'}
            >
              {value == null ? <span className="text-fg-subtle italic">NULL</span> : value}
            </td>
          ))}
        </tr>
      ))}
    </tbody>
  </table>
);
