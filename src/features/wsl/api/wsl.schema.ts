import { z } from 'zod';

/** Mirrors Rust `WslDistroDto`. */
export const wslDistroSchema = z.object({
  name: z.string(),
  state: z.string(),
  version: z.number().nullable(),
  isDefault: z.boolean(),
});
export type WslDistro = z.infer<typeof wslDistroSchema>;

/** Mirrors Rust `WslStatusDto`. `error` carries WSL's own message when listing
 * failed, so the page can show the real reason instead of "no distros". */
export const wslStatusSchema = z.object({
  cliAvailable: z.boolean(),
  version: z.string().nullable(),
  distros: z.array(wslDistroSchema),
  error: z.string().nullable(),
});
export type WslStatus = z.infer<typeof wslStatusSchema>;
