import { z } from 'zod';

export const portDtoSchema = z.object({
  pid: z.number(),
  command: z.string(),
  user: z.string(),
  port: z.number(),
  proto: z.string(),
  address: z.string().nullable(),
  cpu: z.number().nullable(),
  memoryBytes: z.number().nullable(),
});
export const portsSchema = z.array(portDtoSchema);
export type PortDto = z.infer<typeof portDtoSchema>;

export const portConflictDtoSchema = z.object({
  port: z.number(),
  name: z.string(),
  pid: z.number(),
});
export const portConflictsSchema = z.array(portConflictDtoSchema);
export type PortConflict = z.infer<typeof portConflictDtoSchema>;
