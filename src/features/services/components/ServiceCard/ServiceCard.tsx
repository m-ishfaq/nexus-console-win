import { FileCog, GripVertical } from 'lucide-react';
import { Tooltip } from '@/shared/ui/Tooltip';
import { StatusChip } from '@/shared/ui/StatusChip';
import { ServiceStatsInline } from '@/features/services/components/ServiceStatsInline';
import { LinkChip } from '@/features/services/components/LinkChip';
import { ServiceActions } from '@/features/services/components/ServiceActions';
import { ServiceMenu } from '@/features/services/components/ServiceMenu';
import { ServiceDependencies } from '@/features/services/components/ServiceDependencies';
import { cn } from '@/shared/lib/cn';
import { cardStyles } from './ServiceCard.styles';
import { iconFor, STATUS_TONE } from './ServiceCard.config';
import type { ServiceCardProps } from './ServiceCard.types';

export const ServiceCard = ({ service, services = [], dragHandle }: ServiceCardProps) => {
  const Icon = iconFor(service.formula);
  const installed = service.status !== 'notInstalled';
  const hasConfigPath = service.plist != null;

  return (
    <div data-service-card className={cn(cardStyles, !installed && 'border-dashed')}>
      {/* Info region grows so the footer pins to the card bottom — every
        card in a row shares one height, and every action row lines up. */}
      <div className="flex-1">
        {/* Header: identity + overflow menu */}
        <div className="flex items-start justify-between gap-2">
          <div className="flex min-w-0 items-start gap-2.5">
            <div
              aria-hidden
              className={cn(
                'flex h-9 w-9 shrink-0 items-center justify-center rounded-lg',
                STATUS_TONE[service.status],
              )}
            >
              <Icon className="h-4 w-4" />
            </div>
            <div className="min-w-0">
              <h3 className="truncate text-sm font-semibold text-fg">{service.displayName}</h3>
              <div className="mt-0.5 flex min-w-0 flex-wrap items-center gap-1.5 text-xs">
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
            </div>
          </div>
          <div className="flex shrink-0 items-center gap-0.5">
            {dragHandle && (
              <button
                type="button"
                draggable
                aria-label={`Reorder ${service.displayName}`}
                title="Drag to reorder"
                onDragStart={dragHandle.onDragStart}
                onDragEnd={dragHandle.onDragEnd}
                className="cursor-grab rounded-md p-1 text-fg-subtle transition-colors hover:bg-list hover:text-fg active:cursor-grabbing"
              >
                <GripVertical className="h-4 w-4" />
              </button>
            )}
            <ServiceMenu service={service} />
          </div>
        </div>

        {/* Status: label + link intent + live PID */}
        <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
          <StatusChip status={service.status} />
          {installed && <LinkChip linkState={service.linkState} />}
          {installed && service.pid != null && (
            <span
              title="Process ID"
              className="rounded-full bg-list px-1.5 py-0.5 font-mono text-[10.5px] text-fg-subtle tabular-nums"
            >
              PID {service.pid}
            </span>
          )}
        </div>

        <ServiceDependencies service={service} services={services} />

        {/* Live metrics — always shown for installed services; a stopped
          service reads 0 (not hidden) so cards stay uniform. */}
        {installed && (
          <div className="mt-2.5">
            <ServiceStatsInline
              layout="tiles"
              cpu={service.cpu ?? 0}
              memoryBytes={service.memoryBytes ?? 0}
              uptimeSecs={service.uptimeSecs ?? 0}
            />
          </div>
        )}

        {!installed && (
          <p className="mt-2.5 text-[11.5px] leading-snug text-fg-subtle">
            Not on this machine yet. Install it to manage it from here.
          </p>
        )}
      </div>

      {/* Action footer — one grouped row, divided from the info above */}
      <div className="mt-3 border-t border-border pt-3">
        <ServiceActions service={service} />
      </div>
    </div>
  );
};
