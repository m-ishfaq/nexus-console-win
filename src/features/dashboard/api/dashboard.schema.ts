import { z } from 'zod';

/** Mirrors Rust `SystemMetrics` (serde camelCase). Every metric is nullable:
 * the UI shows "—" for anything the machine could not report. */
export const systemMetricsSchema = z.object({
  platform: z.string(),
  cpuPercent: z.number().nullable(),
  memoryTotalBytes: z.number().nullable(),
  memoryUsedBytes: z.number().nullable(),
  diskFreeBytes: z.number().nullable(),
  diskTotalBytes: z.number().nullable(),
  processCount: z.number().nullable(),
  listenerCount: z.number().nullable(),
  lastUpdated: z.number(),
});

export type SystemMetrics = z.infer<typeof systemMetricsSchema>;
