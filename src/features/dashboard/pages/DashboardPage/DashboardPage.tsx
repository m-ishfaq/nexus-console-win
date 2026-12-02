import { useState } from 'react';
import { toast } from 'sonner';
import {
  Activity,
  Boxes,
  Cpu,
  HardDrive,
  Network,
  Package,
  RefreshCw,
  Settings,
  Terminal,
} from 'lucide-react';
import { useAppDispatch, useAppSelector } from '@/shared/state/hooks';
import { setActiveTab } from '@/shared/state/uiSlice';
import { setMetricOrder, type MetricIds } from '@/shared/state/settingsSlice';
import { mapStatus, useRedisServiceAction, useServices } from '@/shared/brew';
import { openTerminal } from '@/shared/state/terminalsSlice';
import { CMD, ipcVoid } from '@/shared/tauri';
import { formatBytes, formatPercent } from '@/shared/lib/format';
import { Button } from '@/shared/ui/Button';
import { StatusChip } from '@/shared/ui/StatusChip';
import { RuntimesPanel } from '@/features/runtime';
import { usePortConflicts } from '@/features/ports/api/usePortConflicts';
import { ActionTile } from '../../components/ActionTile';
import { MetricCard } from '../../components/MetricCard';
import { useSystemMetrics } from '../../api/useSystemMetrics';

const SKELETON_CARDS = Array.from({ length: 6 }, (_, i) => i);
const MAX_LISTED_SERVICES = 8;
const DEVELOPER_URL = 'https://www.linkedin.com/in/moosa-ishfaq/';

const platformLabel = (platform: string | undefined): string => {
  if (platform === 'windows') return 'this Windows machine';
  if (platform === 'macos') return 'this Mac';
  return 'this machine';
};

export const DashboardPage = () => {
  const dispatch = useAppDispatch();
  const { data, isPending, isError, error, isFetching, refetch, lastUpdated } = useSystemMetrics();
  const { data: serviceData } = useServices();
  const services = serviceData ?? [];
  const running = services.filter((s) => s.status === 'started').length;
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

  const metricSpecs: Record<
    MetricIds,
    { label: string; value: string; hint?: string; percent?: number | null; icon: React.ReactNode }
  > | null = data
    ? {
        cpu: {
          label: 'CPU',
          value: formatPercent(data.cpuPercent),
          hint: 'across all cores',
          percent: data.cpuPercent,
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
          icon: <HardDrive className="h-4 w-4" />,
        },
        processes: {
          label: 'Processes',
          value: data.processCount != null ? String(data.processCount) : '—',
          hint: 'running on this machine',
          icon: <Activity className="h-4 w-4" />,
        },
        ports: {
          label: 'Listening ports',
          value: data.listenerCount != null ? String(data.listenerCount) : '—',
          hint: 'TCP listeners',
          icon: <Network className="h-4 w-4" />,
        },
        services: {
          label: 'Services',
          value: `${running} / ${services.length}`,
          hint: 'running of discovered',
          icon: <Package className="h-4 w-4" />,
        },
      }
    : null;

  return (
    <div className="flex h-full flex-col">
      <header className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper/50 px-6 py-4 backdrop-blur-xl">
        <div>
          <h1 className="text-lg font-semibold tracking-tight text-fg">Dashboard</h1>
          <p className="text-sm text-fg-muted">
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
            <RefreshCw className={`h-3.5 w-3.5 ${isFetching ? 'animate-spin' : ''}`} />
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

      <div className="min-h-0 flex-1 space-y-6 overflow-auto p-6">
        {isError ? (
          <div className="rounded-lg border border-danger/30 bg-danger-soft px-4 py-3 text-sm text-danger">
            {error instanceof Error ? error.message : 'Could not read system metrics'}
          </div>
        ) : (
          <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 xl:grid-cols-3">
            {isPending || !metricSpecs
              ? SKELETON_CARDS.map((i) => (
                  <div
                    key={i}
                    className="h-[118px] animate-pulse rounded-xl border border-border bg-paper"
                    aria-hidden
                  />
                ))
              : metricOrder.map((id) => (
                  <MetricCard key={id} {...metricSpecs[id]} {...dragProps(id)} />
                ))}
          </div>
        )}

        <section className="overflow-hidden rounded-xl border border-border bg-paper shadow-card">
          <header className="flex items-center justify-between border-b border-border px-4 py-3">
            <h2 className="text-sm font-semibold text-fg">
              Services
              <span className="ml-2 font-normal text-fg-subtle tabular-nums">
                {running} of {services.length} running
              </span>
            </h2>
            <button
              type="button"
              className="text-xs text-accent hover:underline"
              onClick={() => dispatch(setActiveTab('services'))}
            >
              Open Services
            </button>
          </header>
          {services.length === 0 ? (
            <p className="px-4 py-6 text-sm text-fg-muted">
              No services discovered yet. Open Services to see what this machine offers.
            </p>
          ) : (
            <ul className="grid grid-cols-1 gap-2.5 p-3 sm:grid-cols-2 xl:grid-cols-3 2xl:grid-cols-4">
              {services.slice(0, MAX_LISTED_SERVICES).map((service) => {
                const conflict =
                  service.port != null ? conflictsByPort.get(service.port) : undefined;
                return (
                  <li
                    key={service.name}
                    className="flex items-start justify-between gap-2 rounded-lg border border-border/70 bg-list/40 px-3 py-2.5"
                  >
                    <div className="min-w-0">
                      <div className="truncate text-[13px] font-medium text-fg">{service.name}</div>
                      <div className="mt-0.5 text-[11px] text-fg-subtle tabular-nums">
                        {service.port != null
                          ? `port ${service.port}`
                          : service.pid != null
                            ? `pid ${service.pid}`
                            : 'not running'}
                        {conflict && (
                          <span
                            className="ml-1.5 text-danger"
                            title={`Held by ${conflict.name} (pid ${conflict.pid})`}
                          >
                            ⚠ {conflict.name} holds it
                          </span>
                        )}
                      </div>
                    </div>
                    <StatusChip status={mapStatus(service)} />
                  </li>
                );
              })}
            </ul>
          )}
        </section>

        <section>
          <h2 className="mb-2 px-1 text-[11px] font-medium tracking-wider text-fg-subtle uppercase">
            Quick actions
          </h2>
          <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-3 xl:grid-cols-5">
            <ActionTile
              icon={<Package className="h-4 w-4" />}
              title="Manage services"
              hint="Start, stop, logs"
              onClick={() => dispatch(setActiveTab('services'))}
            />
            {redis && (
              <ActionTile
                tone={redisRunning ? 'danger' : 'accent'}
                icon={<Activity className="h-4 w-4" />}
                title={redisRunning ? `Stop ${redis.name}` : `Start ${redis.name}`}
                hint={redisRunning ? 'Service is running' : 'Service is stopped'}
                disabled={redisAction.isPending}
                onClick={() =>
                  redisAction.mutate({ action: redisRunning ? 'stop' : 'start', name: redis.name })
                }
              />
            )}
            <ActionTile
              icon={<Network className="h-4 w-4" />}
              title="Ports & processes"
              hint="Who is listening"
              onClick={() => dispatch(setActiveTab('ports'))}
            />
            <ActionTile
              icon={<Activity className="h-4 w-4" />}
              title="Diagnostics"
              hint="Run the doctor"
              onClick={() => dispatch(setActiveTab('doctor'))}
            />
            <ActionTile
              icon={<Settings className="h-4 w-4" />}
              title="Settings"
              hint="Modules and features"
              onClick={() => dispatch(setActiveTab('settings'))}
            />
          </div>
        </section>

        <RuntimesPanel />

        <footer className="mt-6 flex flex-wrap items-center justify-center gap-x-2 gap-y-1 border-t border-border pt-4 text-center text-xs text-fg-subtle">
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
  );
};
