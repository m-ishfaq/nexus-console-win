import { z } from 'zod';

/** Mirrors Rust `CredentialDto`. The password itself is never part of a DTO;
 * `hasPassword` only says whether the OS vault holds one. */
export const credentialSchema = z.object({
  id: z.string(),
  title: z.string(),
  username: z.string(),
  url: z.string().nullable(),
  notes: z.string().nullable(),
  tags: z.array(z.string()),
  hasPassword: z.boolean(),
  createdMs: z.number(),
  updatedMs: z.number(),
});
export type Credential = z.infer<typeof credentialSchema>;

/** What save sends. Omitting `password` keeps the stored one; an empty string
 * removes it. */
export type CredentialInput = {
  id?: string;
  title: string;
  username: string;
  url: string | null;
  notes: string | null;
  tags: string[];
  password?: string;
};

/** Mirrors Rust `ImportSummaryDto`. */
export const importSummarySchema = z.object({
  imported: z.number(),
  skipped: z.number(),
  format: z.enum(['nxvault', 'json', 'csv']),
});
export type ImportSummary = z.infer<typeof importSummarySchema>;

export type GenerateOptions = {
  length: number;
  uppercase: boolean;
  lowercase: boolean;
  numbers: boolean;
  symbols: boolean;
};

export const CHARACTER_SETS = [
  { id: 'uppercase', label: 'Uppercase', sample: 'A–Z' },
  { id: 'lowercase', label: 'Lowercase', sample: 'a–z' },
  { id: 'numbers', label: 'Numbers', sample: '0–9' },
  { id: 'symbols', label: 'Symbols', sample: '!@#$' },
] as const;

export type CharacterSetId = (typeof CHARACTER_SETS)[number]['id'];
