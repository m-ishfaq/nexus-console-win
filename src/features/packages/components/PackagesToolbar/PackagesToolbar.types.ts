import type { SegmentOption } from '@/shared/ui/SegmentedControl';

export type PackageFilter = 'all' | 'formula' | 'cask' | 'outdated';

export interface PackagesToolbarProps {
  query: string;
  onQueryChange: (value: string) => void;
  filter: PackageFilter;
  onFilterChange: (filter: PackageFilter) => void;
  outdatedCount: number;
  onUpgradeAll: () => void;
  isUpgradingAll: boolean;
  onRefresh: () => void;
  isFetching: boolean;
  /** Platform-appropriate filters (Formula/Cask are Homebrew-only). */
  filters?: SegmentOption<PackageFilter>[];
  /** Bulk upgrade does not exist on Windows yet — hide the button there. */
  showUpgradeAll?: boolean;
}
