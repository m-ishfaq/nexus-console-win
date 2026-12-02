import { z } from 'zod';

/** Mirrors Rust `DockerStatusDto` (serde camelCase). */
export const dockerStatusSchema = z.object({
  cliInstalled: z.boolean(),
  cliVersion: z.string().nullable(),
  engineRunning: z.boolean(),
  serverVersion: z.string().nullable(),
  composeVersion: z.string().nullable(),
  engineError: z.string().nullable(),
});
export type DockerStatus = z.infer<typeof dockerStatusSchema>;

/** Mirrors Rust `DockerContainerDto`. */
export const dockerContainerSchema = z.object({
  id: z.string(),
  name: z.string(),
  image: z.string(),
  state: z.string(),
  status: z.string(),
  ports: z.array(z.string()),
  created: z.string(),
});
export type DockerContainer = z.infer<typeof dockerContainerSchema>;

export const dockerContainersSchema = z.array(dockerContainerSchema);
