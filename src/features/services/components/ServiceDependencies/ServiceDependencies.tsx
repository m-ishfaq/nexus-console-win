import { GitBranch } from 'lucide-react';
import { cn } from '@/shared/lib/cn';
import type { ReconciledService } from '@/shared/brew';

interface ServiceDependenciesProps {
  service: ReconciledService;
  /** Everything currently managed, used to resolve a dependency's live status. */
  services: ReconciledService[];
}

const isUp = (s: ReconciledService) => s.status === 'running' || s.status === 'starting';

/** Real SCM dependency names (Windows). A dependency that is managed here but
 * not running is shown as a warning — nothing is inferred for services this
 * list doesn't know about. */
export const ServiceDependencies = ({ service, services }: ServiceDependenciesProps) => {
  const names = service.dependsOn;
  if (!names || names.length === 0) return null;

  // Raw SCM dependencies include core system services (Tcpip, RpcSs, …). Only
  // the ones this app manages are actionable, so only those are shown; the
  // complete list stays available in the tooltip.
  const rows = names.flatMap((name) => {
    const dep = services.find(
      (s) =>
        s.formula.toLowerCase() === name.toLowerCase() ||
        s.displayName.toLowerCase() === name.toLowerCase(),
    );
    return dep ? [{ name, status: isUp(dep) ? ('up' as const) : ('down' as const) }] : [];
  });
  if (rows.length === 0) return null;
  const down = rows.filter((r) => r.status === 'down');

  return (
    <div
      className="mt-2 flex flex-wrap items-center gap-1.5 text-xs"
      title={
        down.length > 0
          ? `Start first: ${down.map((r) => r.name).join(', ')}`
          : `Depends on: ${names.join(', ')}`
      }
    >
      <GitBranch className="h-3 w-3 shrink-0 text-fg-subtle" aria-hidden />
      {rows.map((row) => (
        <span
          key={row.name}
          className={cn(
            'rounded border px-1.5 py-0.5 font-mono',
            row.status === 'down'
              ? 'border-danger/30 bg-danger-soft text-danger'
              : 'border-border text-fg-subtle',
          )}
        >
          {row.name}
          {row.status === 'down' && ' · stopped'}
        </span>
      ))}
    </div>
  );
};
