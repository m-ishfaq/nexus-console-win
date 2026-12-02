import { useMemo, useState } from 'react';
import { Network, SearchX } from 'lucide-react';
import { usePorts } from '@/features/ports/api/usePorts';
import { EmptyState } from '@/shared/ui/EmptyState';
import { ErrorPanel } from '@/shared/ui/ErrorPanel';
import { PortsToolbar } from '@/features/ports/components/PortsToolbar';
import { PortGroupList } from '@/features/ports/components/PortGroupList';
import { describePort } from '@/features/ports/lib/knownPorts';
import { cn } from '@/shared/lib/cn';

const SKELETON_CARDS = Array.from({ length: 6 }, (_, i) => i);

const PortsSkeleton = () => (
  <div className="grid grid-cols-1 gap-3 p-3 lg:grid-cols-2 2xl:grid-cols-3" aria-hidden>
    {SKELETON_CARDS.map((i) => (
      <div key={i} className="flex flex-col gap-3 rounded-xl border border-border bg-paper p-3">
        <div className="h-4 w-32 animate-pulse rounded bg-list" />
        <div className="h-3 w-24 animate-pulse rounded bg-list" />
        <div className="flex gap-1.5">
          <div className="h-9 w-20 animate-pulse rounded-md bg-list" />
          <div className="h-9 w-20 animate-pulse rounded-md bg-list" />
        </div>
      </div>
    ))}
  </div>
);

const statCard =
  'flex items-baseline gap-1.5 rounded-lg border border-border/70 bg-list/30 px-2.5 py-1';

export const PortsPage = () => {
  const [query, setQuery] = useState('');
  const [listeningOnly, setListeningOnly] = useState(true);
  const { data, isPending, isError, error, isFetching, refetch } = usePorts(listeningOnly);

  const filtered = useMemo(() => {
    const rows = data ?? [];
    const q = query.trim().toLowerCase();
    if (!q) return rows;
    return rows.filter(
      (p) =>
        p.command.toLowerCase().includes(q) ||
        String(p.port).includes(q) ||
        String(p.pid).includes(q) ||
        p.user.toLowerCase().includes(q) ||
        (p.address ?? '').includes(q) ||
        (describePort(p.port) ?? '').toLowerCase().includes(q),
    );
  }, [data, query]);

  const total = data?.length ?? 0;
  const processCount = useMemo(() => new Set(filtered.map((port) => port.pid)).size, [filtered]);
  const tcpCount = filtered.filter((p) => p.proto.toLowerCase() === 'tcp').length;
  const udpCount = filtered.filter((p) => p.proto.toLowerCase() === 'udp').length;
  const knownCount = filtered.filter((p) => describePort(p.port) != null).length;

  const subtitle = isPending
    ? 'Ports & processes'
    : query
      ? `${filtered.length} of ${total} ports · ${processCount} process${processCount === 1 ? '' : 'es'}`
      : `${total} ${listeningOnly ? 'listening' : 'open'} port${total === 1 ? '' : 's'} · ${processCount} process${
          processCount === 1 ? '' : 'es'
        }`;

  return (
    <div className="flex h-full flex-col">
      <header className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper/50 px-6 py-4 backdrop-blur-xl">
        <div className="flex min-w-0 items-center gap-3">
          <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-accent-2-soft text-accent-2 shadow-xs">
            <Network className="h-5 w-5" aria-hidden />
          </span>
          <div className="min-w-0">
            <h1 className="text-lg font-semibold tracking-tight text-fg">Ports</h1>
            <p className="truncate text-sm text-fg-muted tabular-nums">{subtitle}</p>
          </div>
        </div>
        <PortsToolbar
          query={query}
          onQueryChange={setQuery}
          listeningOnly={listeningOnly}
          onListeningChange={setListeningOnly}
          onRefresh={() => void refetch()}
          isFetching={isFetching}
        />
      </header>

      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper px-6 py-2.5">
        <dl className="flex flex-wrap items-center gap-1.5">
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Ports
            </dt>
            <dd className="text-sm font-semibold text-fg tabular-nums">{filtered.length}</dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Processes
            </dt>
            <dd className="text-sm font-semibold text-fg tabular-nums">{processCount}</dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">TCP</dt>
            <dd className="text-sm font-semibold text-accent tabular-nums">{tcpCount}</dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">UDP</dt>
            <dd className="text-sm font-semibold text-accent-2 tabular-nums">{udpCount}</dd>
          </div>
          <div className={cn(statCard, knownCount > 0 && 'border-accent-2/25 bg-accent-2-soft/50')}>
            <dt
              className={cn(
                'text-[10px] font-medium tracking-wider uppercase',
                knownCount > 0 ? 'text-accent-2' : 'text-fg-subtle',
              )}
            >
              Known
            </dt>
            <dd
              className={cn(
                'text-sm font-semibold tabular-nums',
                knownCount > 0 ? 'text-accent-2' : 'text-fg',
              )}
            >
              {knownCount}
            </dd>
          </div>
        </dl>
        <p className="hidden text-[11px] text-fg-subtle lg:block">
          {listeningOnly
            ? 'Grouped by process · ports currently accepting connections'
            : 'Grouped by process · every open local connection'}
        </p>
      </div>

      {/* Padded content + a bordered card frame, matching Services/Settings. */}
      <div className="min-h-0 flex-1 overflow-hidden p-6">
        <div className="flex h-full flex-col overflow-hidden rounded-xl border border-border bg-canvas shadow-card">
          {isPending ? (
            <PortsSkeleton />
          ) : isError ? (
            <div className="flex h-full items-center justify-center p-6">
              <ErrorPanel
                error={error}
                fallback="Failed to list ports"
                onRetry={() => void refetch()}
              />
            </div>
          ) : filtered.length === 0 ? (
            <EmptyState
              icon={query ? <SearchX className="h-8 w-8" /> : <Network className="h-8 w-8" />}
              title={
                query ? 'No matches' : listeningOnly ? 'No listening ports' : 'No active ports'
              }
              description={
                query
                  ? `Nothing matches “${query.trim()}”.`
                  : listeningOnly
                    ? 'Nothing is listening right now. Apps that open a port will show up here.'
                    : 'No processes are holding a network connection.'
              }
            />
          ) : (
            <PortGroupList ports={filtered} />
          )}
        </div>
      </div>
    </div>
  );
};
