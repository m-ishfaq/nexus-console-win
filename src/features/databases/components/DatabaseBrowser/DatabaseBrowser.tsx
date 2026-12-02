import { useState } from 'react';
import * as DropdownMenu from '@radix-ui/react-dropdown-menu';
import { toast } from 'sonner';
import {
  ChevronLeft,
  ChevronRight,
  Database,
  Download,
  LayoutGrid,
  RefreshCw,
  Search,
  Table2,
  TerminalSquare,
  Upload,
} from 'lucide-react';
import { Button } from '@/shared/ui/Button';
import { Dialog } from '@/shared/ui/Dialog';
import { SegmentedControl } from '@/shared/ui/SegmentedControl';
import { Spinner } from '@/shared/ui/Spinner';
import { formatBytes } from '@/shared/lib/format';
import { RowsTable } from '@/features/databases/components/RowsTable';
import { SqlConsole } from '@/features/databases/components/SqlConsole';
import { SchemaPanel } from '@/features/databases/components/SchemaPanel';
import { OverviewPanel } from '@/features/databases/components/OverviewPanel';
import {
  useDatabaseDetail,
  useDatabaseOverview,
  useExportDatabase,
  useImportDatabase,
  useServerRows,
  useServerTables,
  useSqliteRows,
  useTableSchema,
  type DatabaseTarget,
  type ExportFormat,
} from '../../api/useDatabases';
import type { DatabaseSelection } from '../../lib/databaseEntries';

const PAGE_SIZE = 100;

type Mode = 'browse' | 'structure' | 'sql';
type View = 'overview' | 'table';

const MODES = [
  { value: 'browse' as const, label: 'Browse' },
  { value: 'structure' as const, label: 'Structure' },
  { value: 'sql' as const, label: 'SQL' },
];

const menuItemCls =
  'flex w-full cursor-default items-center gap-2 rounded-md px-2.5 py-1.5 text-sm text-fg outline-none data-[highlighted]:bg-list data-[disabled]:pointer-events-none data-[disabled]:opacity-50';

const tabCls = (active: boolean) =>
  `flex w-full items-center gap-1.5 rounded-md px-2.5 py-1.5 text-left text-sm transition-colors ${
    active ? 'bg-accent-soft text-accent' : 'text-fg hover:bg-list'
  }`;

/** One database, opened in place: overview and tables on the left; the selected
 * table's rows, its structure (columns, indexes, keys, DDL) or a SQL console on
 * the right. Export and import run through native dialogs and are gated in
 * Rust, so this component never decides what may be written. */
export const DatabaseBrowser = ({
  selection,
  onClose,
}: {
  selection: DatabaseSelection | null;
  onClose: () => void;
}) => {
  const [pickedTable, setPickedTable] = useState<string | null>(null);
  const [view, setView] = useState<View>('table');
  const [mode, setMode] = useState<Mode>('browse');
  const [offset, setOffset] = useState(0);
  const [filter, setFilter] = useState('');

  const isSqlite = selection?.kind === 'sqlite';
  const sqliteDetail = useDatabaseDetail(isSqlite ? selection.path : null);
  const serverTables = useServerTables(
    selection?.kind === 'server' ? selection.serverId : null,
    selection?.kind === 'server' ? selection.database : null,
  );

  const source = isSqlite ? sqliteDetail : serverTables;
  const tables = isSqlite ? (sqliteDetail.data?.tables ?? []) : (serverTables.data ?? []);
  const activeTable = view === 'table' ? (pickedTable ?? tables[0]?.name ?? null) : null;

  const target: DatabaseTarget | null = selection
    ? selection.kind === 'sqlite'
      ? { kind: 'sqlite', path: selection.path }
      : { kind: 'server', serverId: selection.serverId, database: selection.database }
    : null;

  const sqliteRows = useSqliteRows(
    isSqlite ? selection.path : null,
    activeTable,
    PAGE_SIZE,
    offset,
  );
  const serverRows = useServerRows(
    selection?.kind === 'server' ? selection.serverId : null,
    selection?.kind === 'server' ? selection.database : null,
    activeTable,
    PAGE_SIZE,
    offset,
  );
  const rows = isSqlite ? sqliteRows : serverRows;
  const schema = useTableSchema(target, activeTable);
  const overview = useDatabaseOverview(target);
  const exportDatabase = useExportDatabase();
  const importDatabase = useImportDatabase();

  const owner =
    selection == null ? '' : selection.kind === 'sqlite' ? selection.name : selection.database;
  const engine = selection == null ? '' : selection.kind === 'sqlite' ? 'SQLite' : selection.engine;
  const subtitle =
    selection?.kind === 'server' ? `${engine} · ${selection.serverLabel}` : `${engine} file`;

  const needle = filter.trim().toLowerCase();
  const visibleRows =
    rows.data && needle
      ? {
          ...rows.data,
          rows: rows.data.rows.filter((row) =>
            row.some((cell) => cell != null && cell.toLowerCase().includes(needle)),
          ),
        }
      : rows.data;

  const totalRows = rows.data?.totalRows ?? null;
  const shownFrom = rows.data ? offset + 1 : 0;
  const shownTo = rows.data ? offset + rows.data.rows.length : 0;
  const hasPrevious = offset > 0;
  const hasNext = rows.data ? rows.data.truncated : false;

  const pickTable = (name: string) => {
    setPickedTable(name);
    setView('table');
    setMode('browse');
    setOffset(0);
    setFilter('');
  };

  const runExport = (format: ExportFormat, table: string | null) => {
    if (!target) return;
    exportDatabase.mutate(
      { target, table, format },
      {
        onSuccess: (result) => {
          if (!result) return;
          toast.success('Export written', {
            description: `${formatBytes(result.bytes)} → ${result.path}`,
          });
        },
      },
    );
  };

  const runImport = () => {
    if (!target) return;
    importDatabase.mutate(
      { target },
      {
        onSuccess: (result) => {
          if (!result) return;
          toast.success('Import finished', {
            description: `${result.path}${
              result.statements > 0 ? ` · ${result.statements.toLocaleString()} statement(s)` : ''
            }`,
          });
          void source.refetch();
          if (activeTable) void rows.refetch();
        },
      },
    );
  };

  const exportItems: { label: string; format: ExportFormat; table: string | null }[] =
    engine === 'MongoDB'
      ? activeTable
        ? [{ label: `Export ${activeTable} (JSON)`, format: 'json', table: activeTable }]
        : []
      : [
          { label: `Export database (SQL)`, format: 'sql', table: null },
          ...(activeTable
            ? [
                {
                  label: `Export ${activeTable} (SQL)`,
                  format: 'sql' as const,
                  table: activeTable,
                },
                {
                  label: `Export ${activeTable} (CSV)`,
                  format: 'csv' as const,
                  table: activeTable,
                },
              ]
            : []),
        ];

  const busy = exportDatabase.isPending || importDatabase.isPending;
  const showHeaderActions = view === 'table';

  return (
    <Dialog
      open={selection != null}
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={owner || 'Database'}
      description={subtitle}
      size="xl"
    >
      <div className="flex min-h-0 flex-1 gap-3">
        <aside className="flex w-52 shrink-0 flex-col overflow-hidden rounded-lg border border-border">
          <div className="border-b border-border p-1.5">
            <button
              type="button"
              onClick={() => setView('overview')}
              aria-current={view === 'overview' ? 'true' : undefined}
              className={tabCls(view === 'overview')}
            >
              <LayoutGrid className="h-3.5 w-3.5 shrink-0 opacity-70" aria-hidden />
              Overview
            </button>
          </div>
          <header className="flex items-center justify-between gap-2 px-3 py-1.5">
            <span className="text-[11px] font-medium tracking-wide text-fg-subtle uppercase">
              Tables
            </span>
            <span className="text-[11px] text-fg-subtle tabular-nums">{tables.length}</span>
          </header>
          <div className="min-h-0 flex-1 overflow-auto">
            {source.isPending ? (
              <div className="flex items-center gap-2 px-3 py-3 text-xs text-fg-muted">
                <Spinner className="h-3.5 w-3.5" /> Reading…
              </div>
            ) : source.isError ? (
              <p className="px-3 py-3 text-xs text-danger">
                {source.error instanceof Error ? source.error.message : 'Could not read tables'}
              </p>
            ) : tables.length === 0 ? (
              <p className="px-3 py-3 text-xs text-fg-muted">
                No tables yet. Use the SQL tab to create one.
              </p>
            ) : (
              <ul>
                {tables.map((table) => {
                  const isActive = view === 'table' && table.name === activeTable;
                  return (
                    <li key={table.name}>
                      <button
                        type="button"
                        onClick={() => pickTable(table.name)}
                        aria-current={isActive ? 'true' : undefined}
                        className={tabCls(isActive)}
                      >
                        <Table2 className="h-3.5 w-3.5 shrink-0 opacity-70" aria-hidden />
                        <span className="min-w-0 flex-1 truncate" title={table.name}>
                          {table.name}
                        </span>
                        <span className="shrink-0 text-[11px] text-fg-subtle tabular-nums">
                          {table.rows != null ? table.rows.toLocaleString() : '—'}
                        </span>
                      </button>
                    </li>
                  );
                })}
              </ul>
            )}
          </div>
          {isSqlite && sqliteDetail.data && (
            <footer className="border-t border-border px-3 py-2 text-[11px] text-fg-subtle tabular-nums">
              SQLite {sqliteDetail.data.sqliteVersion}
            </footer>
          )}
        </aside>

        <section className="flex min-w-0 flex-1 flex-col overflow-hidden rounded-lg border border-border">
          <header className="flex shrink-0 flex-wrap items-center gap-2 border-b border-border px-3 py-2">
            {view === 'overview' ? (
              <span className="flex items-center gap-1.5 text-sm font-medium text-fg">
                <Database className="h-3.5 w-3.5 text-fg-subtle" aria-hidden />
                Overview
              </span>
            ) : (
              <>
                {mode === 'browse' && (
                  <span className="truncate text-sm font-medium text-fg">
                    {activeTable ?? 'No table selected'}
                  </span>
                )}
                {mode === 'browse' && rows.data && (
                  <span className="shrink-0 text-[11px] text-fg-subtle tabular-nums">
                    {totalRows != null
                      ? `${shownFrom.toLocaleString()}–${shownTo.toLocaleString()} of ${totalRows.toLocaleString()}`
                      : `${rows.data.rows.length.toLocaleString()} rows`}
                  </span>
                )}
                {mode === 'structure' && (
                  <span className="truncate text-sm font-medium text-fg">
                    {activeTable ?? 'No table selected'} · structure
                  </span>
                )}
                {mode === 'sql' && (
                  <span className="flex items-center gap-1.5 text-sm font-medium text-fg">
                    <TerminalSquare className="h-3.5 w-3.5 text-fg-subtle" aria-hidden /> SQL on{' '}
                    {owner}
                  </span>
                )}
              </>
            )}

            <div className="ml-auto flex shrink-0 items-center gap-1">
              {showHeaderActions && (
                <SegmentedControl
                  value={mode}
                  options={MODES}
                  onChange={setMode}
                  ariaLabel="View"
                />
              )}
              {view === 'table' && mode === 'browse' && (
                <div className="flex items-center gap-1">
                  <label className="flex items-center gap-1.5 rounded-md border border-border px-2 py-1">
                    <Search className="h-3 w-3 text-fg-subtle" aria-hidden />
                    <input
                      value={filter}
                      onChange={(event) => setFilter(event.target.value)}
                      placeholder="Filter page"
                      aria-label="Filter the loaded rows"
                      className="w-24 bg-transparent text-xs text-fg outline-none placeholder:text-fg-subtle"
                    />
                  </label>
                  <Button
                    variant="ghost"
                    size="sm"
                    className="h-7 px-1.5"
                    onClick={() => setOffset(Math.max(0, offset - PAGE_SIZE))}
                    disabled={!hasPrevious || rows.isFetching}
                    title="Previous page"
                  >
                    <ChevronLeft className="h-3.5 w-3.5" />
                  </Button>
                  <Button
                    variant="ghost"
                    size="sm"
                    className="h-7 px-1.5"
                    onClick={() => setOffset(offset + PAGE_SIZE)}
                    disabled={!hasNext || rows.isFetching}
                    title="Next page"
                  >
                    <ChevronRight className="h-3.5 w-3.5" />
                  </Button>
                </div>
              )}

              <Button
                variant="ghost"
                size="sm"
                className="h-7 px-1.5"
                onClick={() => {
                  void source.refetch();
                  if (view === 'overview') void overview.refetch();
                  else if (mode === 'structure') void schema.refetch();
                  else void rows.refetch();
                }}
                disabled={rows.isFetching || schema.isFetching || overview.isFetching}
                title="Re-read from the database"
              >
                <RefreshCw
                  className={`h-3.5 w-3.5 ${
                    rows.isFetching || schema.isFetching || overview.isFetching
                      ? 'animate-spin'
                      : ''
                  }`}
                />
              </Button>

              <DropdownMenu.Root modal={false}>
                <DropdownMenu.Trigger asChild>
                  <Button
                    variant="ghost"
                    size="sm"
                    className="h-7 px-2 text-xs"
                    disabled={busy || exportItems.length === 0}
                    title={
                      exportItems.length === 0
                        ? 'Pick a collection to export'
                        : 'Write a dump through a native save dialog'
                    }
                  >
                    {exportDatabase.isPending ? (
                      <Spinner className="h-3.5 w-3.5" />
                    ) : (
                      <Download className="h-3.5 w-3.5" />
                    )}
                    Export
                  </Button>
                </DropdownMenu.Trigger>
                <DropdownMenu.Portal>
                  <DropdownMenu.Content
                    align="end"
                    sideOffset={4}
                    className="nx-pop z-[var(--z-dropdown)] min-w-48 rounded-lg border border-border bg-paper p-1 shadow-md"
                  >
                    {exportItems.map((item) => (
                      <DropdownMenu.Item
                        key={item.label}
                        className={menuItemCls}
                        onSelect={() => runExport(item.format, item.table)}
                      >
                        <Download className="h-3.5 w-3.5 text-fg-subtle" aria-hidden />
                        {item.label}
                      </DropdownMenu.Item>
                    ))}
                  </DropdownMenu.Content>
                </DropdownMenu.Portal>
              </DropdownMenu.Root>

              <Button
                variant="ghost"
                size="sm"
                className="h-7 px-2 text-xs"
                onClick={runImport}
                disabled={busy || engine === 'PostgreSQL'}
                title={
                  engine === 'PostgreSQL'
                    ? 'PostgreSQL imports need psql credentials, which Nexus never stores'
                    : 'Replay a dump file — destructive statements ask first'
                }
              >
                {importDatabase.isPending ? (
                  <Spinner className="h-3.5 w-3.5" />
                ) : (
                  <Upload className="h-3.5 w-3.5" />
                )}
                Import
              </Button>
            </div>
          </header>

          {view === 'overview' ? (
            <OverviewPanel
              facts={overview.data?.facts}
              loading={overview.isPending}
              error={overview.error}
              engine={engine}
            />
          ) : mode === 'sql' ? (
            target && (
              <SqlConsole
                target={target}
                onRan={() => {
                  void source.refetch();
                  void rows.refetch();
                  void schema.refetch();
                }}
              />
            )
          ) : activeTable == null ? (
            <p className="px-4 py-6 text-sm text-fg-muted">Pick a table on the left.</p>
          ) : mode === 'structure' ? (
            <SchemaPanel
              schema={schema.data}
              loading={schema.isPending}
              error={schema.error}
              engine={engine}
            />
          ) : (
            <div className="min-h-0 flex-1 overflow-auto">
              <RowsTable
                data={visibleRows}
                table={activeTable}
                loading={rows.isPending}
                error={rows.error}
              />
              {needle && rows.data && (
                <p className="px-3 py-2 text-[11px] text-fg-subtle">
                  Showing {visibleRows?.rows.length.toLocaleString() ?? 0} of{' '}
                  {rows.data.rows.length.toLocaleString()} rows on this page that contain “{filter}
                  ”.
                </p>
              )}
            </div>
          )}
        </section>
      </div>
    </Dialog>
  );
};
