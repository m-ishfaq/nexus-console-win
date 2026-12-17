import { z } from 'zod';
import { CMD } from './commands';
import { ipc } from './invoke';

/** Mirrors Rust `ProtectedAction`. Shipped from Rust so the Settings list is
 * exactly what the guard enforces — never a hand-maintained second copy. */
export const protectedActionSchema = z.object({
  id: z.string(),
  label: z.string(),
  group: z.string(),
});
export type ProtectedAction = z.infer<typeof protectedActionSchema>;

/** Mirrors Rust `LockMethod`. A legacy lock file with no method is a password
 * lock, so the frontend never has to know about that migration. */
export const lockMethodSchema = z.enum(['password', 'hello']);
export type LockMethod = z.infer<typeof lockMethodSchema>;

/** Mirrors Rust `HelloAvailability`. `unsupported` also covers a non-NT
 * platform or a WinRT activation failure — the UI should explain, never assume. */
export const helloAvailabilitySchema = z.enum([
  'available',
  'deviceNotPresent',
  'notConfiguredForUser',
  'disabledByPolicy',
  'deviceBusy',
  'unsupported',
]);
export type HelloAvailability = z.infer<typeof helloAvailabilitySchema>;

/** Mirrors Rust `AppLockStatus` (serde camelCase). */
/** React Query key shared by the entry gate, the sidebar lock button and
 * Settings so all three read and update the same lock status. */
export const APP_LOCK_KEY = ['app-lock'] as const;

export const appLockStatusSchema = z.object({
  enabled: z.boolean(),
  locked: z.boolean(),
  entryLocked: z.boolean(),
  graceSecs: z.number(),
  /** Null while the lock is off. */
  method: lockMethodSchema.nullable(),
  /** The lock file was unreadable; the lock is off until it is set again. */
  corrupted: z.boolean(),
  protected: z.array(protectedActionSchema),
});
export type AppLockStatus = z.infer<typeof appLockStatusSchema>;

/** Mirrors Rust `UnlockResult`. A wrong password is a normal result, not an
 * IPC error, so the dialog can show the attempt count without the global
 * interceptor trying to unlock again. */
export const unlockResultSchema = z.object({
  unlocked: z.boolean(),
  message: z.string().nullable(),
  retryAfterMs: z.number().nullable(),
  status: appLockStatusSchema,
});
export type UnlockResult = z.infer<typeof unlockResultSchema>;

export const appLockStatus = (): Promise<AppLockStatus> =>
  ipc(CMD.APP_LOCK_STATUS, undefined, appLockStatusSchema);

export const appLockEnable = (password: string): Promise<AppLockStatus> =>
  ipc(CMD.APP_LOCK_ENABLE, { password }, appLockStatusSchema);

export const appLockEnableHello = (): Promise<AppLockStatus> =>
  ipc(CMD.APP_LOCK_ENABLE_HELLO, undefined, appLockStatusSchema);

/** Password → Windows Hello. The Rust side proves the current password first,
 * then runs the OS prompt. */
export const appLockSwitchToHello = (current: string): Promise<AppLockStatus> =>
  ipc(CMD.APP_LOCK_SWITCH_TO_HELLO, { current }, appLockStatusSchema);

/** Windows Hello → password. The Rust side asks Hello first, then sets the new
 * password. */
export const appLockSwitchToPassword = (newPassword: string): Promise<AppLockStatus> =>
  ipc(CMD.APP_LOCK_SWITCH_TO_PASSWORD, { newPassword }, appLockStatusSchema);

export const appLockChange = (current: string, newPassword: string): Promise<AppLockStatus> =>
  ipc(CMD.APP_LOCK_CHANGE, { current, newPassword }, appLockStatusSchema);

/** The password is omitted for a Hello lock; Rust refuses instead of guessing. */
export const appLockDisable = (current?: string): Promise<AppLockStatus> =>
  ipc(CMD.APP_LOCK_DISABLE, { current: current ?? null }, appLockStatusSchema);

export const appLockHelloAvailability = (): Promise<HelloAvailability> =>
  ipc(CMD.APP_LOCK_HELLO_AVAILABILITY, undefined, helloAvailabilitySchema);

export const appLockSetGrace = (graceSecs: number): Promise<AppLockStatus> =>
  ipc(CMD.APP_LOCK_SET_GRACE, { graceSecs }, appLockStatusSchema);

export const appLockUnlock = (password: string): Promise<UnlockResult> =>
  ipc(CMD.APP_LOCK_UNLOCK, { password }, unlockResultSchema);

export const appLockUnlockHello = (): Promise<UnlockResult> =>
  ipc(CMD.APP_LOCK_UNLOCK_HELLO, undefined, unlockResultSchema);

export const appLockLockNow = (): Promise<AppLockStatus> =>
  ipc(CMD.APP_LOCK_LOCK, undefined, appLockStatusSchema);
