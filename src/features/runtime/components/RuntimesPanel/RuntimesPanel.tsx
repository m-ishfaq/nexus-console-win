import { Terminal } from 'lucide-react';
import { Spinner } from '@/shared/ui/Spinner';
import { useRuntimes } from '../../api/useRuntimes';

/** Installed developer runtimes, detected on PATH. Missing tools stay visible
 * and dimmed so the list reads as "what this machine has", not "what exists".
 * Every entry is one short line, so ~20 runtimes still fit in a few rows. */
export const RuntimesPanel = () => {
  const { data, isPending, isError, error } = useRuntimes();
  const runtimes = data ?? [];
  const installed = runtimes.filter((r) => r.path != null);

  return (
    <section className="overflow-hidden rounded-xl border border-border bg-paper">
      <header className="flex items-center justify-between border-b border-border px-4 py-2.5">
        <h2 className="flex items-center gap-2 text-sm font-semibold text-fg">
          <Terminal className="h-4 w-4 text-fg-subtle" />
          Runtimes
          {!isPending && !isError && (
            <span className="font-normal text-fg-subtle tabular-nums">
              {installed.length} of {runtimes.length} found
            </span>
          )}
        </h2>
        <span className="text-[11px] text-fg-subtle">detected on PATH</span>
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
        <ul className="grid grid-cols-2 gap-x-5 px-3 py-1 sm:grid-cols-3 xl:grid-cols-4 2xl:grid-cols-5">
          {runtimes.map((runtime) => (
            <li
              key={runtime.id}
              className="flex items-baseline justify-between gap-2 border-b border-border/50 py-1.5 last:border-0"
              title={runtime.path ?? 'not found on PATH'}
            >
              <span
                className={
                  runtime.path != null
                    ? 'truncate text-[13px] text-fg'
                    : 'truncate text-[13px] text-fg-subtle'
                }
              >
                {runtime.label}
              </span>
              <span
                className={
                  runtime.version != null
                    ? 'shrink-0 font-mono text-[11px] text-fg-muted tabular-nums'
                    : 'shrink-0 text-[11px] text-fg-subtle'
                }
              >
                {runtime.version ?? (runtime.path != null ? 'unknown' : 'not installed')}
              </span>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
};
