import { useState } from 'react';
import { ChevronDown, ChevronUp, Square } from 'lucide-react';
import { cn } from '@/shared/lib/cn';
import { formatBytes, formatDuration, formatPercent } from '@/shared/lib/format';
import { Button } from '@/shared/ui/Button';
import type { ProcessDto } from '../../api/processes.schema';

type SortKey = 'name' | 'pid' | 'cpuPercent' | 'memoryBytes' | 'startedAtMs';
type SortDir = 'asc' | 'desc';

interface ProcessesTableProps {
  processes: ProcessDto[];
  selectedPid: number | null;
  onSelect: (process: ProcessDto) => void;
  onEnd: (process: ProcessDto) => void;
  endingPid: number | null;
}

const COLUMNS: { key: SortKey; label: string; numeric: boolean }[] = [
  { key: 'name', label: 'Process', numeric: false },
  { key: 'pid', label: 'PID', numeric: true },
  { key: 'cpuPercent', label: 'CPU', numeric: true },
  { key: 'memoryBytes', label: 'Memory', numeric: true },
  { key: 'startedAtMs', label: 'Uptime', numeric: true },
];

const compare = (a: ProcessDto, b: ProcessDto, key: SortKey): number => {
  if (key === 'name') return a.name.localeCompare(b.name);
  const av = a[key] ?? -1;
  const bv = b[key] ?? -1;
  return av - bv;
};

/** Uptime from the process' own start time — null when Windows withholds it. */
const uptime = (startedAtMs: number | null): string | null =>
  startedAtMs == null
    ? null
    : formatDuration(Math.max(0, Math.floor((Date.now() - startedAtMs) / 1000)));

const CpuCell = ({ value }: { value: number | null }) => {
  if (value == null) return <span className="text-fg-subtle">—</span>;
  const width = Math.max(2, Math.min(100, value));
  return (
    <span className="flex items-center justify-end gap-2">
      <span className="h-1.5 w-10 overflow-hidden rounded-full bg-list" aria-hidden>
        <span
          className={cn(
            'block h-full rounded-full',
            value >= 50 ? 'bg-danger' : value >= 15 ? 'bg-warn' : 'bg-accent',
          )}
          style={{ width: `${width}%` }}
        />
      </span>
      <span className="w-12 text-right tabular-nums">{formatPercent(value)}</span>
    </span>
  );
};

export const ProcessesTable = ({
  processes,
  selectedPid,
  onSelect,
  onEnd,
  endingPid,
}: ProcessesTableProps) => {
  const [sortKey, setSortKey] = useState<SortKey>('cpuPercent');
  const [sortDir, setSortDir] = useState<SortDir>('desc');

  const toggleSort = (key: SortKey) => {
    if (key === sortKey) {
      setSortDir((dir) => (dir === 'asc' ? 'desc' : 'asc'));
    } else {
      setSortKey(key);
      setSortDir(key === 'name' ? 'asc' : 'desc');
    }
  };

  const sorted = [...processes].sort((a, b) => {
    const delta = compare(a, b, sortKey);
    return sortDir === 'asc' ? delta : -delta;
  });

  return (
    <div className="h-full overflow-auto">
      <div className="sticky top-0 z-[1] flex border-b border-border bg-canvas px-3 py-2 text-[10.5px] font-medium tracking-wider text-fg-subtle uppercase">
        {COLUMNS.map((col) => (
          <button
            key={col.key}
            type="button"
            onClick={() => toggleSort(col.key)}
            className={cn(
              'flex items-center gap-1 transition-colors hover:text-fg',
              col.numeric ? 'w-24 justify-end' : 'flex-1 text-left',
              sortKey === col.key && 'text-fg',
            )}
          >
            {col.label}
            {sortKey === col.key &&
              (sortDir === 'asc' ? (
                <ChevronUp className="h-3 w-3" />
              ) : (
                <ChevronDown className="h-3 w-3" />
              ))}
          </button>
        ))}
        <span className="w-12" aria-hidden />
      </div>

      {sorted.map((process) => {
        const selected = process.pid === selectedPid;
        const age = uptime(process.startedAtMs);
        return (
          <div
            key={process.pid}
            className={cn(
              'relative flex items-center border-b border-border text-sm transition-colors',
              selected ? 'bg-accent-soft/40' : 'hover:bg-list/40',
            )}
          >
            {selected && <span aria-hidden className="absolute inset-y-0 left-0 w-0.5 bg-accent" />}
            <button
              type="button"
              onClick={() => onSelect(process)}
              aria-pressed={selected}
              className="flex min-w-0 flex-1 items-center px-3 py-2 text-left"
            >
              <span className="flex min-w-0 flex-1 items-center gap-2">
                <span className="min-w-0">
                  <span className="flex items-center gap-1.5">
                    <span className="truncate text-fg" title={process.name}>
                      {process.name}
                    </span>
                    {process.pid < 10 && (
                      <span className="shrink-0 rounded bg-warn-soft px-1.5 py-0.5 text-[10px] text-warn">
                        system
                      </span>
                    )}
                  </span>
                  {process.exePath && (
                    <span
                      className="block truncate font-mono text-[11px] text-fg-subtle"
                      title={process.exePath}
                    >
                      {process.exePath}
                    </span>
                  )}
                </span>
              </span>
              <span className="w-24 text-right text-fg-muted tabular-nums">{process.pid}</span>
              <span className="w-24 text-right text-fg-muted">
                <CpuCell value={process.cpuPercent} />
              </span>
              <span className="w-24 text-right text-fg-muted tabular-nums">
                {formatBytes(process.memoryBytes)}
              </span>
              <span
                className="w-24 text-right text-fg-muted tabular-nums"
                title={
                  process.startedAtMs != null
                    ? `Started ${new Date(process.startedAtMs).toLocaleString()}`
                    : undefined
                }
              >
                {age ?? '—'}
              </span>
            </button>
            <div className="flex w-12 justify-end pr-3">
              <Button
                variant="dangerGhost"
                size="icon"
                aria-label={`End ${process.name}`}
                title={process.pid < 2 ? 'Cannot end a system process' : 'End task'}
                disabled={process.pid < 2 || endingPid === process.pid}
                onClick={() => onEnd(process)}
              >
                <Square className="h-3.5 w-3.5" />
              </Button>
            </div>
          </div>
        );
      })}
    </div>
  );
};
