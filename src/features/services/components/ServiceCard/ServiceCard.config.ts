import { Box, Database, Globe, Layers, type LucideIcon } from 'lucide-react';
import type { ServiceStatus } from '@/shared/ui/StatusChip';

const DB = [
  'postgresql',
  'postgres',
  'mysql',
  'mariadb',
  'mongodb',
  'mongodb-community',
  'memcached',
];

/** Icon per formula (ignoring @version), matching the original app. */
export function iconFor(formula: string): LucideIcon {
  const base = formula.split('@')[0];
  if (base === 'redis' || base === 'valkey') return Layers;
  if (base === 'nginx') return Globe;
  if (DB.includes(base)) return Database;
  return Box;
}

/** Tile tint per status: running reads green, transitions amber, stopped
 * neutral. Colour never carries the meaning alone — the StatusChip label does. */
export const STATUS_TONE: Record<ServiceStatus, string> = {
  running: 'bg-running-soft text-running ring-1 ring-running/20',
  starting: 'bg-warn-soft text-warn ring-1 ring-warn/25',
  stopping: 'bg-warn-soft text-warn ring-1 ring-warn/25',
  stopped: 'bg-list text-fg-muted ring-1 ring-border',
  notInstalled: 'bg-list text-fg-subtle ring-1 ring-border border-dashed',
  error: 'bg-danger-soft text-danger ring-1 ring-danger/25',
};
