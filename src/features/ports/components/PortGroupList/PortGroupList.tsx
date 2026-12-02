import { useMemo, useState } from 'react';
import { Trash2 } from 'lucide-react';
import { Button } from '@/shared/ui/Button';
import { formatBytes, formatPercent } from '@/shared/lib/format';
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
      className="rounded-md border border-border bg-canvas px-2 py-1"
      title={`${entry.proto} ${entry.address ?? ''}:${entry.port}${service ? ` — ${service}` : ''}`}
    >
      <p className="flex items-baseline gap-1 leading-tight">
        <span className="font-mono text-sm font-medium text-fg tabular-nums">:{entry.port}</span>
        <span className="text-[10px] font-medium tracking-wide text-fg-subtle uppercase">
          {entry.proto}
        </span>
      </p>
      <p className="truncate text-[11px] text-fg-muted">
        {[service, address].filter(Boolean).join(' · ') || 'listening'}
      </p>
    </li>
  );
};

const PortGroupCard = ({ group, onKill }: { group: PortGroup; onKill: (p: PortDto) => void }) => {
  const isSystem = group.pid < 2;
  return (
    <article className="flex flex-col gap-2.5 rounded-xl border border-border bg-paper p-3">
      <header className="flex items-start justify-between gap-2">
        <div className="min-w-0">
          <p className="truncate text-sm font-medium text-fg" title={group.command}>
            {group.command || 'Unknown process'}
          </p>
          <p className="truncate text-xs text-fg-subtle tabular-nums">
            PID {group.pid}
            {group.user ? ` · ${group.user}` : ''}
            {group.memoryBytes != null ? ` · ${formatBytes(group.memoryBytes)}` : ''}
            {group.cpu != null && group.cpu > 0 ? ` · ${formatPercent(group.cpu)} CPU` : ''}
          </p>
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
