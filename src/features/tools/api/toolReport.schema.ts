import { z } from 'zod';

/** Mirrors Rust `ToolReportDto` (serde camelCase). */
export const toolReportSchema = z.object({
  id: z.string(),
  label: z.string(),
  installed: z.boolean(),
  cliPath: z.string().nullable(),
  version: z.string().nullable(),
  dataFiles: z.array(
    z.object({
      label: z.string(),
      path: z.string(),
      sizeBytes: z.number().nullable(),
    }),
  ),
  projects: z.array(
    z.object({
      name: z.string(),
      path: z.string(),
      sessions: z.number().nullable(),
      lastUsedMs: z.number().nullable(),
    }),
  ),
  note: z.string().nullable(),
});
export type ToolReport = z.infer<typeof toolReportSchema>;
