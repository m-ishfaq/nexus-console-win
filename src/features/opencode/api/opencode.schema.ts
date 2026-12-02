import { z } from 'zod';

/** Mirrors Rust `OpenCodeProject` (serde camelCase). */
export const openCodeProjectSchema = z.object({
  id: z.string(),
  name: z.string(),
  path: z.string(),
  sessions: z.number(),
  /** Epoch milliseconds; null when the project has no session timestamp. */
  lastActiveMs: z.number().nullable(),
});
export type OpenCodeProject = z.infer<typeof openCodeProjectSchema>;

export const openCodeProjectsSchema = z.array(openCodeProjectSchema);
export const openCodeVersionSchema = z.string().nullable();

/** Mirrors Rust `OpenCodeSession`. */
export const openCodeSessionSchema = z.object({
  id: z.string(),
  title: z.string(),
  updatedMs: z.number().nullable(),
  outcome: z.string().nullable(),
});
export const openCodeSessionsSchema = z.array(openCodeSessionSchema);
export type OpenCodeSession = z.infer<typeof openCodeSessionSchema>;

/** Mirrors Rust `OpenCodeMessage` — user/assistant text only. */
export const openCodeMessageSchema = z.object({ role: z.string(), text: z.string() });
export const openCodeMessagesSchema = z.array(openCodeMessageSchema);
export type OpenCodeMessage = z.infer<typeof openCodeMessageSchema>;
