import { Container, Play, RefreshCw, Square } from 'lucide-react';
import { toast } from 'sonner';
import { confirmBulk } from '@/shared/tauri';
import { Button } from '@/shared/ui/Button';
import { EmptyState } from '@/shared/ui/EmptyState';
import { ErrorPanel } from '@/shared/ui/ErrorPanel';
import { StatusChip } from '@/shared/ui/StatusChip';
import { cn } from '@/shared/lib/cn';
import type { DockerContainer } from '../../api/docker.schema';
import { useDockerContainers, useDockerStatus } from '../../api/useDocker';
import { useDockerStart, useDockerStartEngine, useDockerStop } from '../../api/useDockerActions';

const SKELETON_ROWS = [0, 1, 2];

const RowsSkeleton = () => (
  <div aria-hidden>
    {SKELETON_ROWS.map((i) => (
      <div
        key={i}
        className="flex items-center justify-between gap-4 border-b border-border px-4 py-3 last:border-b-0"
      >
        <div className="flex-1 space-y-2">
          <div className="h-4 w-40 animate-pulse rounded bg-list" />
          <div className="h-3 w-64 animate-pulse rounded bg-list" />
        </div>
        <div className="h-4 w-20 animate-pulse rounded bg-list" />
      </div>
    ))}
  </div>
);

const StateBadge = ({ state }: { state: string }) => (
  <StatusChip status={state === 'running' ? 'running' : 'stopped'} />
);

const statCard =
  'flex items-baseline gap-1.5 rounded-lg border border-border/70 bg-list/30 px-2.5 py-1';

interface ContainerRowProps {
  container: DockerContainer;
  isPending: boolean;
  onStart: (name: string) => void;
  onStop: (name: string) => void;
}

const ContainerRow = ({ container, isPending, onStart, onStop }: ContainerRowProps) => {
  const running = container.state === 'running';
  return (
    <li className="group flex items-center gap-3 border-b border-border px-4 py-3 transition-colors last:border-b-0 hover:bg-list/30">
      <span
        aria-hidden
        className={cn(
          'flex h-9 w-9 shrink-0 items-center justify-center rounded-lg ring-1',
          running
            ? 'bg-running-soft text-running ring-running/20'
            : 'bg-list text-fg-muted ring-border',
        )}
      >
        <Container className="h-4 w-4" />
      </span>

      <div className="min-w-0 flex-1">
        <div className="flex flex-wrap items-center gap-1.5">
          <p className="truncate text-sm font-medium text-fg" title={container.name}>
            {container.name}
          </p>
          <StateBadge state={container.state} />
          <span className="hidden truncate text-[11px] text-fg-subtle sm:inline">
            {container.status}
          </span>
        </div>
        <p
          className="mt-0.5 truncate font-mono text-[11.5px] text-fg-muted"
          title={container.image}
        >
          {container.image}
        </p>
        {container.ports.length > 0 && (
          <div className="mt-1 flex flex-wrap gap-1">
            {container.ports.map((port) => (
              <span
                key={port}
                className="rounded bg-list px-1.5 py-0.5 font-mono text-[10.5px] text-fg-subtle"
              >
                {port}
              </span>
            ))}
          </div>
        )}
      </div>

      <div className="flex shrink-0 items-center gap-2">
        {running ? (
          <Button
            variant="dangerGhost"
            size="sm"
            disabled={isPending}
            onClick={() => onStop(container.name)}
          >
            <Square className="h-3.5 w-3.5" /> Stop
          </Button>
        ) : (
          <Button
            variant="secondary"
            size="sm"
            disabled={isPending}
            onClick={() => onStart(container.name)}
          >
            <Play className="h-3.5 w-3.5" /> Start
          </Button>
        )}
      </div>
    </li>
  );
};

/** Docker: engine health, every container, and start/stop through the CLI.
 * Removing containers and images is deliberately not offered. */
export const DockerPage = () => {
  const status = useDockerStatus();
  const engineRunning = status.data?.engineRunning ?? false;
  const containers = useDockerContainers(engineRunning);
  const start = useDockerStart();
  const stop = useDockerStop();
  const startEngine = useDockerStartEngine();
  const rows = containers.data ?? [];
  const runningCount = rows.filter((c) => c.state === 'running').length;

  const startContainer = (name: string) =>
    start.mutate(name, {
      onSuccess: () => toast.success(`Started ${name}`),
      onError: (e) => toast.error(e instanceof Error ? e.message : 'docker start failed'),
    });

  const stopContainer = async (name: string) => {
    const ok = await confirmBulk({
      title: `Stop ${name}?`,
      message: `Docker is asked to stop “${name}”. The container's files stay on disk; only the running process ends.`,
      action: 'Stop container',
      destructive: true,
    }).catch(() => false);
    if (!ok) return;
    stop.mutate(name, {
      onSuccess: () => toast.success(`Stopped ${name}`),
      onError: (e) => toast.error(e instanceof Error ? e.message : 'docker stop failed'),
    });
  };

  const pendingName = start.isPending ? start.variables : stop.isPending ? stop.variables : null;

  const data = status.data;
  const subtitle = status.isPending
    ? 'Checking Docker…'
    : !data?.cliInstalled
      ? 'The Docker CLI is not installed on this machine.'
      : data.engineRunning
        ? `Engine ${data.serverVersion ?? 'running'} · ${rows.length} container${rows.length === 1 ? '' : 's'}`
        : `CLI ${data.cliVersion ?? 'installed'} · engine not running`;

  return (
    <div className="flex h-full flex-col">
      <header className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper/50 px-6 py-4 backdrop-blur-xl">
        <div className="flex min-w-0 items-center gap-3">
          <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-accent-soft text-accent shadow-xs">
            <Container className="h-5 w-5" aria-hidden />
          </span>
          <div className="min-w-0">
            <h1 className="text-lg font-semibold tracking-tight text-fg">Docker</h1>
            <p className="truncate text-sm text-fg-muted tabular-nums">{subtitle}</p>
          </div>
        </div>
        <Button
          variant="secondary"
          size="sm"
          onClick={() => void status.refetch()}
          disabled={status.isFetching}
        >
          <RefreshCw className={cn('h-3.5 w-3.5', status.isFetching && 'animate-spin')} />
          Refresh
        </Button>
      </header>

      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper px-6 py-2.5">
        <dl className="flex flex-wrap items-center gap-1.5">
          <div className={cn(statCard, 'items-center')}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Engine
            </dt>
            <dd>
              {status.isPending || !data ? (
                <span className="text-sm text-fg-muted">—</span>
              ) : (
                <StatusChip
                  status={
                    !data.cliInstalled ? 'notInstalled' : data.engineRunning ? 'running' : 'stopped'
                  }
                />
              )}
            </dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Containers
            </dt>
            <dd className="text-sm font-semibold text-fg tabular-nums">{rows.length}</dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Running
            </dt>
            <dd className="text-sm font-semibold text-running tabular-nums">{runningCount}</dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">CLI</dt>
            <dd className="text-sm font-semibold text-fg tabular-nums">
              {data?.cliVersion ?? '—'}
            </dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Compose
            </dt>
            <dd className="text-sm font-semibold text-fg tabular-nums">
              {data?.composeVersion ?? '—'}
            </dd>
          </div>
        </dl>
        <p className="hidden text-[11px] text-fg-subtle lg:block">
          Start and stop only — removing containers and images stays out of Nexus.
        </p>
      </div>

      <div className="min-h-0 flex-1 space-y-4 overflow-auto p-6">
        {status.isError ? (
          <ErrorPanel
            error={status.error}
            fallback="Could not read Docker state"
            onRetry={() => void status.refetch()}
          />
        ) : null}

        {!status.isPending && data && !data.cliInstalled ? (
          <div className="overflow-hidden rounded-xl border border-border bg-paper shadow-card">
            <EmptyState
              icon={<Container className="h-8 w-8" />}
              title="Docker isn't installed"
              description="Install Docker Desktop (or the Docker engine for your platform) and this page will list its containers."
            />
          </div>
        ) : !status.isPending && data && !data.engineRunning ? (
          <div className="overflow-hidden rounded-xl border border-border bg-paper shadow-card">
            <EmptyState
              icon={<Container className="h-8 w-8" />}
              title="Docker engine is not running"
              description={
                data.engineError ??
                'Start Docker Desktop (or the docker service) and this page will list its containers.'
              }
              action={
                <span className="flex flex-wrap items-center justify-center gap-2">
                  {data.cliInstalled && (
                    <Button
                      size="sm"
                      disabled={startEngine.isPending}
                      onClick={() =>
                        startEngine.mutate(undefined, {
                          onSuccess: () =>
                            toast.success(
                              'Starting Docker Desktop — the engine can take a minute to answer.',
                            ),
                          onError: (e) =>
                            toast.error(
                              e instanceof Error ? e.message : 'Could not start Docker Desktop',
                            ),
                        })
                      }
                    >
                      <Play className="h-3.5 w-3.5" />
                      Start Docker Desktop
                    </Button>
                  )}
                  <Button variant="secondary" size="sm" onClick={() => void status.refetch()}>
                    <RefreshCw className="h-3.5 w-3.5" />
                    Check again
                  </Button>
                </span>
              }
            />
          </div>
        ) : (
          <div className="overflow-hidden rounded-xl border border-border bg-paper shadow-card">
            {!containers.isPending && rows.length > 0 && (
              <div className="flex items-center justify-between gap-3 border-b border-border bg-list/30 px-4 py-2">
                <h2 className="text-[10.5px] font-medium tracking-wider text-fg-subtle uppercase">
                  Containers
                </h2>
                <span className="text-[11px] text-fg-subtle tabular-nums">
                  {runningCount} of {rows.length} running
                </span>
              </div>
            )}
            {containers.isPending ? (
              <RowsSkeleton />
            ) : containers.isError ? (
              <div className="p-4">
                <ErrorPanel
                  error={containers.error}
                  fallback="Couldn't list containers"
                  onRetry={() => void containers.refetch()}
                />
              </div>
            ) : rows.length === 0 ? (
              <EmptyState
                icon={<Container className="h-8 w-8" />}
                title="No containers"
                description="Containers appear here once they have been created, whether they are running or not."
              />
            ) : (
              <ul>
                {rows.map((container) => (
                  <ContainerRow
                    key={container.id}
                    container={container}
                    isPending={pendingName === container.name}
                    onStart={(name) => startContainer(name)}
                    onStop={(name) => void stopContainer(name)}
                  />
                ))}
              </ul>
            )}
          </div>
        )}
      </div>
    </div>
  );
};
