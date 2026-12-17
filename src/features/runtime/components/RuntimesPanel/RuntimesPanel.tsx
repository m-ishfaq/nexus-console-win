import { Terminal } from 'lucide-react';
import { cn } from '@/shared/lib/cn';
import { Spinner } from '@/shared/ui/Spinner';
import { useRuntimes } from '../../api/useRuntimes';

/** Installed developer runtimes, detected on PATH. Missing tools stay visible
 * and dimmed so the list reads as "what this machine has", not "what exists".
 * Each cell pairs the name with a monospace version chip, so the toolchain
 * reads like an inventory rather than a status table. */
export const RuntimesPanel = () => {
  const { data, isPending, isError, error } = useRuntimes();
  const runtimes = data ?? [];
  const installed = runtimes.filter((r) => r.path != null);
  const ratio = runtimes.length > 0 ? (installed.length / runtimes.length) * 100 : 0;

  return (
    <section className="overflow-hidden rounded-lg border border-border bg-paper">
      <header className="flex items-center justify-between gap-3 border-b border-border/70 px-4 py-2.5">
        <div className="flex min-w-0 items-center gap-2.5">
          <span
            aria-hidden
            className="flex h-6 w-6 shrink-0 items-center justify-center rounded-md bg-list text-fg-muted"
          >
            <Terminal className="h-3.5 w-3.5" />
          </span>
          <div className="min-w-0">
            <h2 className="text-[13px] leading-tight font-semibold text-fg">Runtimes</h2>
            <p className="mt-0.5 text-[11px] text-fg-subtle tabular-nums">
              {isPending || isError
                ? 'Detected on PATH'
                : `${installed.length} of ${runtimes.length} found on PATH`}
            </p>
          </div>
        </div>
        {!isPending && !isError && runtimes.length > 0 && (
          <div className="flex items-center gap-2">
            <div
              className="hidden h-1 w-24 overflow-hidden rounded-full bg-list sm:block"
              aria-hidden
            >
              <div
                className="h-full rounded-full bg-running transition-[width] duration-500"
                style={{ width: `${ratio}%` }}
              />
            </div>
            <span className="text-[11px] text-fg-subtle tabular-nums">{Math.round(ratio)}%</span>
          </div>
        )}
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
        <ul className="grid grid-cols-2 gap-px bg-border/50 sm:grid-cols-3 xl:grid-cols-5 2xl:grid-cols-7">
          {runtimes.map((runtime) => {
            const found = runtime.path != null;
            return (
              <li
                key={runtime.id}
                title={runtime.path ?? 'not found on PATH'}
                className="flex items-center justify-between gap-2 bg-paper px-3.5 py-2.5 transition-colors hover:bg-list/40"
              >
                <div className="flex min-w-0 items-center gap-2">
                  <span
                    aria-hidden
                    className={cn(
                      'h-1.5 w-1.5 shrink-0 rounded-full',
                      found ? 'bg-running-dot' : 'bg-fg-subtle/30',
                    )}
                  />
                  <span
                    className={cn(
                      'truncate text-[12px] font-medium',
                      found ? 'text-fg' : 'text-fg-subtle',
                    )}
                  >
                    {runtime.label}
                  </span>
                </div>
                <span
                  className={cn(
                    'shrink-0 rounded-sm border px-1.5 py-0.5 font-mono text-[10.5px] tabular-nums',
                    found
                      ? 'border-border/70 bg-list/50 text-fg-muted'
                      : 'border-dashed border-border text-fg-subtle',
                  )}
                >
                  {runtime.version ?? (found ? 'unknown' : 'not installed')}
                </span>
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
};
