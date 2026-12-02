import { useState } from 'react';
import { ListTree, RefreshCw, Search, SearchX } from 'lucide-react';
import { formatPercent } from '@/shared/lib/format';
import { Button } from '@/shared/ui/Button';
import { EmptyState } from '@/shared/ui/EmptyState';
import { Spinner } from '@/shared/ui/Spinner';
import { ProcessesTable } from '@/features/processes/components/ProcessesTable';
import { ProcessDetails } from '@/features/processes/components/ProcessDetails';
import { useProcesses } from '@/features/processes/api/useProcesses';
import { useEndProcess } from '@/features/processes/api/useEndProcess';
import type { ProcessDto } from '@/features/processes/api/processes.schema';

const SKELETON_ROWS = Array.from({ length: 10 }, (_, i) => i);

export const ProcessesPage = () => {
  const [query, setQuery] = useState('');
  const [selectedPid, setSelectedPid] = useState<number | null>(null);
  const { data, isPending, isError, error, isFetching, refetch } = useProcesses();
  const end = useEndProcess();

  const rows = data ?? [];
  const filtered = query.trim()
    ? rows.filter((p) => {
        const q = query.trim().toLowerCase();
        return (
          p.name.toLowerCase().includes(q) ||
          String(p.pid).includes(q) ||
          (p.exePath ?? '').toLowerCase().includes(q) ||
          (p.commandLine ?? '').toLowerCase().includes(q)
        );
      })
    : rows;

  const selected = rows.find((p) => p.pid === selectedPid) ?? null;
  const parent =
    selected?.parentPid != null ? (rows.find((p) => p.pid === selected.parentPid) ?? null) : null;
  const endingPid = end.isPending ? (end.variables?.pid ?? null) : null;
  const totalCpu = rows.reduce((sum, p) => sum + (p.cpuPercent ?? 0), 0);

  const handleEnd = (process: ProcessDto) => end.mutate({ pid: process.pid, name: process.name });

  const subtitle = isPending
    ? 'Running processes'
    : `${rows.length} process${rows.length === 1 ? '' : 'es'} · ${formatPercent(totalCpu)} CPU total`;

  return (
    <div className="flex h-full flex-col">
      <header className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper/50 px-6 py-4 backdrop-blur-xl">
        <div>
          <h1 className="text-lg font-semibold tracking-tight text-fg">Processes</h1>
          <p className="text-sm text-fg-muted tabular-nums">{subtitle}</p>
        </div>
        <div className="flex items-center gap-2">
          <div className="relative">
            <Search className="pointer-events-none absolute top-1/2 left-2.5 h-3.5 w-3.5 -translate-y-1/2 text-fg-subtle" />
            <input
              type="search"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Filter by name, PID or path"
              className="w-64 rounded-md border border-border bg-paper py-1.5 pr-2.5 pl-8 text-sm text-fg placeholder:text-fg-subtle focus:ring-2 focus:ring-accent focus:outline-none"
            />
          </div>
          <Button
            variant="secondary"
            size="sm"
            onClick={() => void refetch()}
            disabled={isFetching}
          >
            {isFetching ? (
              <Spinner className="h-3.5 w-3.5 text-current" />
            ) : (
              <RefreshCw className="h-3.5 w-3.5" />
            )}
            Refresh
          </Button>
        </div>
      </header>

      <div className="flex min-h-0 flex-1 flex-col gap-3 p-6">
        <div className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-xl border border-border bg-paper">
          {isPending ? (
            <div aria-hidden>
              {SKELETON_ROWS.map((i) => (
                <div key={i} className="flex items-center gap-3 border-b border-border px-3 py-3">
                  <div className="h-4 flex-1 animate-pulse rounded bg-list" />
                  <div className="h-4 w-16 animate-pulse rounded bg-list" />
                  <div className="h-4 w-16 animate-pulse rounded bg-list" />
                  <div className="h-4 w-20 animate-pulse rounded bg-list" />
                </div>
              ))}
            </div>
          ) : isError ? (
            <div className="flex h-full items-center justify-center p-6">
              <div className="rounded-lg border border-danger/30 bg-danger-soft px-4 py-3 text-sm text-danger">
                {error instanceof Error ? error.message : 'Failed to list processes'}
              </div>
            </div>
          ) : filtered.length === 0 ? (
            <EmptyState
              icon={query ? <SearchX className="h-8 w-8" /> : <ListTree className="h-8 w-8" />}
              title={query ? 'No matches' : 'No processes'}
              description={
                query ? `Nothing matches “${query.trim()}”.` : 'Nothing is running right now.'
              }
            />
          ) : (
            <ProcessesTable
              processes={filtered}
              selectedPid={selectedPid}
              onSelect={(p) => setSelectedPid(p.pid)}
              onEnd={handleEnd}
              endingPid={endingPid}
            />
          )}
        </div>

        <div className="shrink-0 overflow-hidden rounded-xl border border-border bg-paper">
          <ProcessDetails
            process={selected}
            parent={parent}
            onEnd={handleEnd}
            endingPid={endingPid}
          />
        </div>
      </div>
    </div>
  );
};
