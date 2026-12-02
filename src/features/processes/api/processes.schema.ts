import { z } from 'zod';

/** Mirrors Rust `ProcessInfo` (serde camelCase). Optional fields are null when
 * Windows hides them (protected processes). */
export const processDtoSchema = z.object({
  pid: z.number(),
  name: z.string(),
  exePath: z.string().nullable(),
  commandLine: z.string().nullable(),
  cpuPercent: z.number().nullable(),
  memoryBytes: z.number().nullable(),
  parentPid: z.number().nullable(),
  threads: z.number().nullable(),
  handles: z.number().nullable(),
  /** Process start time, unix epoch ms. null when Windows hides it. */
  startedAtMs: z.number().nullable(),
});
export const processesSchema = z.array(processDtoSchema);
export type ProcessDto = z.infer<typeof processDtoSchema>;
