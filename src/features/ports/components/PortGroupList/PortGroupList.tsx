import { useMemo, useState } from 'react';
import { Network, Trash2 } from 'lucide-react';
import { Button } from '@/shared/ui/Button';
import { formatBytes, formatPercent } from '@/shared/lib/format';
import { cn } from '@/shared/lib/cn';
import { KillConfirmDialog } from '@/features/ports/components/KillConfirmDialog';
import { describeAddress, describePort } from '@/features/ports/lib/knownPorts';
import type { PortDto } from '@/features/ports/api/ports.schema';

/** One process and every port it holds — the unit a developer actually reasons
 * about ("what is this process exposing?"), instead of one row per socket. */
interface PortGroup {
  pid: number;
  command: string;
  user: string;
  memoryBytes: number | null;
  cpu: number | null;
  ports: PortDto[];
}

const groupByProcess = (ports: PortDto[]): PortGroup[] => {
  const groups = new Map<number, PortGroup>();
  for (const port of ports) {
    const existing = groups.get(port.pid);
    if (existing) {
      existing.ports.push(port);
      existing.memoryBytes ??= port.memoryBytes;
      existing.cpu ??= port.cpu;
      existing.command ||= port.command;
      existing.user ||= port.user;
      continue;
    }
    groups.set(port.pid, {
      pid: port.pid,
      command: port.command,
      user: port.user,
      memoryBytes: port.memoryBytes,
      cpu: port.cpu,
      ports: [port],
    });
  }
  return [...groups.values()]
    .map((group) => ({
      ...group,
      ports: [...group.ports].sort((a, b) => a.port - b.port),
    }))
    .sort(
      (a, b) =>
        (a.command || 'zzz').localeCompare(b.command || 'zzz') ||
        groupWeight(b) - groupWeight(a) ||
        a.pid - b.pid,
    );
};

/** Processes with more ports first when the names tie. */
const groupWeight = (group: PortGroup) => group.ports.length;

const PortChip = ({ entry }: { entry: PortDto }) => {
  const service = describePort(entry.port);
  const address = describeAddress(entry.address);
  return (
    <li
      className={cn(
        'min-w-0 rounded-lg border px-2 py-1.5',
        service ? 'border-accent-2/25 bg-accent-2-soft/50' : 'border-border bg-canvas',
      )}
      title={`${entry.proto} ${entry.address ?? ''}:${entry.port}${service ? ` — ${service}` : ''}`}
    >
      <p className="flex items-baseline gap-1 leading-tight">
        <span className="font-mono text-[13px] font-semibold text-fg tabular-nums">
          :{entry.port}
        </span>
        <span
          className={cn(
            'rounded px-1 text-[9.5px] font-medium tracking-wide uppercase',
            service ? 'bg-paper/70 text-accent-2' : 'bg-list text-fg-subtle',
          )}
        >
          {entry.proto}
        </span>
      </p>
      <p
        className={cn(
          'truncate text-[11px]',
          service ? 'font-medium text-accent-2' : 'text-fg-muted',
        )}
      >
        {service ?? address ?? 'listening'}
      </p>
      {service && address && (
        <p className="truncate text-[10px] text-fg-subtle" title={address}>
          {address}
        </p>
      )}
    </li>
  );
};

const PortGroupCard = ({ group, onKill }: { group: PortGroup; onKill: (p: PortDto) => void }) => {
  const isSystem = group.pid < 2;
  const activeCpu = group.cpu != null && group.cpu > 0;

  return (
    <article className="flex flex-col gap-2.5 rounded-xl border border-border bg-paper p-3.5 shadow-card transition-[border-color,box-shadow] hover:border-border-strong hover:shadow-raised">
      <header className="flex items-start justify-between gap-2">
        <div className="flex min-w-0 items-start gap-2.5">
          <span
            aria-hidden
            className={cn(
              'flex h-8 w-8 shrink-0 items-center justify-center rounded-lg ring-1',
              isSystem
                ? 'bg-stopped-soft text-stopped ring-border'
                : 'bg-accent-2-soft text-accent-2 ring-accent-2/15',
            )}
          >
            <Network className="h-4 w-4" />
          </span>
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-1.5">
              <p className="truncate text-sm font-medium text-fg" title={group.command}>
                {group.command || 'Unknown process'}
              </p>
              {isSystem && (
                <span className="shrink-0 rounded bg-warn-soft px-1.5 py-0.5 text-[10px] text-warn">
                  system
                </span>
              )}
              <span className="shrink-0 rounded-full bg-list px-1.5 py-0.5 text-[10px] text-fg-subtle tabular-nums">
                {group.ports.length} port{group.ports.length === 1 ? '' : 's'}
              </span>
            </div>
            <p className="truncate text-[11px] text-fg-subtle tabular-nums">
              PID {group.pid}
              {group.user ? ` · ${group.user}` : ''}
            </p>
          </div>
        </div>
        <Button
          variant="dangerGhost"
          size="icon"
          disabled={isSystem}
          aria-label={`Kill ${group.command}`}
          title={isSystem ? 'Cannot kill a system process' : 'Kill process'}
          onClick={() => onKill(group.ports[0])}
        >
          <Trash2 className="h-4 w-4" />
        </Button>
      </header>

      <div className="flex flex-wrap items-center gap-1.5 text-[10.5px] text-fg-subtle tabular-nums">
        {group.memoryBytes != null && (
          <span className="rounded bg-list/70 px-1.5 py-0.5">{formatBytes(group.memoryBytes)}</span>
        )}
        {group.cpu != null && (
          <span
            className={cn(
              'rounded px-1.5 py-0.5',
              activeCpu ? 'bg-warn-soft text-warn' : 'bg-list/70 text-fg-subtle',
            )}
          >
            {formatPercent(group.cpu)} CPU
          </span>
        )}
      </div>

      <ul className="flex flex-wrap gap-1.5">
        {group.ports.map((entry) => (
          <PortChip key={`${entry.pid}-${entry.port}-${entry.proto}`} entry={entry} />
        ))}
      </ul>
    </article>
  );
};

/** Ports grouped per process. Killing targets the whole process, so the action
 * lives on the group header rather than on each port chip. */
export const PortGroupList = ({ ports }: { ports: PortDto[] }) => {
  const [killTarget, setKillTarget] = useState<PortDto | null>(null);
  const groups = useMemo(() => groupByProcess(ports), [ports]);

  return (
    <>
      <div className="h-full overflow-auto p-3">
        <div className="grid grid-cols-1 gap-3 lg:grid-cols-2 2xl:grid-cols-3">
          {groups.map((group) => (
            <PortGroupCard key={group.pid} group={group} onKill={setKillTarget} />
          ))}
        </div>
      </div>
      <KillConfirmDialog
        key={killTarget?.pid ?? 'none'}
        target={killTarget}
        onClose={() => setKillTarget(null)}
      />
    </>
  );
};
