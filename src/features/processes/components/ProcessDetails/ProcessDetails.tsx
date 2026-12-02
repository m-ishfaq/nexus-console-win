import { Square } from 'lucide-react';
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
  <div className="min-w-0">
    <dt className="text-[11px] tracking-wide text-fg-subtle uppercase">{label}</dt>
    <dd
      className="truncate text-sm text-fg tabular-nums"
      title={typeof value === 'string' ? value : undefined}
    >
      {value}
    </dd>
  </div>
);

const DetailLine = ({ label, value }: { label: string; value: string | null }) => (
  <div className="flex min-w-0 items-baseline gap-3">
    <span className="w-28 shrink-0 text-[11px] tracking-wide text-fg-subtle uppercase">
      {label}
    </span>
    <span
      className="min-w-0 flex-1 truncate font-mono text-xs text-fg-muted"
      title={value ?? undefined}
    >
      {value ?? 'unavailable'}
    </span>
  </div>
);

export const ProcessDetails = ({ process, parent, onEnd, endingPid }: ProcessDetailsProps) => {
  if (!process) {
    return (
      <p className="px-4 py-3 text-xs text-fg-subtle">
        Select a process to see its parent, start time, path and command line.
      </p>
    );
  }

  const age =
    process.startedAtMs == null
      ? null
      : formatDuration(Math.max(0, Math.floor((Date.now() - process.startedAtMs) / 1000)));

  return (
    <div className="flex flex-wrap items-start justify-between gap-4 p-4">
      <div className="min-w-0 flex-auto space-y-3">
        <div className="flex flex-wrap items-baseline gap-x-2 gap-y-1">
          <h2 className="truncate text-sm font-semibold text-fg">{process.name}</h2>
          <span className="text-xs text-fg-subtle tabular-nums">PID {process.pid}</span>
        </div>

        <dl className="grid grid-cols-2 gap-3 sm:grid-cols-3 xl:grid-cols-6">
          <Stat
            label="Parent"
            value={
              process.parentPid == null
                ? '—'
                : parent
                  ? `${parent.name} (${parent.pid})`
                  : process.parentPid
            }
          />
          <Stat
            label="Started"
            value={process.startedAtMs != null ? formatTime(process.startedAtMs) : '—'}
          />
          <Stat label="Uptime" value={age ?? '—'} />
          <Stat label="CPU" value={formatPercent(process.cpuPercent)} />
          <Stat label="Memory" value={formatBytes(process.memoryBytes)} />
          <Stat
            label="Threads / Handles"
            value={`${process.threads ?? '—'} / ${process.handles ?? '—'}`}
          />
        </dl>

        <div className="space-y-1.5">
          <DetailLine label="Path" value={process.exePath} />
          <DetailLine label="Command" value={process.commandLine} />
        </div>
      </div>

      <Button
        variant="dangerOutline"
        size="sm"
        disabled={process.pid < 2 || endingPid === process.pid}
        onClick={() => onEnd(process)}
      >
        <Square className="h-3.5 w-3.5" />
        End task
      </Button>
    </div>
  );
};
