import { useState } from 'react';
import { HardDrive, Play, Power, RefreshCw, Square, TerminalSquare } from 'lucide-react';
import { toast } from 'sonner';
import { confirmBulk } from '@/shared/tauri';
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

  return (
    <div className="flex h-full flex-col">
      <header className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper/50 px-6 py-4 backdrop-blur-xl">
        <div>
          <h1 className="text-lg font-semibold tracking-tight text-fg">WSL</h1>
          <p className="text-sm text-fg-muted">
            Linux distros on this machine, read from <code>wsl.exe</code>
            {data?.version ? ` · WSL ${data.version}` : ''}
          </p>
        </div>
        <div className="flex items-center gap-2">
          <Button
            variant="secondary"
            size="sm"
            onClick={() => void refetch()}
            disabled={isFetching}
          >
            <RefreshCw className={`h-3.5 w-3.5 ${isFetching ? 'animate-spin' : ''}`} /> Refresh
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

      <div className="min-h-0 flex-1 overflow-auto p-6">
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
          <EmptyState
            icon={<HardDrive className="h-8 w-8" />}
            title="WSL isn't installed"
            description="wsl.exe was not found on this machine. Install it from an elevated terminal with “wsl --install”, then refresh."
          />
        ) : data.error ? (
          <div className="rounded-xl border border-warn/30 bg-warn-soft px-4 py-3 text-sm text-warn">
            <p className="font-medium">wsl.exe reported a problem</p>
            <p className="mt-1 text-fg-muted">{data.error}</p>
          </div>
        ) : distros.length === 0 ? (
          <EmptyState
            icon={<HardDrive className="h-8 w-8" />}
            title="No distros installed"
            description="WSL is present but has no distributions. Add one with “wsl --install -d Ubuntu”."
          />
        ) : (
          <div className="overflow-hidden rounded-xl border border-border bg-paper shadow-card">
            <div className="flex items-center justify-between border-b border-border px-4 py-3">
              <h2 className="text-sm font-semibold text-fg">
                Distros
                <span className="ml-2 font-normal text-fg-subtle tabular-nums">
                  {running} of {distros.length} running
                </span>
              </h2>
            </div>
            <ul>
              {distros.map((distro) => (
                <li
                  key={distro.name}
                  className="flex flex-wrap items-center justify-between gap-3 border-b border-border px-4 py-3 last:border-0"
                >
                  <div className="min-w-0">
                    <div className="flex items-center gap-2">
                      <span className="truncate text-sm font-medium text-fg">{distro.name}</span>
                      {distro.isDefault && (
                        <span className="rounded-full bg-accent-soft px-2 py-0.5 text-[11px] font-medium text-accent">
                          default
                        </span>
                      )}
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
                  <div className="flex items-center gap-2">
                    <StatusChip status={chipStatus(distro.state)} />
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
                      disabled={distro.state !== 'Running' || pendingName === distro.name}
                      onClick={() => void act(distro, 'terminate')}
                    >
                      <Square className="h-3.5 w-3.5" /> Terminate
                    </Button>
                    <Button
                      variant="ghost"
                      size="icon"
                      aria-label={`Open a terminal in ${distro.name}`}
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
              ))}
            </ul>
          </div>
        )}

        {data?.cliAvailable && (
          <p className="mt-4 text-xs text-fg-muted">
            “Start” launches a short-lived shell inside the distro — WSL marks a distro Running
            while it has processes. Disk size and path translation are not shown yet.
          </p>
        )}
      </div>
    </div>
  );
};
