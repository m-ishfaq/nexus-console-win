/** The one place that knows how to ask the UI for the app-lock password.
 *
 * `invoke.ts` catches an `AppError::Locked` from Rust, calls `requestUnlock`,
 * and retries the command once if the user succeeds. The global `AppLockGate`
 * registers the handler; keeping it in a module (not React state) is what lets
 * the plain IPC helper participate without importing a component.
 *
 * Concurrent locked calls share one prompt: two dangerous actions refused at
 * the same moment should not stack two password dialogs.
 */
type UnlockHandler = (reason: string) => Promise<boolean>;

let handler: UnlockHandler | null = null;
let pending: Promise<boolean> | null = null;

export function setUnlockHandler(next: UnlockHandler | null): void {
  handler = next;
}

/** Resolve true only when the user actually unlocked. No handler means the
 * gate is not mounted (the welcome screen), so nothing can be retried. */
export function requestUnlock(reason: string): Promise<boolean> {
  if (!handler) return Promise.resolve(false);
  if (!pending) {
    pending = handler(reason).finally(() => {
      pending = null;
    }) as Promise<boolean>;
  }
  return pending;
}
