import { useMemo, useState } from 'react';
import { Package } from 'lucide-react';
import { usePackages, usePackagesOutdated } from '@/features/packages/api/usePackages';
import { useUpgradePackage, useUpgradeAll } from '@/features/packages/api/packageMutations';
import { useServices } from '@/shared/brew';
import { useAppContext } from '@/shared/tauri';
import { Spinner } from '@/shared/ui/Spinner';
import { ErrorPanel } from '@/shared/ui/ErrorPanel';
import {
  PackagesToolbar,
  type PackageFilter,
} from '@/features/packages/components/PackagesToolbar';
import { PackagesGrid } from '@/features/packages/components/PackagesGrid';
import { PackagesTable } from '@/features/packages/components/PackagesTable';
import type { SegmentOption } from '@/shared/ui/SegmentedControl';
import { BrewInfoPanel } from '@/features/packages/components/BrewInfoPanel';
import { UninstallDialog } from '@/features/packages/components/UninstallDialog';
import { cn } from '@/shared/lib/cn';

/** winget has no formula/cask split — only "installed" and "updatable". */
const WINDOWS_FILTERS: SegmentOption<PackageFilter>[] = [
  { value: 'all', label: 'All' },
  { value: 'outdated', label: 'Updates' },
];

export const PackagesPage = () => {
  const { data: appContext } = useAppContext();
  const isWindows = appContext?.platform === 'windows';
  const { data, isPending, isError, error, isFetching, refetch } = usePackages();
  const { data: outdated } = usePackagesOutdated();
  const { data: services } = useServices();
  const upgrade = useUpgradePackage();
  const upgradeAll = useUpgradeAll();

  const [query, setQuery] = useState('');
  const [filter, setFilter] = useState<PackageFilter>('all');
  const [selected, setSelected] = useState<string | null>(null);
  const [uninstallTarget, setUninstallTarget] = useState<string | null>(null);

  const serviceNames = useMemo(() => new Set((services ?? []).map((s) => s.name)), [services]);

  // Merge the (background) outdated status onto the installed list. Until it
  // resolves, packages simply show as up-to-date — the list still renders.
  const packages = useMemo(() => {
    if (!data) return [];
    const byName = new Map((outdated ?? []).map((o) => [o.name, o]));
    return data.map((p) => {
      const o = byName.get(p.name);
      return o ? { ...p, outdated: true, latestVersion: o.latestVersion, pinned: o.pinned } : p;
    });
  }, [data, outdated]);

  const upgradingName = upgrade.isPending ? upgrade.variables?.name : undefined;

  const outdatedCount = useMemo(
    () => packages.filter((p) => p.outdated && !p.pinned).length,
    [packages],
  );
  const pinnedCount = useMemo(() => packages.filter((p) => p.pinned).length, [packages]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return packages.filter((p) => {
      if (filter === 'formula' && p.kind !== 'formula') return false;
      if (filter === 'cask' && p.kind !== 'cask') return false;
      if (filter === 'outdated' && !p.outdated) return false;
      return !q || p.name.toLowerCase().includes(q);
    });
  }, [packages, query, filter]);

  return (
    <div className="flex h-full flex-col">
      <header className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper/50 px-6 py-4 backdrop-blur-xl">
        <div className="flex min-w-0 items-center gap-3">
          <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-accent-soft text-accent shadow-xs">
            <Package className="h-5 w-5" aria-hidden />
          </span>
          <div className="min-w-0">
            <h1 className="text-lg font-semibold tracking-tight text-fg">Packages</h1>
            <p className="truncate text-sm text-fg-muted tabular-nums">
              {isWindows ? 'Everything WinGet has installed' : 'Everything Homebrew installed'}
              {!isPending && !isError && (
                <>
                  {' · '}
                  {packages.length} packages
                  {outdatedCount > 0 && ` · ${outdatedCount} can update`}
                  {(query || filter !== 'all') && ` · ${filtered.length} shown`}
                </>
              )}
            </p>
          </div>
        </div>
        <PackagesToolbar
          query={query}
          onQueryChange={setQuery}
          filter={filter}
          onFilterChange={setFilter}
          outdatedCount={outdatedCount}
          onUpgradeAll={() => upgradeAll.mutate()}
          isUpgradingAll={upgradeAll.isPending}
          onRefresh={() => void refetch()}
          isFetching={isFetching}
          filters={isWindows ? WINDOWS_FILTERS : undefined}
        />
      </header>

      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper px-6 py-2.5">
        <dl className="flex flex-wrap items-center gap-1.5">
          <div className="flex items-baseline gap-1.5 rounded-lg border border-border/70 bg-list/30 px-2.5 py-1">
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Installed
            </dt>
            <dd className="text-sm font-semibold text-fg tabular-nums">{packages.length}</dd>
          </div>
          <div
            className={cn(
              'flex items-baseline gap-1.5 rounded-lg border px-2.5 py-1',
              outdatedCount > 0 ? 'border-warn/25 bg-warn-soft/60' : 'border-border/70 bg-list/30',
            )}
          >
            <dt
              className={cn(
                'text-[10px] font-medium tracking-wider uppercase',
                outdatedCount > 0 ? 'text-warn' : 'text-fg-subtle',
              )}
            >
              Updates
            </dt>
            <dd
              className={cn(
                'text-sm font-semibold tabular-nums',
                outdatedCount > 0 ? 'text-warn' : 'text-fg',
              )}
            >
              {outdatedCount}
            </dd>
          </div>
          <div className="flex items-baseline gap-1.5 rounded-lg border border-border/70 bg-list/30 px-2.5 py-1">
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Pinned
            </dt>
            <dd className="text-sm font-semibold text-fg tabular-nums">{pinnedCount}</dd>
          </div>
          {(query || filter !== 'all') && (
            <div className="flex items-baseline gap-1.5 rounded-lg border border-accent/25 bg-accent-soft/60 px-2.5 py-1">
              <dt className="text-[10px] font-medium tracking-wider text-accent uppercase">
                Shown
              </dt>
              <dd className="text-sm font-semibold text-accent tabular-nums">{filtered.length}</dd>
            </div>
          )}
        </dl>
        <p className="hidden text-[11px] text-fg-subtle lg:block">
          {isWindows
            ? 'WinGet reports package IDs; hover a truncated ID to read the full value.'
            : 'Formulae and casks come from Homebrew; select a row for details.'}
        </p>
      </div>

      <div className="flex min-h-0 flex-1">
        <div className="min-w-0 flex-1">
          {isPending ? (
            <div className="flex h-full items-center justify-center">
              <Spinner />
            </div>
          ) : isError ? (
            <div className="m-6">
              <ErrorPanel
                error={error}
                fallback="Failed to list packages"
                onRetry={() => void refetch()}
              />
            </div>
          ) : isWindows ? (
            <div className="h-full min-h-0 overflow-auto">
              <PackagesGrid
                packages={filtered}
                serviceNames={serviceNames}
                onUninstall={setUninstallTarget}
                onUpgrade={(name) => upgrade.mutate({ name })}
                upgradingName={upgradingName}
              />
            </div>
          ) : (
            <PackagesTable
              packages={filtered}
              serviceNames={serviceNames}
              onSelect={setSelected}
              showInfo
              onUninstall={setUninstallTarget}
              onUpgrade={(name) => upgrade.mutate({ name })}
              upgradingName={upgradingName}
            />
          )}
        </div>
        {!isWindows && selected && (
          <BrewInfoPanel name={selected} onClose={() => setSelected(null)} />
        )}
      </div>

      <UninstallDialog
        key={uninstallTarget ?? 'none'}
        name={uninstallTarget}
        onClose={() => setUninstallTarget(null)}
      />
    </div>
  );
};
