import { Cpu, Square } from 'lucide-react';
import { formatBytes, formatDuration, formatPercent, formatTime } from '@/shared/lib/format';
import { Button } from '@/shared/ui/Button';
import type { ProcessDto } from '../../api/processes.schema';

interface ProcessDetailsProps {
  process: ProcessDto | null;
  /** The parent process, resolved from the same snapshot (name for the PID). */
  parent: ProcessDto | null;
  onEnd: (process: ProcessDto) => void;
  endingPid: number | null;
}

const Stat = ({ label, value }: { label: string; value: React.ReactNode }) => (
  <div className="min-w-0 rounded-lg border border-border/60 bg-list/30 px-2.5 py-1.5">
    <dt className="text-[9.5px] font-medium tracking-wider text-fg-subtle uppercase">{label}</dt>
    <dd
      className="mt-0.5 truncate text-[12.5px] font-medium text-fg tabular-nums"
      title={typeof value === 'string' ? value : undefined}
    >
      {value}
    </dd>
  </div>
);

const DetailLine = ({ label, value }: { label: string; value: string | null }) => (
  <div className="flex min-w-0 items-baseline gap-3">
    <span className="w-20 shrink-0 text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
      {label}
    </span>
    <span
      className="min-w-0 flex-1 truncate font-mono text-xs text-fg-muted"
      title={value ?? undefined}
    >
      {value ?? 'unavailable on this platform'}
    </span>
  </div>
);

export const ProcessDetails = ({ process, parent, onEnd, endingPid }: ProcessDetailsProps) => {
  if (!process) {
    return (
      <div className="flex items-center gap-3 px-4 py-3">
        <span
          aria-hidden
          className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-list text-fg-subtle"
        >
          <Cpu className="h-4 w-4" />
        </span>
        <p className="text-xs text-fg-subtle">
          Select a process to see its parent, start time, path and command line.
        </p>
      </div>
    );
  }

  const age =
    process.startedAtMs == null
      ? null
      : formatDuration(Math.max(0, Math.floor((Date.now() - process.startedAtMs) / 1000)));
  const isSystem = process.pid < 2;

  return (
    <div className="flex flex-wrap items-start justify-between gap-4 p-4">
      <div className="min-w-0 flex-auto space-y-3">
        <div className="flex min-w-0 items-center gap-2.5">
          <span
            aria-hidden
            className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-accent-soft text-accent ring-1 ring-accent/15"
          >
            <Cpu className="h-4 w-4" />
          </span>
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <h2 className="truncate text-sm font-semibold text-fg">{process.name}</h2>
              <span className="rounded-full bg-list px-1.5 py-0.5 font-mono text-[10.5px] text-fg-subtle tabular-nums">
                PID {process.pid}
              </span>
              {isSystem && (
                <span className="rounded bg-warn-soft px-1.5 py-0.5 text-[10px] text-warn">
                  system
                </span>
              )}
            </div>
            <p className="truncate text-[11px] text-fg-subtle">
              {parent ? `child of ${parent.name} (${parent.pid})` : 'parent not running'}
            </p>
          </div>
        </div>

        <dl className="grid grid-cols-2 gap-2 sm:grid-cols-3 xl:grid-cols-6">
          <Stat
            label="Started"
            value={process.startedAtMs != null ? formatTime(process.startedAtMs) : '—'}
          />
          <Stat label="Uptime" value={age ?? '—'} />
          <Stat label="CPU" value={formatPercent(process.cpuPercent)} />
          <Stat label="Memory" value={formatBytes(process.memoryBytes)} />
          <Stat label="Threads" value={process.threads ?? '—'} />
          <Stat label="Handles" value={process.handles ?? '—'} />
        </dl>

        <div className="space-y-1.5 rounded-lg border border-border/60 bg-canvas px-3 py-2">
          <DetailLine label="Path" value={process.exePath} />
          <DetailLine label="Command" value={process.commandLine} />
        </div>
      </div>

      <Button
        variant="dangerOutline"
        size="sm"
        disabled={isSystem || endingPid === process.pid}
        onClick={() => onEnd(process)}
      >
        <Square className="h-3.5 w-3.5" />
        End task
      </Button>
    </div>
  );
};
