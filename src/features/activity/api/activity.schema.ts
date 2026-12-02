import { z } from 'zod';

/** Mirrors Rust `ActivityEvent` (serde camelCase). */
export const activityEventSchema = z.object({
  id: z.string(),
  timestampMs: z.number(),
  category: z.enum(['system', 'project', 'service', 'package', 'profile', 'docker']),
  title: z.string(),
  message: z.string(),
});
export type ActivityEvent = z.infer<typeof activityEventSchema>;

export const activityListSchema = z.array(activityEventSchema);
