import { z } from 'zod';

/** Mirrors Rust `LogicalDrive` (platform::LogicalDrive). */
export const logicalDriveSchema = z.object({
  letter: z.string(),
  label: z.string(),
  driveType: z.string(),
  fileSystem: z.string(),
  totalBytes: z.number(),
  freeBytes: z.number(),
  ready: z.boolean(),
});
export type LogicalDrive = z.infer<typeof logicalDriveSchema>;

/** Mirrors Rust `FileEntryDto`. */
export const fileEntrySchema = z.object({
  name: z.string(),
  path: z.string(),
  isDir: z.boolean(),
  sizeBytes: z.number(),
  modifiedMs: z.number().nullable(),
  hidden: z.boolean(),
  system: z.boolean(),
  readonly: z.boolean(),
  extension: z.string(),
});
export type FileEntry = z.infer<typeof fileEntrySchema>;

/** Mirrors Rust `FileListingDto`. */
export const fileListingSchema = z.object({
  path: z.string(),
  parent: z.string().nullable(),
  entries: z.array(fileEntrySchema),
  hiddenCount: z.number(),
  truncated: z.boolean(),
});
export type FileListing = z.infer<typeof fileListingSchema>;

/** Mirrors Rust `FilePropertiesDto`. */
export const filePropertiesSchema = z.object({
  name: z.string(),
  path: z.string(),
  parent: z.string().nullable(),
  isDir: z.boolean(),
  extension: z.string(),
  sizeBytes: z.number(),
  createdMs: z.number().nullable(),
  modifiedMs: z.number().nullable(),
  accessedMs: z.number().nullable(),
  hidden: z.boolean(),
  system: z.boolean(),
  readonly: z.boolean(),
});
export type FileProperties = z.infer<typeof filePropertiesSchema>;

/** Mirrors Rust `FileSearchResultDto`. */
export const fileSearchResultSchema = z.object({
  matches: z.array(fileEntrySchema),
  truncated: z.boolean(),
  scanned: z.number(),
});
export type FileSearchResult = z.infer<typeof fileSearchResultSchema>;

/** Mirrors Rust `FilePreviewDto`. */
export const filePreviewSchema = z.object({
  kind: z.enum(['image', 'text', 'none']),
  mime: z.string(),
  text: z.string().nullable(),
  data: z.string().nullable(),
  truncated: z.boolean(),
  reason: z.string().nullable(),
});
export type FilePreview = z.infer<typeof filePreviewSchema>;

/** Mirrors Rust `FilePlaceDto`. */
export const filePlaceSchema = z.object({
  id: z.string(),
  label: z.string(),
  path: z.string(),
});
export type FilePlace = z.infer<typeof filePlaceSchema>;
