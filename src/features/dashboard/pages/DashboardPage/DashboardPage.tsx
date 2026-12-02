import { useState } from 'react';
import { toast } from 'sonner';
import {
  Activity,
  ArrowUpRight,
  Boxes,
  Cpu,
  Database,
  FileText,
  FolderKanban,
  HardDrive,
  KeyRound,
  Network,
  Package,
  Play,
  Power,
  RefreshCw,
  Terminal,
} from 'lucide-react';
import { useAppDispatch, useAppSelector } from '@/shared/state/hooks';
import { setActiveTab } from '@/shared/state/uiSlice';
import { setMetricOrder, type MetricIds } from '@/shared/state/settingsSlice';
import { mapStatus, useRedisServiceAction, useServices } from '@/shared/brew';
import { openTerminal } from '@/shared/state/terminalsSlice';
import { CMD, ipcVoid } from '@/shared/tauri';
import { cn } from '@/shared/lib/cn';
import { formatBytes, formatPercent, formatRelative } from '@/shared/lib/format';
import { Button } from '@/shared/ui/Button';
import { StatusChip } from '@/shared/ui/StatusChip';
import { RuntimesPanel } from '@/features/runtime';
import { useActivity } from '@/features/activity/api/useActivity';
import { usePortConflicts } from '@/features/ports/api/usePortConflicts';
import { usePorts } from '@/features/ports/api/usePorts';
import { ActionTile } from '../../components/ActionTile';
import { MetricCard } from '../../components/MetricCard';
import { useSeries } from '../../api/useSeries';
import { useSystemMetrics } from '../../api/useSystemMetrics';

const SKELETON_CARDS = Array.from({ length: 6 }, (_, i) => i);
const MAX_LISTED_SERVICES = 9;
const DEVELOPER_URL = 'https://www.linkedin.com/in/moosa-ishfaq/';

const platformLabel = (platform: string | undefined): string => {
  if (platform === 'windows') return 'this Windows machine';
  if (platform === 'macos') return 'this Mac';
  return 'this machine';
};

/** One dot per activity category, using only semantic tokens. */
const ACTIVITY_TONE: Record<string, string> = {
  system: 'bg-fg-subtle',
  project: 'bg-accent',
  service: 'bg-running-dot',
  package: 'bg-accent-2',
  profile: 'bg-warn-dot',
  docker: 'bg-danger-dot',
};

export const DashboardPage = () => {
  const dispatch = useAppDispatch();
  const { data, isPending, isError, error, isFetching, refetch, lastUpdated } = useSystemMetrics();
  const { data: serviceData } = useServices();
  const services = serviceData ?? [];
  const running = services.filter((s) => s.status === 'started').length;
  // Running first: the panel is for "what is up right now", not discovery order.
  const sortedServices = [...services].sort(
    (a, b) => Number(b.status === 'started') - Number(a.status === 'started'),
  );
  const activity = useActivity(8);
  const events = activity.data ?? [];
  // The Dashboard shows the same listening sockets the Ports tab owns; the hook
  // is enabled explicitly because the Ports tab is not the active one here.
  const isDashboard = useAppSelector((s) => s.ui.activeTab === 'dashboard');
  const { data: portData, isPending: portsPending } = usePorts(true, isDashboard);
  const listeningPorts = [...(portData ?? [])].sort((a, b) => a.port - b.port);
  const metricOrder = useAppSelector((s) => s.settings.metricOrder);
  const redisAction = useRedisServiceAction();

  // Port conflict badges: ask Rust once for every discovered service port.
  const servicePorts = services.map((s) => s.port).filter((p): p is number => p != null);
  const ownPids = services.map((s) => s.pid).filter((p): p is number => p != null);
  const { data: conflictData } = usePortConflicts(servicePorts, ownPids);
  const conflictsByPort = new Map((conflictData ?? []).map((c) => [c.port, c]));

  const redis = services.find((s) => /(^|[-_ ])(redis|valkey)/i.test(s.name));
  const redisRunning = redis?.status === 'started';

  // Links belong in the user's browser: navigating the webview to an external
  // site would replace the console with a page that has no way back.
  const openDeveloperProfile = () => {
    ipcVoid(CMD.OPEN_EXTERNAL_URL, { url: DEVELOPER_URL }).catch((cause: unknown) => {
      toast.error(cause instanceof Error ? cause.message : 'Could not open the browser');
    });
  };

  // Drag-reorder of metric cards; committed on drop so a mid-drag re-render
  // doesn't cancel the native drag.
  const [dragMetric, setDragMetric] = useState<MetricIds | null>(null);
  const [overMetric, setOverMetric] = useState<MetricIds | null>(null);

  const commitMetricDrop = (target: MetricIds) => {
    const from = dragMetric;
    setDragMetric(null);
    setOverMetric(null);
    if (!from || from === target) return;
    const next = metricOrder.filter((id) => id !== from);
    next.splice(next.indexOf(target), 0, from);
    dispatch(setMetricOrder(next));
  };

  const dragProps = (id: MetricIds) => ({
    isDragging: dragMetric === id,
    isOver: overMetric === id,
    onDragStart: () => setDragMetric(id),
    onDragOver: () => setOverMetric(id),
    onDrop: () => commitMetricDrop(id),
    onDragEnd: () => {
      setDragMetric(null);
      setOverMetric(null);
    },
  });

  const memoryPercent =
    data?.memoryUsedBytes != null && data.memoryTotalBytes
      ? (data.memoryUsedBytes / data.memoryTotalBytes) * 100
      : null;
  const diskUsedBytes =
    data?.diskTotalBytes != null && data.diskFreeBytes != null
      ? data.diskTotalBytes - data.diskFreeBytes
      : null;
  const diskPercent =
    diskUsedBytes != null && data?.diskTotalBytes
      ? (diskUsedBytes / data.diskTotalBytes) * 100
      : null;

  // History for the sparkline rail. Lives here, not in the card, so reordering
  // the grid never resets what has already been sampled.
  const cpuSeries = useSeries(data?.cpuPercent);
  const memorySeries = useSeries(memoryPercent);
  const diskSeries = useSeries(diskPercent);
  const processSeries = useSeries(data?.processCount);
  const portSeries = useSeries(data?.listenerCount);
  const serviceSeries = useSeries(services.length > 0 ? running : null);

  const metricSpecs: Record<
    MetricIds,
    {
      label: string;
      value: string;
      hint?: string;
      percent?: number | null;
      series: number[];
      seriesMin?: number;
      seriesMax?: number;
      icon: React.ReactNode;
    }
  > | null = data
    ? {
        cpu: {
          label: 'CPU',
          value: formatPercent(data.cpuPercent),
          hint: 'across all cores',
          percent: data.cpuPercent,
          series: cpuSeries,
          seriesMin: 0,
          seriesMax: 100,
          icon: <Cpu className="h-4 w-4" />,
        },
        memory: {
          label: 'Memory',
          value: data.memoryUsedBytes != null ? `${formatBytes(data.memoryUsedBytes)} used` : '—',
          hint:
            data.memoryTotalBytes != null
              ? `${formatBytes(data.memoryTotalBytes)} total`
              : 'total unavailable',
          percent: memoryPercent,
          series: memorySeries,
          seriesMin: 0,
          seriesMax: 100,
          icon: <Boxes className="h-4 w-4" />,
        },
        disk: {
          label: 'Disk',
          value: data.diskFreeBytes != null ? `${formatBytes(data.diskFreeBytes)} free` : '—',
          hint:
            data.diskTotalBytes != null
              ? `${formatBytes(data.diskTotalBytes)} total`
              : 'total unavailable',
          percent: diskPercent,
          series: diskSeries,
          seriesMin: 0,
          seriesMax: 100,
          icon: <HardDrive className="h-4 w-4" />,
        },
        processes: {
          label: 'Processes',
          value: data.processCount != null ? String(data.processCount) : '—',
          hint: 'running on this machine',
          series: processSeries,
          icon: <Activity className="h-4 w-4" />,
        },
        ports: {
          label: 'Listening ports',
          value: data.listenerCount != null ? String(data.listenerCount) : '—',
          hint: 'TCP listeners',
          series: portSeries,
          icon: <Network className="h-4 w-4" />,
        },
        services: {
          label: 'Services',
          value: `${running} / ${services.length}`,
          hint: 'running of discovered',
          series: serviceSeries,
          seriesMin: 0,
          seriesMax: Math.max(1, services.length),
          icon: <Package className="h-4 w-4" />,
        },
      }
    : null;

  const runningRatio = services.length > 0 ? (running / services.length) * 100 : 0;

  return (
    <div className="flex h-full flex-col">
      <header className="flex flex-wrap items-end justify-between gap-4 border-b border-border/80 bg-paper/40 px-6 py-4 backdrop-blur-xl">
        <div className="min-w-0">
          <div className="flex items-center gap-2.5">
            <h1 className="text-xl font-semibold tracking-tight text-fg">Dashboard</h1>
            <span className="inline-flex items-center gap-1.5 rounded-full border border-border bg-paper px-2 py-0.5 text-[10.5px] font-medium text-fg-muted">
              <span
                aria-hidden
                className={cn(
                  'h-1.5 w-1.5 rounded-full',
                  isError ? 'bg-danger-dot' : 'bg-running-dot',
                  isFetching && !isError && 'animate-pulse',
                )}
              />
              {isError ? 'Offline' : 'Live'}
            </span>
          </div>
          <p className="mt-0.5 text-[13px] text-fg-muted">
            Live view of {platformLabel(data?.platform)} — services, processes and resources.
          </p>
        </div>
        <div className="flex items-center gap-2">
          <Button
            variant="secondary"
            size="sm"
            onClick={() => void refetch()}
            disabled={isFetching}
          >
            <RefreshCw className={cn('h-3.5 w-3.5', isFetching && 'animate-spin')} />
            Refresh
          </Button>
          <Button variant="secondary" size="sm" onClick={() => dispatch(setActiveTab('ports'))}>
            <Network className="h-3.5 w-3.5" /> Ports
          </Button>
          <Button variant="secondary" size="sm" onClick={() => dispatch(setActiveTab('doctor'))}>
            <Activity className="h-3.5 w-3.5" /> Doctor
          </Button>
          <Button
            variant="secondary"
            size="sm"
            onClick={() =>
              dispatch(
                openTerminal({ formula: 'dashboard', title: 'Dashboard Terminal', kind: 'cli' }),
              )
            }
          >
            <Terminal className="h-3.5 w-3.5" /> Terminal
          </Button>
        </div>
      </header>

      <div className="min-h-0 flex-1 overflow-auto">
        <div className="flex flex-col gap-4 p-6 xl:grid xl:h-full xl:min-h-0 xl:grid-rows-[auto_auto_minmax(320px,1fr)_auto_auto]">
          <section>
            {isError && (
              <div className="mb-3 rounded-lg border border-danger/30 bg-danger-soft px-4 py-3 text-sm text-danger">
                {error instanceof Error ? error.message : 'Could not read system metrics'}
              </div>
            )}
            <div className="mb-2 flex items-baseline justify-between px-1">
              <h2 className="text-[11px] font-medium tracking-wider text-fg-subtle uppercase">
                System vitals
              </h2>
              <span className="text-[11px] text-fg-subtle">Drag a card to reorder</span>
            </div>
            <div className="grid grid-cols-2 gap-3 md:grid-cols-3 2xl:grid-cols-6">
              {isError && !metricSpecs ? (
                <p className="col-span-full rounded-xl border border-dashed border-border px-4 py-6 text-center text-sm text-fg-subtle">
                  System metrics are unavailable right now — try Refresh.
                </p>
              ) : isPending || !metricSpecs ? (
                SKELETON_CARDS.map((i) => (
                  <div
                    key={i}
                    className="h-[124px] animate-pulse rounded-xl border border-border bg-paper"
                    aria-hidden
                  />
                ))
              ) : (
                metricOrder.map((id) => (
                  <MetricCard key={id} {...metricSpecs[id]} {...dragProps(id)} />
                ))
              )}
            </div>
          </section>

          <section>
            <div className="mb-2 flex items-baseline justify-between px-1">
              <h2 className="text-[11px] font-medium tracking-wider text-fg-subtle uppercase">
                Quick actions
              </h2>
              <span className="text-[11px] text-fg-subtle">Everyday shortcuts</span>
            </div>
            <div className="grid grid-cols-2 gap-2.5 md:grid-cols-3 2xl:grid-cols-6">
              <ActionTile
                icon={<Package className="h-4 w-4" />}
                title="Services"
                hint="Start, stop, logs"
                onClick={() => dispatch(setActiveTab('services'))}
              />
              <ActionTile
                icon={<Play className="h-4 w-4" />}
                title="Profiles"
                hint="Start a whole stack"
                onClick={() => dispatch(setActiveTab('profiles'))}
              />
              <ActionTile
                icon={<KeyRound className="h-4 w-4" />}
                title="Vault"
                hint="Passwords & secrets"
                onClick={() => dispatch(setActiveTab('credentials'))}
              />
              <ActionTile
                icon={<FileText className="h-4 w-4" />}
                title="Notepad"
                hint="Scratch buffer"
                onClick={() => dispatch(setActiveTab('notepad'))}
              />
              <ActionTile
                icon={<FolderKanban className="h-4 w-4" />}
                title="Projects"
                hint="Dev servers & git"
                onClick={() => dispatch(setActiveTab('projects'))}
              />
              <ActionTile
                icon={<Database className="h-4 w-4" />}
                title="Databases"
                hint="Browse & query"
                onClick={() => dispatch(setActiveTab('databases'))}
              />
            </div>
          </section>

          <div className="grid grid-cols-1 gap-4 xl:min-h-0 xl:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
            <div className="flex min-h-0 flex-col gap-4">
              <section className="flex shrink-0 flex-col overflow-hidden rounded-xl border border-border bg-paper shadow-card">
                <header className="flex items-center justify-between gap-3 border-b border-border px-4 py-2.5">
                  <h2 className="flex items-baseline gap-2 text-sm font-semibold text-fg">
                    Services
                    <span className="text-[11px] font-normal text-fg-subtle tabular-nums">
                      {running} of {services.length} running
                    </span>
                  </h2>
                  <div className="flex items-center gap-3">
                    <div
                      className="hidden h-1.5 w-28 overflow-hidden rounded-full bg-list sm:block"
                      role="presentation"
                    >
                      <div
                        className="h-full rounded-full bg-linear-to-r from-accent to-accent-2 transition-[width] duration-500"
                        style={{ width: `${runningRatio}%` }}
                      />
                    </div>
                    {redis && (
                      <button
                        type="button"
                        disabled={redisAction.isPending}
                        onClick={() =>
                          redisAction.mutate({
                            action: redisRunning ? 'stop' : 'start',
                            name: redis.name,
                          })
                        }
                        title={`${redisRunning ? 'Stop' : 'Start'} ${redis.name}`}
                        className={cn(
                          'flex items-center gap-1 text-xs font-medium hover:underline focus-visible:ring-2 focus-visible:ring-accent focus-visible:outline-none disabled:pointer-events-none disabled:opacity-50',
                          redisRunning ? 'text-danger' : 'text-accent',
                        )}
                      >
                        <Power className="h-3 w-3" aria-hidden />
                        {redisRunning ? 'Stop' : 'Start'} {redis.name}
                      </button>
                    )}
                    <button
                      type="button"
                      className="flex items-center gap-1 text-xs font-medium text-accent hover:underline focus-visible:ring-2 focus-visible:ring-accent focus-visible:outline-none"
                      onClick={() => dispatch(setActiveTab('services'))}
                    >
                      Open Services
                      <ArrowUpRight className="h-3 w-3" aria-hidden />
                    </button>
                  </div>
                </header>
                {services.length === 0 ? (
                  <p className="px-4 py-8 text-sm text-fg-muted">
                    No services discovered yet. Open Services to see what this machine offers.
                  </p>
                ) : (
                  <div className="p-3">
                    <ul className="grid grid-cols-1 gap-2 sm:grid-cols-2 2xl:grid-cols-3">
                      {sortedServices.slice(0, MAX_LISTED_SERVICES).map((service) => {
                        const conflict =
                          service.port != null ? conflictsByPort.get(service.port) : undefined;
                        const isRunning = service.status === 'started';
                        return (
                          <li
                            key={service.name}
                            className={cn(
                              'flex items-start gap-2.5 rounded-lg border px-3 py-2.5 transition-colors',
                              isRunning
                                ? 'border-running/25 bg-running-soft/50'
                                : 'border-border/70 bg-list/30 hover:bg-list/50',
                            )}
                          >
                            <span
                              aria-hidden
                              className={cn(
                                'mt-1.5 h-2 w-2 shrink-0 rounded-full',
                                isRunning ? 'bg-running-dot' : 'bg-fg-subtle/30',
                              )}
                            />
                            <div className="min-w-0 flex-1">
                              <div className="truncate text-[13px] font-medium text-fg">
                                {service.name}
                              </div>
                              <div className="mt-0.5 truncate text-[11px] text-fg-subtle tabular-nums">
                                {service.port != null
                                  ? `port ${service.port}`
                                  : service.pid != null
                                    ? `pid ${service.pid}`
                                    : 'not running'}
                              </div>
                              {conflict && (
                                <div
                                  className="mt-0.5 truncate text-[11px] text-danger"
                                  title={`Held by ${conflict.name} (pid ${conflict.pid})`}
                                >
                                  ⚠ {conflict.name} holds it
                                </div>
                              )}
                            </div>
                            <StatusChip status={mapStatus(service)} />
                          </li>
                        );
                      })}
                    </ul>
                  </div>
                )}
              </section>

              <section className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-xl border border-border bg-paper shadow-card">
                <header className="flex items-center justify-between gap-3 border-b border-border px-4 py-2.5">
                  <h2 className="flex items-baseline gap-2 text-sm font-semibold text-fg">
                    Listening ports
                    <span className="text-[11px] font-normal text-fg-subtle tabular-nums">
                      {listeningPorts.length} TCP
                    </span>
                  </h2>
                  <button
                    type="button"
                    className="flex items-center gap-1 text-xs font-medium text-accent hover:underline focus-visible:ring-2 focus-visible:ring-accent focus-visible:outline-none"
                    onClick={() => dispatch(setActiveTab('ports'))}
                  >
                    Open Ports
                    <ArrowUpRight className="h-3 w-3" aria-hidden />
                  </button>
                </header>
                {portsPending ? (
                  <p className="px-4 py-6 text-sm text-fg-muted">Reading listening sockets…</p>
                ) : listeningPorts.length === 0 ? (
                  <p className="px-4 py-6 text-sm text-fg-subtle">
                    Nothing is listening right now. Apps that open a port will show up here.
                  </p>
                ) : (
                  <ul className="min-h-0 flex-1 divide-y divide-border/50 overflow-auto">
                    {listeningPorts.map((entry) => (
                      <li
                        key={`${entry.proto}-${entry.port}-${entry.pid}`}
                        className="flex items-center gap-3 px-4 py-[7px] transition-colors hover:bg-list/40"
                      >
                        <span className="w-11 shrink-0 text-[12px] font-medium text-fg tabular-nums">
                          {entry.port}
                        </span>
                        <span className="w-8 shrink-0 text-[10px] font-medium tracking-wide text-fg-subtle uppercase">
                          {entry.proto}
                        </span>
                        <span className="min-w-0 flex-1 truncate text-[12px] text-fg-muted">
                          {entry.command}
                        </span>
                        <span className="shrink-0 text-[11px] text-fg-subtle tabular-nums">
                          pid {entry.pid}
                        </span>
                      </li>
                    ))}
                  </ul>
                )}
              </section>
            </div>

            <section className="flex min-h-0 flex-col overflow-hidden rounded-xl border border-border bg-paper shadow-card">
              <header className="flex items-center justify-between gap-3 border-b border-border px-4 py-2.5">
                <h2 className="text-sm font-semibold text-fg">Recent activity</h2>
                <button
                  type="button"
                  className="flex items-center gap-1 text-xs font-medium text-accent hover:underline focus-visible:ring-2 focus-visible:ring-accent focus-visible:outline-none"
                  onClick={() => dispatch(setActiveTab('activity'))}
                >
                  Open
                  <ArrowUpRight className="h-3 w-3" aria-hidden />
                </button>
              </header>
              {activity.isPending ? (
                <p className="px-4 py-6 text-sm text-fg-muted">Reading the log…</p>
              ) : events.length === 0 ? (
                <p className="px-4 py-6 text-sm text-fg-subtle">
                  Nothing logged yet. Starting a project or service records it here.
                </p>
              ) : (
                <ul className="min-h-0 flex-1 divide-y divide-border/60 overflow-auto">
                  {events.map((event) => (
                    <li key={event.id} className="flex items-start gap-2.5 px-4 py-2.5">
                      <span
                        aria-hidden
                        className={cn(
                          'mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full',
                          ACTIVITY_TONE[event.category] ?? 'bg-fg-subtle',
                        )}
                      />
                      <div className="min-w-0 flex-1">
                        <div className="flex items-baseline justify-between gap-2">
                          <span className="truncate text-[12.5px] font-medium text-fg">
                            {event.title}
                          </span>
                          <time className="shrink-0 text-[10.5px] text-fg-subtle tabular-nums">
                            {formatRelative(event.timestampMs)}
                          </time>
                        </div>
                        <p className="mt-0.5 line-clamp-2 text-[11px] leading-snug text-fg-subtle">
                          {event.message}
                        </p>
                      </div>
                    </li>
                  ))}
                </ul>
              )}
            </section>
          </div>

          <RuntimesPanel />

          <footer className="mt-1 flex flex-wrap items-center justify-center gap-x-2 gap-y-1 border-t border-border pt-4 text-center text-xs text-fg-subtle">
            <span>
              Last updated{' '}
              {lastUpdated ? (
                <time dateTime={lastUpdated.toISOString()} className="text-fg-muted tabular-nums">
                  {lastUpdated.toLocaleString()}
                </time>
              ) : (
                <span className="text-fg-muted">—</span>
              )}
            </span>
            <span aria-hidden>·</span>
            <span>
              Developed by{' '}
              <a
                href={DEVELOPER_URL}
                onClick={(event) => {
                  event.preventDefault();
                  openDeveloperProfile();
                }}
                title="Open in your browser"
                className="font-medium text-fg-muted underline decoration-border underline-offset-2 transition-colors hover:text-fg hover:decoration-fg-subtle focus-visible:ring-2 focus-visible:ring-accent focus-visible:outline-none"
              >
                Moosa Ishfaq
              </a>
            </span>
          </footer>
        </div>
      </div>
    </div>
  );
};
