import { useState } from 'react';
import { Info, Lock, Power, RefreshCw, Rocket } from 'lucide-react';
import { toast } from 'sonner';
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

  return (
    <div className="flex h-full flex-col">
      <header className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper/50 px-6 py-4 backdrop-blur-xl">
        <div>
          <h1 className="text-lg font-semibold tracking-tight text-fg">Startup</h1>
          <p className="text-sm text-fg-muted">
            What Windows launches at sign-in — <code>Run</code> keys and the Startup folders.
          </p>
        </div>
        <Button variant="secondary" size="sm" onClick={() => void refetch()} disabled={isFetching}>
          <RefreshCw className={`h-3.5 w-3.5 ${isFetching ? 'animate-spin' : ''}`} /> Refresh
        </Button>
      </header>

      <div className="min-h-0 flex-1 space-y-6 overflow-auto p-6">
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
          <EmptyState
            icon={<Rocket className="h-8 w-8" />}
            title="Nothing starts automatically"
            description="No Run-key entries and no Startup-folder shortcuts were found."
          />
        ) : (
          <section className="overflow-hidden rounded-xl border border-border bg-paper shadow-card">
            <div className="flex items-center justify-between border-b border-border px-4 py-3">
              <h2 className="text-sm font-semibold text-fg">
                Entries
                <span className="ml-2 font-normal text-fg-subtle tabular-nums">
                  {enabled.length} enabled · {disabled.length} disabled
                </span>
              </h2>
            </div>
            <ul>
              {items.map((item) => (
                <li
                  key={item.id}
                  className="flex flex-wrap items-center justify-between gap-3 border-b border-border px-4 py-3 last:border-0"
                >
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
