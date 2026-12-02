import { useState } from 'react';
import { Info, Lock, Power, RefreshCw, Rocket } from 'lucide-react';
import { toast } from 'sonner';
import { cn } from '@/shared/lib/cn';
import { Button } from '@/shared/ui/Button';
import { EmptyState } from '@/shared/ui/EmptyState';
import { ErrorPanel } from '@/shared/ui/ErrorPanel';
import { Spinner } from '@/shared/ui/Spinner';
import { Switch } from '@/shared/ui/Switch';
import { useStartupItems, useStartupToggle } from '../../api/system';
import type { StartupItem } from '../../api/system.schema';

const SCOPE_LABEL: Record<string, string> = {
  user: 'This user',
  machine: 'All users',
  machine32: 'All users (32-bit)',
};

const statCard =
  'flex items-baseline gap-1.5 rounded-lg border border-border/70 bg-list/30 px-2.5 py-1';

export const StartupPage = () => {
  const { data, isPending, isError, error, refetch, isFetching } = useStartupItems();
  const toggle = useStartupToggle();
  const [pendingId, setPendingId] = useState<string | null>(null);

  const flip = (item: StartupItem, enabled: boolean) => {
    setPendingId(item.id);
    toggle.mutate(
      { id: item.id, enabled },
      {
        onSuccess: () =>
          toast.success(
            `${item.name} ${enabled ? 'starts at sign-in again' : 'will not start at sign-in'}`,
          ),
        onError: (e) => toast.error(e instanceof Error ? e.message : 'Could not change it'),
        onSettled: () => setPendingId(null),
      },
    );
  };

  const items = data ?? [];
  const enabled = items.filter((item) => item.enabled);
  const disabled = items.filter((item) => !item.enabled);
  const readOnly = items.filter((item) => !item.editable).length;
  const scopes = new Set(items.map((item) => item.scope)).size;

  return (
    <div className="flex h-full flex-col">
      <header className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper/50 px-6 py-4 backdrop-blur-xl">
        <div className="flex min-w-0 items-center gap-3">
          <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-warn-soft text-warn shadow-xs">
            <Rocket className="h-5 w-5" aria-hidden />
          </span>
          <div className="min-w-0">
            <h1 className="text-lg font-semibold tracking-tight text-fg">Startup</h1>
            <p className="truncate text-sm text-fg-muted">
              What Windows launches at sign-in — <code>Run</code> keys and the Startup folders
            </p>
          </div>
        </div>
        <Button variant="secondary" size="sm" onClick={() => void refetch()} disabled={isFetching}>
          <RefreshCw className={cn('h-3.5 w-3.5', isFetching && 'animate-spin')} /> Refresh
        </Button>
      </header>

      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper px-6 py-2.5">
        <dl className="flex flex-wrap items-center gap-1.5">
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Entries
            </dt>
            <dd className="text-sm font-semibold text-fg tabular-nums">{items.length}</dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Enabled
            </dt>
            <dd className="text-sm font-semibold text-running tabular-nums">{enabled.length}</dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Disabled
            </dt>
            <dd className="text-sm font-semibold text-fg tabular-nums">{disabled.length}</dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Read-only
            </dt>
            <dd className="text-sm font-semibold text-fg tabular-nums">{readOnly}</dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Scopes
            </dt>
            <dd className="text-sm font-semibold text-accent tabular-nums">{scopes}</dd>
          </div>
        </dl>
        <p className="hidden text-[11px] text-fg-subtle lg:block">
          Disabling moves an entry aside — nothing is deleted.
        </p>
      </div>

      <div className="min-h-0 flex-1 space-y-4 overflow-auto p-6">
        {isPending ? (
          <div className="flex h-40 items-center justify-center">
            <Spinner />
          </div>
        ) : isError ? (
          <ErrorPanel
            error={error}
            fallback="Could not read startup entries"
            onRetry={() => void refetch()}
          />
        ) : items.length === 0 ? (
          <div className="overflow-hidden rounded-xl border border-border bg-paper shadow-card">
            <EmptyState
              icon={<Rocket className="h-8 w-8" />}
              title="Nothing starts automatically"
              description="No Run-key entries and no Startup-folder shortcuts were found."
            />
          </div>
        ) : (
          <section className="overflow-hidden rounded-xl border border-border bg-paper shadow-card">
            <div className="flex items-center justify-between border-b border-border bg-list/30 px-4 py-2">
              <h2 className="text-[10.5px] font-medium tracking-wider text-fg-subtle uppercase">
                Entries
              </h2>
              <span className="text-[11px] text-fg-subtle tabular-nums">
                {enabled.length} enabled · {disabled.length} disabled
              </span>
            </div>
            <ul>
              {items.map((item) => (
                <li
                  key={item.id}
                  className="flex flex-wrap items-center justify-between gap-3 border-b border-border px-4 py-3 transition-colors last:border-0 hover:bg-list/30"
                >
                  <div className="flex min-w-0 flex-1 items-start gap-3">
                    <span
                      aria-hidden
                      className={cn(
                        'flex h-9 w-9 shrink-0 items-center justify-center rounded-lg ring-1',
                        item.enabled
                          ? 'bg-running-soft text-running ring-running/20'
                          : 'bg-list text-fg-muted ring-border',
                      )}
                    >
                      <Rocket className="h-4 w-4" />
                    </span>
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="truncate text-sm font-medium text-fg">{item.name}</span>
                        <span className="rounded-full bg-list px-2 py-0.5 text-[11px] text-fg-subtle">
                          {SCOPE_LABEL[item.scope] ?? item.scope}
                        </span>
                        <span className="rounded-full bg-list px-2 py-0.5 text-[11px] text-fg-subtle">
                          {item.source === 'folder' ? 'shortcut' : 'registry'}
                        </span>
                      </div>
                      <p className="mt-0.5 max-w-3xl truncate font-mono text-xs text-fg-muted">
                        {item.command || '—'}
                      </p>
                      {item.reason && (
                        <p className="mt-1 flex items-start gap-1.5 text-xs text-fg-subtle">
                          <Info className="mt-0.5 h-3 w-3 shrink-0" /> {item.reason}
                        </p>
                      )}
                    </div>
                  </div>
                  <div className="flex items-center gap-3">
                    {item.editable ? (
                      <Switch
                        checked={item.enabled}
                        disabled={pendingId === item.id}
                        onChange={(next) => flip(item, next)}
                        ariaLabel={`${item.enabled ? 'Disable' : 'Enable'} ${item.name}`}
                      />
                    ) : (
                      <span className="flex items-center gap-1.5 text-xs text-fg-subtle">
                        <Lock className="h-3.5 w-3.5" /> read-only
                      </span>
                    )}
                  </div>
                </li>
              ))}
            </ul>
          </section>
        )}

        <p className="flex items-start gap-1.5 text-xs text-fg-muted">
          <Power className="mt-0.5 h-3.5 w-3.5 shrink-0" />
          Disabling moves the entry into a separate <code>RunNexusDisabled</code> key rather than
          deleting it, so the command and its registry value type come back untouched. Startup
          folders and machine-wide keys are shown for reference only.
        </p>
      </div>
    </div>
  );
};
