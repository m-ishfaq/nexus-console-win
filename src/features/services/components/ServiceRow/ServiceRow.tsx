import { FileCog } from 'lucide-react';
import { Tooltip } from '@/shared/ui/Tooltip';
import { StatusChip } from '@/shared/ui/StatusChip';
import { ServiceStatsInline } from '@/features/services/components/ServiceStatsInline';
import { LinkChip } from '@/features/services/components/LinkChip';
import { ServiceActions } from '@/features/services/components/ServiceActions';
import { ServiceMenu } from '@/features/services/components/ServiceMenu';
import { ServiceDependencies } from '@/features/services/components/ServiceDependencies';
import { iconFor, STATUS_TONE } from '@/features/services/components/ServiceCard';
import { cn } from '@/shared/lib/cn';
import type { ReconciledService } from '@/shared/brew';

export const ServiceRow = ({
  service,
  services = [],
}: {
  service: ReconciledService;
  services?: ReconciledService[];
}) => {
  const Icon = iconFor(service.formula);
  const installed = service.status !== 'notInstalled';
  const isRunning = service.status === 'running' || service.status === 'starting';
  const hasConfigPath = service.plist != null;

  return (
    <div
      className={cn(
        'flex items-center gap-3 rounded-xl border border-border bg-paper px-4 py-3 shadow-card transition-[border-color,box-shadow] duration-200 hover:border-border-strong hover:shadow-raised',
        !installed && 'border-dashed',
      )}
    >
      <div
        aria-hidden
        className={cn(
          'flex h-9 w-9 shrink-0 items-center justify-center rounded-lg',
          STATUS_TONE[service.status],
        )}
      >
        <Icon className="h-4 w-4" />
      </div>
      {/* Name grows to fill slack, truncates, but keeps a floor so it never
          collapses to zero behind the action cluster. */}
      <div className="min-w-[6rem] flex-1">
        <div className="flex flex-wrap items-center gap-1.5">
          <p className="truncate text-sm font-semibold text-fg">{service.displayName}</p>
          {installed && <StatusChip status={service.status} />}
          {installed && <LinkChip linkState={service.linkState} />}
        </div>
        <div className="mt-0.5 flex flex-wrap items-center gap-1.5 text-xs">
          <span className="truncate font-mono text-fg-muted">{service.formula}</span>
          {service.port != null && (
            <span className="rounded bg-list px-1 py-0.5 font-mono text-[10.5px] text-fg-muted tabular-nums">
              :{service.port}
            </span>
          )}
          {hasConfigPath && (
            <Tooltip title={'Config: ' + service.plist!}>
              <span className="inline-flex cursor-help items-center gap-1 rounded bg-accent-soft/60 px-1 py-0.5 text-[10.5px] font-medium text-accent">
                <FileCog className="h-2.5 w-2.5" aria-hidden />
                Config
              </span>
            </Tooltip>
          )}
        </div>
        <ServiceDependencies service={service} services={services} />
      </div>
      {isRunning && (
        <div className="hidden shrink-0 xl:block">
          <ServiceStatsInline
            cpu={service.cpu}
            memoryBytes={service.memoryBytes}
            uptimeSecs={service.uptimeSecs}
          />
        </div>
      )}
      <div className="flex shrink-0 items-center gap-2">
        <ServiceActions service={service} compact />
        <ServiceMenu service={service} />
      </div>
    </div>
  );
};
