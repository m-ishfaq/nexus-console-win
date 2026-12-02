import { z } from 'zod';

/** Mirrors Rust `HostsEntry` — one active mapping line. */
export const hostsEntrySchema = z.object({
  line: z.number(),
  ip: z.string(),
  hostnames: z.array(z.string()),
  comment: z.string().nullable(),
});
export type HostsEntry = z.infer<typeof hostsEntrySchema>;

/** Mirrors Rust `HostsFileDto`. `writable` is false when the file's encoding
 * cannot represent an edit — the editor stays view-only and says why. */
export const hostsFileSchema = z.object({
  path: z.string(),
  content: z.string(),
  encoding: z.string(),
  entries: z.array(hostsEntrySchema),
  writable: z.boolean(),
  readOnlyReason: z.string().nullable(),
});
export type HostsFile = z.infer<typeof hostsFileSchema>;

/** Mirrors Rust `EnvVarDto`. `protected` variables cannot be deleted. */
export const envVarSchema = z.object({
  name: z.string(),
  value: z.string(),
  kind: z.string(),
  protected: z.boolean(),
});
export type EnvVar = z.infer<typeof envVarSchema>;

/** Mirrors Rust `PathEntryDto`. */
export const pathEntrySchema = z.object({
  entry: z.string(),
  expandable: z.boolean(),
  exists: z.boolean(),
});
export type PathEntry = z.infer<typeof pathEntrySchema>;

/** Mirrors Rust `EnvDto`. */
export const envSchema = z.object({
  variables: z.array(envVarSchema),
  pathRaw: z.string(),
  pathExpandable: z.boolean(),
  pathEntries: z.array(pathEntrySchema),
});
export type Env = z.infer<typeof envSchema>;

/** Mirrors Rust `StartupItemDto`. */
export const startupItemSchema = z.object({
  id: z.string(),
  name: z.string(),
  command: z.string(),
  scope: z.string(),
  source: z.string(),
  enabled: z.boolean(),
  editable: z.boolean(),
  reason: z.string().nullable(),
});
export type StartupItem = z.infer<typeof startupItemSchema>;
