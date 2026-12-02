import { z } from 'zod';

/** Mirrors Rust `AppContext` (serde camelCase). brew* are null when Homebrew
 * isn't found. This schema is the drift guard between Rust and TS. */
export const appContextSchema = z.object({
  platform: z.string(),
  arch: z.string(),
  brewPrefix: z.string().nullable(),
  brewBin: z.string().nullable(),
  brewVersion: z.string().nullable(),
});
export type AppContext = z.infer<typeof appContextSchema>;

/** Mirrors Rust `ProjectInfo` / `ProjectKind` (serde camelCase, lowercase kind). */
export const projectKindSchema = z.enum([
  'laravel',
  'next',
  'vite',
  'react',
  'node',
  'php',
  'unknown',
]);
export type ProjectKind = z.infer<typeof projectKindSchema>;

export const projectInfoSchema = z.object({
  path: z.string(),
  name: z.string(),
  kind: projectKindSchema,
  packageManager: z.string().nullable(),
  devCommand: z.string().nullable(),
  port: z.number().nullable(),
});
export type ProjectInfo = z.infer<typeof projectInfoSchema>;

/** Mirrors Rust `GitCommit`. */
export const gitCommitSchema = z.object({
  hash: z.string(),
  subject: z.string(),
  committedMs: z.number(),
});
export type GitCommit = z.infer<typeof gitCommitSchema>;

/** Mirrors Rust `ProjectGitStatus` — read-only `git status`/`git log` summary. */
export const projectGitStatusSchema = z.object({
  isRepo: z.boolean(),
  /** null on a detached HEAD. */
  branch: z.string().nullable(),
  ahead: z.number(),
  behind: z.number(),
  staged: z.number(),
  unstaged: z.number(),
  untracked: z.number(),
  lastCommit: gitCommitSchema.nullable(),
});
export type ProjectGitStatus = z.infer<typeof projectGitStatusSchema>;

/** Mirrors Rust `ProjectRunDto` — one supervised project process. */
export const projectRunSchema = z.object({
  path: z.string(),
  pid: z.number(),
  uptimeSecs: z.number(),
  /** The port the run's process tree actually listens on; null if none. */
  port: z.number().nullable(),
});
export type ProjectRun = z.infer<typeof projectRunSchema>;

/** Mirrors Rust `ConfigSnapshotDto` — one timestamped configuration backup. */
export const configSnapshotFileSchema = z.object({
  name: z.string(),
  bytes: z.number(),
});

export const configSnapshotSchema = z.object({
  path: z.string(),
  createdMs: z.number(),
  files: z.array(configSnapshotFileSchema),
});
export type ConfigSnapshot = z.infer<typeof configSnapshotSchema>;

/** Mirrors Rust `ConfigRestoreDto`. */
export const configRestoreSchema = z.object({
  restored: z.array(z.string()),
  skipped: z.array(z.string()),
  safetyBackup: z.string(),
});
export type ConfigRestore = z.infer<typeof configRestoreSchema>;

/** Mirrors Rust `AppError` serialization. */
export const appErrorSchema = z.object({
  kind: z.enum(['shell', 'parse', 'invalidName', 'forbidden', 'notFound', 'io']),
  message: z.string(),
  detail: z.string().optional(),
});
