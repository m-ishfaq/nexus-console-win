import type { ThemeMode, Layout } from '@/shared/state/settingsSlice';
import type { SegmentOption } from '@/shared/ui/SegmentedControl';

export const THEME_OPTIONS: SegmentOption<ThemeMode>[] = [
  { value: 'system', label: 'System' },
  { value: 'dark', label: 'Dark' },
  { value: 'light', label: 'Light' },
];

export const LAYOUT_OPTIONS: SegmentOption<Layout>[] = [
  { value: 'grid', label: 'Grid' },
  { value: 'list', label: 'List' },
];

/** Poll cadence for the live tabs (services, ports, processes, sessions). */
export const POLL_OPTIONS: SegmentOption<string>[] = [
  { value: '2000', label: '2s' },
  { value: '4000', label: '4s' },
  { value: '8000', label: '8s' },
  { value: '15000', label: '15s' },
];
