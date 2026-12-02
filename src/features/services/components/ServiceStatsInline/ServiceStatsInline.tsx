import { Clock, Cpu, MemoryStick, type LucideIcon } from 'lucide-react';
import { formatBytes, formatDuration, formatPercent } from '@/shared/lib/format';
import type { ServiceStatsInlineProps } from './ServiceStatsInline.types';

interface StatItem {
  key: string;
  label: string;
  value: string;
  icon: LucideIcon;
}

export const ServiceStatsInline = ({
  cpu,
  memoryBytes,
  uptimeSecs,
  layout = 'inline',
}: ServiceStatsInlineProps) => {
  const items: StatItem[] = [
    { key: 'cpu', label: 'CPU', value: formatPercent(cpu), icon: Cpu },
    { key: 'memory', label: 'Memory', value: formatBytes(memoryBytes), icon: MemoryStick },
    { key: 'uptime', label: 'Uptime', value: formatDuration(uptimeSecs), icon: Clock },
  ];

  if (layout === 'tiles') {
    return (
      <dl className="grid grid-cols-3 gap-1.5">
        {items.map(({ key, label, value, icon: Icon }) => (
          <div
            key={key}
            className="min-w-0 rounded-lg border border-border/60 bg-list/30 px-2 py-1.5"
          >
            <dt className="flex items-center gap-1 text-[9.5px] font-medium tracking-wider text-fg-subtle uppercase">
              <Icon className="h-2.5 w-2.5 shrink-0" aria-hidden />
              <span className="truncate">{label}</span>
            </dt>
            <dd className="mt-0.5 truncate text-[11.5px] font-medium text-fg tabular-nums">
              {value}
            </dd>
          </div>
        ))}
      </dl>
    );
  }

  return (
    <div className="flex flex-wrap items-center gap-1.5 text-[11px] text-fg-muted tabular-nums">
      {items.map(({ key, label, value, icon: Icon }) => (
        <span
          key={key}
          title={label}
          className="inline-flex items-center gap-1 rounded-md bg-list/50 px-1.5 py-0.5"
        >
          <Icon className="h-3 w-3 shrink-0 text-fg-subtle" aria-hidden />
          {value}
        </span>
      ))}
    </div>
  );
};
