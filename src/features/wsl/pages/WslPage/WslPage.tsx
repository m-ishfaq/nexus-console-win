import { useState } from 'react';
import { HardDrive, Play, Power, RefreshCw, Square, TerminalSquare } from 'lucide-react';
import { toast } from 'sonner';
import { confirmBulk } from '@/shared/tauri';
import { cn } from '@/shared/lib/cn';
import { Button } from '@/shared/ui/Button';
import { EmptyState } from '@/shared/ui/EmptyState';
import { ErrorPanel } from '@/shared/ui/ErrorPanel';
import { Spinner } from '@/shared/ui/Spinner';
import { StatusChip } from '@/shared/ui/StatusChip';
import { openTerminal } from '@/shared/state/terminalsSlice';
import { useAppDispatch } from '@/shared/state/hooks';
import { useWslShutdown, useWslStart, useWslStatus, useWslTerminate } from '../../api/wsl';
import type { WslDistro } from '../../api/wsl.schema';

/** WSL reports free-form states; the chip only knows the service vocabulary. */
const chipStatus = (state: string) => {
  if (state === 'Running') return 'running' as const;
  if (state === 'Stopped') return 'stopped' as const;
  return 'starting' as const;
};

const statCard =
  'flex items-baseline gap-1.5 rounded-lg border border-border/70 bg-list/30 px-2.5 py-1';

export const WslPage = () => {
  const { data, isPending, isError, error, refetch, isFetching } = useWslStatus();
  const start = useWslStart();
  const terminate = useWslTerminate();
  const shutdown = useWslShutdown();
  const dispatch = useAppDispatch();
  const [pendingName, setPendingName] = useState<string | null>(null);

  const act = async (distro: WslDistro, action: 'start' | 'terminate') => {
    if (action === 'terminate') {
      const ok = await confirmBulk({
        title: `Terminate ${distro.name}?`,
        message: `Every process running inside ${distro.name} is stopped immediately. Unsaved work in that distro is lost.`,
        action: 'Terminate',
        destructive: true,
      }).catch(() => false);
      if (!ok) return;
    }
    setPendingName(distro.name);
    const mutation = action === 'start' ? start : terminate;
    mutation.mutate(distro.name, {
      onSuccess: () =>
        toast.success(`${action === 'start' ? 'Started' : 'Terminated'} ${distro.name}`),
      onError: (e) => toast.error(e instanceof Error ? e.message : 'WSL command failed'),
      onSettled: () => setPendingName(null),
    });
  };

  const shutdownAll = async () => {
    const ok = await confirmBulk({
      title: 'Shut down WSL?',
      message:
        'Every running distro is terminated and the WSL virtual machine stops. Unsaved work inside them is lost.',
      action: 'Shut down',
      destructive: true,
    }).catch(() => false);
    if (!ok) return;
    shutdown.mutate(undefined, {
      onSuccess: () => toast.success('WSL shut down'),
      onError: (e) => toast.error(e instanceof Error ? e.message : 'WSL shutdown failed'),
    });
  };

  const distros = data?.distros ?? [];
  const running = distros.filter((d) => d.state === 'Running').length;
  const stopped = distros.filter((d) => d.state === 'Stopped').length;
  const transitional = distros.length - running - stopped;
  const defaultDistro = distros.find((d) => d.isDefault);

  return (
    <div className="flex h-full flex-col">
      <header className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper/50 px-6 py-4 backdrop-blur-xl">
        <div className="flex min-w-0 items-center gap-3">
          <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-accent-2-soft text-accent-2 shadow-xs">
            <TerminalSquare className="h-5 w-5" aria-hidden />
          </span>
          <div className="min-w-0">
            <h1 className="text-lg font-semibold tracking-tight text-fg">WSL</h1>
            <p className="truncate text-sm text-fg-muted">
              Linux distros on this machine, read from <code>wsl.exe</code>
              {data?.version ? ` · WSL ${data.version}` : ''}
            </p>
          </div>
        </div>
        <div className="flex items-center gap-2">
          <Button
            variant="secondary"
            size="sm"
            onClick={() => void refetch()}
            disabled={isFetching}
          >
            <RefreshCw className={cn('h-3.5 w-3.5', isFetching && 'animate-spin')} /> Refresh
          </Button>
          <Button
            variant="dangerOutline"
            size="sm"
            disabled={running === 0 || shutdown.isPending}
            onClick={() => void shutdownAll()}
          >
            <Power className="h-3.5 w-3.5" /> Shut down all
          </Button>
        </div>
      </header>

      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper px-6 py-2.5">
        <dl className="flex flex-wrap items-center gap-1.5">
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Distros
            </dt>
            <dd className="text-sm font-semibold text-fg tabular-nums">{distros.length}</dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Running
            </dt>
            <dd className="text-sm font-semibold text-running tabular-nums">{running}</dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Stopped
            </dt>
            <dd className="text-sm font-semibold text-fg tabular-nums">{stopped}</dd>
          </div>
          {transitional > 0 && (
            <div className={statCard}>
              <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
                Transitional
              </dt>
              <dd className="text-sm font-semibold text-warn tabular-nums">{transitional}</dd>
            </div>
          )}
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Default
            </dt>
            <dd className="text-sm font-semibold text-accent tabular-nums">
              {defaultDistro?.name ?? '—'}
            </dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">WSL</dt>
            <dd className="text-sm font-semibold text-fg tabular-nums">{data?.version ?? '—'}</dd>
          </div>
        </dl>
        <p className="hidden text-[11px] text-fg-subtle lg:block">
          Start launches a shell inside the distro · shutdown stops the whole WSL VM.
        </p>
      </div>

      <div className="min-h-0 flex-1 space-y-4 overflow-auto p-6">
        {isPending ? (
          <div className="flex h-full items-center justify-center">
            <Spinner />
          </div>
        ) : isError ? (
          <ErrorPanel
            error={error}
            fallback="Could not read WSL state"
            onRetry={() => void refetch()}
          />
        ) : !data?.cliAvailable ? (
          <div className="overflow-hidden rounded-xl border border-border bg-paper shadow-card">
            <EmptyState
              icon={<HardDrive className="h-8 w-8" />}
              title="WSL isn't installed"
              description="wsl.exe was not found on this machine. Install it from an elevated terminal with “wsl --install”, then refresh."
            />
          </div>
        ) : data.error ? (
          <div className="rounded-xl border border-warn/30 bg-warn-soft px-4 py-3 text-sm text-warn">
            <p className="font-medium">wsl.exe reported a problem</p>
            <p className="mt-1 text-fg-muted">{data.error}</p>
          </div>
        ) : distros.length === 0 ? (
          <div className="overflow-hidden rounded-xl border border-border bg-paper shadow-card">
            <EmptyState
              icon={<HardDrive className="h-8 w-8" />}
              title="No distros installed"
              description="WSL is present but has no distributions. Add one with “wsl --install -d Ubuntu”."
            />
          </div>
        ) : (
          <div className="overflow-hidden rounded-xl border border-border bg-paper shadow-card">
            <div className="flex items-center justify-between border-b border-border bg-list/30 px-4 py-2">
              <h2 className="text-[10.5px] font-medium tracking-wider text-fg-subtle uppercase">
                Distros
              </h2>
              <span className="text-[11px] text-fg-subtle tabular-nums">
                {running} of {distros.length} running
              </span>
            </div>
            <ul>
              {distros.map((distro) => {
                const isRunning = distro.state === 'Running';
                return (
                  <li
                    key={distro.name}
                    className="flex flex-wrap items-center justify-between gap-3 border-b border-border px-4 py-3 transition-colors last:border-0 hover:bg-list/30"
                  >
                    <div className="flex min-w-0 items-center gap-3">
                      <span
                        aria-hidden
                        className={cn(
                          'flex h-9 w-9 shrink-0 items-center justify-center rounded-lg ring-1',
                          isRunning
                            ? 'bg-running-soft text-running ring-running/20'
                            : 'bg-list text-fg-muted ring-border',
                        )}
                      >
                        <TerminalSquare className="h-4 w-4" />
                      </span>
                      <div className="min-w-0">
                        <div className="flex items-center gap-2">
                          <span className="truncate text-sm font-medium text-fg">
                            {distro.name}
                          </span>
                          {distro.isDefault && (
                            <span className="rounded-full bg-accent-soft px-2 py-0.5 text-[11px] font-medium text-accent">
                              default
                            </span>
                          )}
                          <StatusChip status={chipStatus(distro.state)} />
                          {distro.version != null && (
                            <span className="rounded-full bg-list px-2 py-0.5 text-[11px] text-fg-muted">
                              WSL {distro.version}
                            </span>
                          )}
                        </div>
                        <p className="mt-0.5 text-xs text-fg-subtle">
                          {distro.state}
                          {distro.state !== 'Running' && distro.state !== 'Stopped'
                            ? ' — WSL reports a transitional state'
                            : ''}
                        </p>
                      </div>
                    </div>
                    <div className="flex items-center gap-2">
                      <Button
                        variant="secondary"
                        size="sm"
                        disabled={pendingName === distro.name}
                        onClick={() => void act(distro, 'start')}
                      >
                        <Play className="h-3.5 w-3.5" /> Start
                      </Button>
                      <Button
                        variant="dangerGhost"
                        size="sm"
                        disabled={!isRunning || pendingName === distro.name}
                        onClick={() => void act(distro, 'terminate')}
                      >
                        <Square className="h-3.5 w-3.5" /> Terminate
                      </Button>
                      <Button
                        variant="ghost"
                        size="icon"
                        aria-label={`Open a terminal in ${distro.name}`}
                        title={`Open a terminal in ${distro.name}`}
                        onClick={() =>
                          dispatch(
                            openTerminal({
                              formula: `wsl:${distro.name}`,
                              title: distro.name,
                              kind: 'cli',
                            }),
                          )
                        }
                      >
                        <TerminalSquare className="h-4 w-4" />
                      </Button>
                    </div>
                  </li>
                );
              })}
            </ul>
          </div>
        )}

        {data?.cliAvailable && (
          <p className="text-xs text-fg-muted">
            “Start” launches a short-lived shell inside the distro — WSL marks a distro Running
            while it has processes. Disk size and path translation are not shown yet.
          </p>
        )}
      </div>
    </div>
  );
};
