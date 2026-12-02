import { z } from 'zod';

/** Mirrors Rust `RuntimeDto` (serde camelCase). */
export const runtimeSchema = z.object({
  id: z.string(),
  label: z.string(),
  /** The version the tool reported; null when missing or unreadable. */
  version: z.string().nullable(),
  /** Full path of the binary, when it was found. */
  path: z.string().nullable(),
});
export type Runtime = z.infer<typeof runtimeSchema>;

export const runtimesSchema = z.array(runtimeSchema);
