import { Button } from '@/shared/ui/Button';
import { OutdatedBadge } from '@/features/packages/components/OutdatedBadge';
import { PackageActions } from '@/features/packages/components/PackageActions';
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
    <ul className="grid grid-cols-1 gap-2.5 p-6 pt-4 min-[1790px]:grid-cols-5 sm:grid-cols-2 xl:grid-cols-3 2xl:grid-cols-4">
      {packages.map((p) => (
        <li
          key={p.name}
          className="group flex flex-col gap-2 rounded-xl border border-border bg-paper p-3 shadow-card transition-[border-color,box-shadow] hover:border-border-strong hover:shadow-raised"
        >
          <div className="flex items-start justify-between gap-2">
            <div className="min-w-0">
              <p className="truncate text-[13px] font-medium text-fg" title={p.name}>
                {p.name}
              </p>
              <p
                className="mt-0.5 truncate font-mono text-[11px] text-fg-subtle"
                title={p.id ?? undefined}
              >
                {p.id ?? 'no id'}
              </p>
            </div>
            {p.outdated && <OutdatedBadge latestVersion={p.latestVersion} />}
          </div>

          <div className="flex flex-wrap items-center gap-1.5 text-[11px] text-fg-subtle tabular-nums">
            <span className="rounded bg-list px-1.5 py-0.5 font-mono">{p.version}</span>
            {p.source && <span className="rounded bg-list px-1.5 py-0.5">{p.source}</span>}
            {p.pinned && (
              <span className="rounded bg-warn-soft px-1.5 py-0.5 text-warn">pinned</span>
            )}
          </div>

          <div className="mt-auto flex items-center gap-1.5 border-t border-border/60 pt-2">
            {p.outdated && !p.pinned ? (
              <Button
                size="sm"
                variant="secondary"
                disabled={upgradingName === p.name}
                onClick={() => onUpgrade(p.name)}
              >
                {upgradingName === p.name ? 'Upgrading…' : 'Upgrade'}
              </Button>
            ) : (
              <span className="text-[11px] text-fg-subtle">up to date</span>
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
      ))}
    </ul>
  );
};
