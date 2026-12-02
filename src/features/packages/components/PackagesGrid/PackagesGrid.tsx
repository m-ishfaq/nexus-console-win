import { Package } from 'lucide-react';
import { Button } from '@/shared/ui/Button';
import { OutdatedBadge } from '@/features/packages/components/OutdatedBadge';
import { PackageActions } from '@/features/packages/components/PackageActions';
import { cn } from '@/shared/lib/cn';
import type { PackageDto } from '@/features/packages/api/packages.schema';

interface Props {
  packages: PackageDto[];
  serviceNames: Set<string>;
  onUninstall: (name: string) => void;
  onUpgrade: (name: string) => void;
  upgradingName?: string;
}

/** Dense card grid for winget installs. A table hides the two things that make
 * a Windows package identifiable — its id and its source — so each card shows
 * name, id, version (and the newer version when there is one) plus the actions
 * that apply. */
export const PackagesGrid = ({
  packages,
  serviceNames,
  onUninstall,
  onUpgrade,
  upgradingName,
}: Props) => {
  if (packages.length === 0) {
    return (
      <p className="px-6 py-10 text-sm text-fg-muted">
        No packages match. Clear the filter or search for another name.
      </p>
    );
  }

  return (
    <ul className="grid grid-cols-1 gap-2.5 p-6 pt-4 sm:grid-cols-2 xl:grid-cols-3 2xl:grid-cols-4">
      {packages.map((p) => {
        const canUpgrade = p.outdated && !p.pinned;
        const busy = upgradingName === p.name;
        return (
          <li
            key={p.name}
            className={cn(
              'group flex flex-col gap-2 rounded-xl border bg-paper p-3 shadow-card transition-[border-color,box-shadow] hover:shadow-raised',
              p.outdated
                ? 'border-warn/30 hover:border-warn/50'
                : 'border-border hover:border-border-strong',
            )}
          >
            <div className="flex items-start gap-2.5">
              <span
                aria-hidden
                className={cn(
                  'flex h-8 w-8 shrink-0 items-center justify-center rounded-lg ring-1',
                  p.outdated
                    ? 'bg-warn-soft text-warn ring-warn/20'
                    : 'bg-accent-soft text-accent ring-accent/10',
                )}
              >
                <Package className="h-4 w-4" />
              </span>
              <div className="min-w-0 flex-1">
                <p className="truncate text-[13px] font-medium text-fg" title={p.name}>
                  {p.name}
                </p>
                <p
                  className="mt-0.5 truncate font-mono text-[11px] text-fg-subtle"
                  title={p.id ?? undefined}
                >
                  {p.id ?? 'no package id'}
                </p>
              </div>
              {p.outdated && <OutdatedBadge latestVersion={p.latestVersion} />}
            </div>

            <div className="flex flex-wrap items-center gap-1.5 text-[11px] text-fg-subtle tabular-nums">
              <span className="rounded bg-list px-1.5 py-0.5 font-mono" title="Installed version">
                {p.version}
              </span>
              {p.source && (
                <span className="rounded bg-list px-1.5 py-0.5" title="Package source">
                  {p.source}
                </span>
              )}
              {p.pinned && (
                <span
                  className="rounded bg-warn-soft px-1.5 py-0.5 text-warn"
                  title="Upgrades skipped"
                >
                  pinned
                </span>
              )}
            </div>

            <div className="mt-auto flex items-center gap-1.5 border-t border-border/60 pt-2">
              <span className="inline-flex items-center gap-1.5 text-[11px] text-fg-subtle">
                <span
                  aria-hidden
                  className={cn(
                    'h-1.5 w-1.5 rounded-full',
                    canUpgrade ? 'bg-warn-dot' : p.outdated ? 'bg-stopped-dot' : 'bg-running-dot',
                  )}
                />
                {canUpgrade ? 'Update available' : p.pinned ? 'Pinned' : 'Up to date'}
              </span>
              {canUpgrade && (
                <Button
                  size="sm"
                  variant="secondary"
                  className="ml-1 h-7 px-2 text-xs"
                  disabled={busy}
                  onClick={() => onUpgrade(p.name)}
                >
                  {busy ? 'Upgrading…' : 'Upgrade'}
                </Button>
              )}
              <div className="ml-auto flex items-center gap-1">
                <PackageActions
                  pkg={p}
                  isServiceCapable={serviceNames.has(p.name)}
                  onInfo={() => {}}
                  showInfo={false}
                  onUninstall={() => onUninstall(p.name)}
                />
              </div>
            </div>
          </li>
        );
      })}
    </ul>
  );
};
