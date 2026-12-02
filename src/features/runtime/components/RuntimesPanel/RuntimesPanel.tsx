import { Terminal } from 'lucide-react';
import { cn } from '@/shared/lib/cn';
import { Spinner } from '@/shared/ui/Spinner';
import { useRuntimes } from '../../api/useRuntimes';

/** Installed developer runtimes, detected on PATH. Missing tools stay visible
 * and dimmed so the list reads as "what this machine has", not "what exists".
 * Each runtime is a chip rather than a table row: it carries its own state, so
 * the panel reads at a glance instead of asking the eye to track a column. */
export const RuntimesPanel = () => {
  const { data, isPending, isError, error } = useRuntimes();
  const runtimes = data ?? [];
  const installed = runtimes.filter((r) => r.path != null);
  const ratio = runtimes.length > 0 ? (installed.length / runtimes.length) * 100 : 0;

  return (
    <section className="overflow-hidden rounded-xl border border-border bg-paper shadow-card">
      <header className="flex items-center justify-between gap-3 border-b border-border px-4 py-2.5">
        <h2 className="flex items-center gap-2 text-sm font-semibold text-fg">
          <Terminal className="h-4 w-4 text-fg-subtle" />
          Runtimes
          {!isPending && !isError && (
            <span className="font-normal text-fg-subtle tabular-nums">
              {installed.length} of {runtimes.length} found
            </span>
          )}
        </h2>
        <div className="flex items-center gap-3">
          {!isPending && !isError && (
            <div
              className="hidden h-1.5 w-24 overflow-hidden rounded-full bg-list sm:block"
              role="presentation"
            >
              <div
                className="h-full rounded-full bg-linear-to-r from-accent to-accent-2 transition-[width] duration-500"
                style={{ width: `${ratio}%` }}
              />
            </div>
          )}
          <span className="text-[11px] text-fg-subtle">detected on PATH</span>
        </div>
      </header>

      {isPending ? (
        <div className="flex items-center gap-2 px-4 py-4 text-sm text-fg-muted">
          <Spinner /> Checking what this machine has…
        </div>
      ) : isError ? (
        <p className="px-4 py-4 text-sm text-danger">
          {error instanceof Error ? error.message : 'Could not detect runtimes'}
        </p>
      ) : (
        <ul className="grid grid-cols-2 gap-2 p-3 sm:grid-cols-3 xl:grid-cols-5 2xl:grid-cols-7">
          {runtimes.map((runtime) => {
            const found = runtime.path != null;
            return (
              <li
                key={runtime.id}
                title={runtime.path ?? 'not found on PATH'}
                className={cn(
                  'flex items-center gap-2.5 rounded-lg border px-3 py-2 transition-colors',
                  found
                    ? 'border-border/70 bg-list/25 hover:border-border-strong hover:bg-list/50'
                    : 'border-dashed border-border/70 bg-transparent',
                )}
              >
                <span
                  aria-hidden
                  className={cn(
                    'h-1.5 w-1.5 shrink-0 rounded-full',
                    found ? 'bg-running-dot' : 'bg-fg-subtle/30',
                  )}
                />
                <div className="min-w-0 flex-1">
                  <div
                    className={cn(
                      'truncate text-[12px] font-medium',
                      found ? 'text-fg' : 'text-fg-subtle',
                    )}
                  >
                    {runtime.label}
                  </div>
                  <div className="truncate font-mono text-[10.5px] text-fg-subtle tabular-nums">
                    {runtime.version ?? (found ? 'unknown' : 'not installed')}
                  </div>
                </div>
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
};
