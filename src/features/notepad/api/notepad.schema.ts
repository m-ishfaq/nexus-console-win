import { z } from 'zod';

/** Mirrors Rust `TextFileDto` (serde camelCase). `readOnly` is set when the
 * bytes cannot be reproduced exactly (non-UTF-8 text), so the page must never
 * offer to save it back. */
export const textFileSchema = z.object({
  path: z.string(),
  name: z.string(),
  content: z.string(),
  encoding: z.enum(['utf-8', 'utf-8-bom', 'utf-16le', 'utf-16be', 'utf-8-lossy']),
  eol: z.enum(['crlf', 'lf', 'cr']),
  bytes: z.number(),
  readOnly: z.boolean(),
});
export type TextFile = z.infer<typeof textFileSchema>;

export type TextEncoding = TextFile['encoding'];
export type TextEol = TextFile['eol'];
