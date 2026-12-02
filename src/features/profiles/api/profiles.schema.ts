import { z } from 'zod';

/** Mirrors Rust `ProfileDto` (serde camelCase). */
export const profileSchema = z.object({
  id: z.string(),
  name: z.string(),
  projects: z.array(z.string()),
  dependencies: z.array(z.string()),
  /** Service names started when they are not already running. */
  services: z.array(z.string()),
  openInIde: z.boolean(),
  ide: z.string().nullable(),
  openInBrowser: z.boolean(),
  openInTerminal: z.boolean(),
  /** Started once, right after Nexus launches. */
  autoStart: z.boolean().default(false),
  createdMs: z.number(),
  running: z.boolean(),
});
export type Profile = z.infer<typeof profileSchema>;

export const profilesSchema = z.array(profileSchema);

/** What create and update send — the stored fields minus id/createdMs. */
export const profileInputSchema = z.object({
  name: z.string(),
  projects: z.array(z.string()),
  dependencies: z.array(z.string()),
  services: z.array(z.string()),
  openInIde: z.boolean(),
  ide: z.string().nullable(),
  openInBrowser: z.boolean(),
  openInTerminal: z.boolean(),
  autoStart: z.boolean().default(false),
});
export type ProfileInput = z.infer<typeof profileInputSchema>;

/** Mirrors Rust `KeptServiceDto`: a service a stop leaves up, and who still
 * needs it, so the dialog can name the profile it is protecting. */
export const keptServiceSchema = z.object({
  service: z.string(),
  /** Running profiles that still declare this service. */
  usedBy: z.array(z.string()),
});
export type KeptService = z.infer<typeof keptServiceSchema>;

/** Mirrors Rust `KeptProjectDto`: a project a stop leaves running because
 * another running profile shares that dev server. */
export const keptProjectSchema = z.object({
  project: z.string(),
  /** Running profiles that also declare this project. */
  usedBy: z.array(z.string()),
});
export type KeptProject = z.infer<typeof keptProjectSchema>;

/** Mirrors Rust `ProfileStopPreviewDto` — the stop dialog's preview. */
export const profileServicesSchema = z.object({
  /** Brought up by a profile start, and no other running profile needs them. */
  stoppable: z.array(z.string()),
  /** Brought up by a profile start, but another running profile still needs it. */
  kept: z.array(keptServiceSchema),
  /** Projects left running for another profile that shares them. */
  keptProjects: z.array(keptProjectSchema).default([]),
});
export type ProfileServices = z.infer<typeof profileServicesSchema>;

/** Mirrors Rust `ProfileRunDto`: `failed` entries are `path: reason`. */
export const profileRunSchema = z.object({
  done: z.array(z.string()),
  failed: z.array(z.string()),
  servicesStarted: z.array(z.string()).default([]),
  servicesRunning: z.array(z.string()).default([]),
  servicesStopped: z.array(z.string()).default([]),
  servicesKept: z.array(z.string()).default([]),
  /** `http://127.0.0.1:PORT` that was opened, when the profile asked for it. */
  openedUrl: z.string().nullable().default(null),
  warnings: z.array(z.string()).default([]),
});
export type ProfileRun = z.infer<typeof profileRunSchema>;
