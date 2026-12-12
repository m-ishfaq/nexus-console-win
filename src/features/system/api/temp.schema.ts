import { z } from 'zod';

/** Mirrors Rust `FixedDrive` (platform::FixedDrive). */
export const fixedDriveSchema = z.object({
  letter: z.string(),
  label: z.string(),
  totalBytes: z.number(),
  freeBytes: z.number(),
});
export type FixedDrive = z.infer<typeof fixedDriveSchema>;

/** Mirrors Rust `TempLocationDto`. `id` is the only value the clean command
 * accepts; the path is display-only. */
export const tempLocationSchema = z.object({
  id: z.string(),
  label: z.string(),
  path: z.string(),
  drive: z.string(),
  kind: z.string(),
  bytes: z.number(),
  files: z.number(),
  accessible: z.boolean(),
  note: z.string().nullable(),
});
export type TempLocation = z.infer<typeof tempLocationSchema>;

/** Mirrors Rust `TempScanDto`. */
export const tempScanSchema = z.object({
  drives: z.array(fixedDriveSchema),
  locations: z.array(tempLocationSchema),
  totalBytes: z.number(),
  totalFiles: z.number(),
  scannedMs: z.number(),
  warning: z.string().nullable(),
});
export type TempScan = z.infer<typeof tempScanSchema>;

/** Mirrors Rust `TempCleanReportDto`. */
export const tempCleanReportSchema = z.object({
  freedBytes: z.number(),
  removedFiles: z.number(),
  skippedLocked: z.number(),
  skippedRecent: z.number(),
  unreadableFolders: z.number(),
  errors: z.array(z.string()),
  cleanedLabels: z.array(z.string()),
});
export type TempCleanReport = z.infer<typeof tempCleanReportSchema>;
