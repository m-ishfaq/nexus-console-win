import { Container, Play, RefreshCw, Square } from 'lucide-react';
import { toast } from 'sonner';
import { confirmBulk } from '@/shared/tauri';
import { Button } from '@/shared/ui/Button';
import { EmptyState } from '@/shared/ui/EmptyState';
import { StatusChip } from '@/shared/ui/StatusChip';
import type { DockerContainer } from '../../api/docker.schema';
import { useDockerContainers, useDockerStatus } from '../../api/useDocker';
import { useDockerStart, useDockerStartEngine, useDockerStop } from '../../api/useDockerActions';

const SKELETON_ROWS = [0, 1, 2];

const RowsSkeleton = () => (
  <div aria-hidden>
    {SKELETON_ROWS.map((i) => (
      <div
        key={i}
        className="flex items-center justify-between gap-4 border-b border-border px-4 py-3"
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

interface ContainerRowProps {
  container: DockerContainer;
  isPending: boolean;
  onStart: (name: string) => void;
  onStop: (name: string) => void;
}

const ContainerRow = ({ container, isPending, onStart, onStop }: ContainerRowProps) => {
  const running = container.state === 'running';
  return (
    <li className="flex items-start justify-between gap-4 border-b border-border px-4 py-3 last:border-b-0">
      <div className="min-w-0">
        <p className="truncate text-sm font-medium text-fg">{container.name}</p>
        <p className="truncate font-mono text-xs text-fg-muted">{container.image}</p>
        {container.ports.length > 0 && (
          <p className="mt-1 truncate font-mono text-xs text-fg-subtle">
            {container.ports.join(' · ')}
          </p>
        )}
      </div>
      <div className="flex shrink-0 flex-col items-end gap-1">
        <StateBadge state={container.state} />
        <span className="text-xs text-fg-subtle">{container.status}</span>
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
        <div>
          <h1 className="text-lg font-semibold tracking-tight text-fg">Docker</h1>
          <p className="text-sm text-fg-muted tabular-nums">{subtitle}</p>
        </div>
        <Button
          variant="secondary"
          size="sm"
          onClick={() => void status.refetch()}
          disabled={status.isFetching}
        >
          <RefreshCw className={`h-3.5 w-3.5 ${status.isFetching ? 'animate-spin' : ''}`} />
          Refresh
        </Button>
      </header>

      <div className="min-h-0 flex-1 space-y-6 overflow-auto p-6">
        {status.isError ? (
          <div className="rounded-lg border border-danger/30 bg-danger-soft px-4 py-3 text-sm text-danger">
            {status.error instanceof Error ? status.error.message : 'Could not read Docker state'}
          </div>
        ) : (
          <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
            <div className="rounded-xl border border-border bg-paper px-4 py-3">
              <p className="text-xs text-fg-subtle">Engine</p>
              <div className="mt-1">
                {status.isPending || !data ? (
                  <span className="text-sm text-fg-muted">—</span>
                ) : (
                  <StatusChip
                    status={
                      !data.cliInstalled
                        ? 'notInstalled'
                        : data.engineRunning
                          ? 'running'
                          : 'stopped'
                    }
                  />
                )}
              </div>
            </div>
            <div className="rounded-xl border border-border bg-paper px-4 py-3">
              <p className="text-xs text-fg-subtle">CLI</p>
              <p className="mt-1 text-sm text-fg tabular-nums">{data?.cliVersion ?? '—'}</p>
            </div>
            <div className="rounded-xl border border-border bg-paper px-4 py-3">
              <p className="text-xs text-fg-subtle">Compose</p>
              <p className="mt-1 text-sm text-fg tabular-nums">{data?.composeVersion ?? '—'}</p>
            </div>
          </div>
        )}

        {!status.isPending && data && !data.cliInstalled ? (
          <div className="overflow-hidden rounded-xl border border-border bg-paper">
            <EmptyState
              icon={<Container className="h-8 w-8" />}
              title="Docker isn't installed"
              description="Install Docker Desktop (or the Docker engine for your platform) and this page will list its containers."
            />
          </div>
        ) : !status.isPending && data && !data.engineRunning ? (
          <div className="overflow-hidden rounded-xl border border-border bg-paper">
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
          <div className="overflow-hidden rounded-xl border border-border bg-paper">
            {containers.isPending ? (
              <RowsSkeleton />
            ) : containers.isError ? (
              <div className="px-4 py-6">
                <p className="text-sm font-medium text-fg">Couldn&rsquo;t list containers</p>
                <p className="mt-1 text-sm text-fg-muted">
                  {containers.error instanceof Error
                    ? containers.error.message
                    : 'The Docker CLI did not return a container list.'}
                </p>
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
