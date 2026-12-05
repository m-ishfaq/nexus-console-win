import { invoke } from '@tauri-apps/api/core';
import type { ZodType } from 'zod';
import { CMD } from './commands';
import { IpcError } from './ipc-error';
import { requestUnlock } from './unlock';

/** Never auto-unlock for the unlock command itself — a `locked` reply there
 * would recurse into a second password prompt. */
const NO_AUTO_UNLOCK = new Set<string>([
  CMD.APP_LOCK_UNLOCK,
  CMD.APP_LOCK_UNLOCK_HELLO,
]);

/** The one typed IPC entry point: invoke a Rust command and zod-validate its
 * result at the trust boundary. Only this module talks to @tauri-apps/api.
 *
 * `AppError::Locked` is special: it means the app lock refused a dangerous
 * action. Ask the global gate for the password and retry exactly once. Rust
 * still does the verification and the retry is still gated — the frontend only
 * supplies what the user typed. */
async function callOnce<T>(
  cmd: string,
  args: Record<string, unknown> | undefined,
  schema: ZodType<T>,
): Promise<T> {
  let raw: unknown;
  try {
    raw = await invoke(cmd, args);
  } catch (e) {
    throw IpcError.from(e);
  }
  const parsed = schema.safeParse(raw);
  if (!parsed.success) {
    throw IpcError.fromZod(cmd, parsed.error);
  }
  return parsed.data;
}

async function callVoid(cmd: string, args?: Record<string, unknown>): Promise<void> {
  try {
    await invoke(cmd, args);
  } catch (e) {
    throw IpcError.from(e);
  }
}

export async function ipc<T>(
  cmd: string,
  args: Record<string, unknown> | undefined,
  schema: ZodType<T>,
): Promise<T> {
  try {
    return await callOnce(cmd, args, schema);
  } catch (e) {
    if (
      e instanceof IpcError &&
      e.kind === 'locked' &&
      !NO_AUTO_UNLOCK.has(cmd) &&
      (await requestUnlock(e.message))
    ) {
      return callOnce(cmd, args, schema);
    }
    throw e;
  }
}

/** For commands that return nothing (mutations). No result to validate. */
export async function ipcVoid(cmd: string, args?: Record<string, unknown>): Promise<void> {
  try {
    return await callVoid(cmd, args);
  } catch (e) {
    if (
      e instanceof IpcError &&
      e.kind === 'locked' &&
      !NO_AUTO_UNLOCK.has(cmd) &&
      (await requestUnlock(e.message))
    ) {
      return callVoid(cmd, args);
    }
    throw e;
  }
}
