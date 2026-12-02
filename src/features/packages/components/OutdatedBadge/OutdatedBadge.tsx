import { ArrowUpRight } from 'lucide-react';

export const OutdatedBadge = ({ latestVersion }: { latestVersion: string | null }) => (
  <span className="inline-flex shrink-0 items-center gap-0.5 rounded-full bg-warn-soft px-2 py-0.5 text-xs font-medium text-warn">
    <ArrowUpRight className="h-3 w-3" aria-hidden />
    {latestVersion ? `${latestVersion} available` : 'Outdated'}
  </span>
);
