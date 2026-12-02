export interface ServiceStatsInlineProps {
  cpu: number | null;
  memoryBytes: number | null;
  uptimeSecs: number | null;
  /** `inline` for list rows, `tiles` for the roomier grid cards. */
  layout?: 'inline' | 'tiles';
}
