import { z } from 'zod';

/** Mirrors Rust `ChatToolDto`. */
export const chatToolSchema = z.object({
  id: z.string(),
  label: z.string(),
  installed: z.boolean(),
  sessions: z.number(),
  /** Why the list is empty or partial. */
  note: z.string().nullable(),
});
export type ChatTool = z.infer<typeof chatToolSchema>;

/** Mirrors Rust `ChatSessionDto`. */
export const chatSessionSchema = z.object({
  tool: z.string(),
  toolLabel: z.string(),
  id: z.string(),
  title: z.string(),
  project: z.string().nullable(),
  path: z.string().nullable(),
  messages: z.number().nullable(),
  updatedMs: z.number().nullable(),
});
export type ChatSession = z.infer<typeof chatSessionSchema>;

/** Mirrors Rust `ChatIndexDto`. */
export const chatIndexSchema = z.object({
  tools: z.array(chatToolSchema),
  sessions: z.array(chatSessionSchema),
});
export type ChatIndex = z.infer<typeof chatIndexSchema>;

/** Mirrors Rust `ChatMessageDto`. */
export const chatMessageSchema = z.object({
  role: z.string(),
  text: z.string(),
});
export const chatTranscriptSchema = z.array(chatMessageSchema);
