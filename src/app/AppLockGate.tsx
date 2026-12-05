import { useCallback, useEffect, useRef, useState } from 'react';
import { Fingerprint, Lock } from 'lucide-react';
import {
  appLockStatus,
  appLockUnlock,
  appLockUnlockHello,
  setUnlockHandler,
  type LockMethod,
} from '@/shared/tauri';
import { Button } from '@/shared/ui/Button';
import { Dialog } from '@/shared/ui/Dialog';
import { Spinner } from '@/shared/ui/Spinner';

/** The one global unlock prompt for the app lock.
 *
 * It registers itself with the IPC layer (see `shared/tauri/unlock.ts`), so a
 * dangerous command refused with `AppError::Locked` opens this dialog, waits
 * for the password (or a Windows Hello verification) and lets `invoke.ts` retry
 * the command once. No page needs to know the lock exists.
 */
export const AppLockGate = () => {
  const [reason, setReason] = useState<string | null>(null);
  const [method, setMethod] = useState<LockMethod | null>(null);
  const [password, setPassword] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [pending, setPending] = useState(false);
  const resolver = useRef<((ok: boolean) => void) | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const busyRef = useRef(false);
  const promptId = useRef(0);

  // Focus the field when the prompt opens. A ref instead of `autoFocus` keeps
  // the a11y lint quiet without changing behaviour.
  useEffect(() => {
    if (reason !== null && method === 'password') inputRef.current?.focus();
  }, [reason, method]);

  const finish = useCallback((ok: boolean) => {
    resolver.current?.(ok);
    resolver.current = null;
    setReason(null);
    setMethod(null);
    setPassword('');
    setError(null);
  }, []);

  const runHello = useCallback(async () => {
    if (busyRef.current) return;
    const id = promptId.current;
    busyRef.current = true;
    setPending(true);
    setError(null);
    try {
      const result = await appLockUnlockHello();
      if (promptId.current !== id) return;
      if (result.unlocked) finish(true);
      else setError(result.message ?? 'Windows Hello did not verify you.');
    } catch (e) {
      if (promptId.current !== id) return;
      setError(e instanceof Error ? e.message : 'Could not verify with Windows Hello.');
    } finally {
      if (promptId.current === id) {
        busyRef.current = false;
        setPending(false);
      }
    }
  }, [finish]);

  useEffect(() => {
    setUnlockHandler((why) => {
      // A second request while one is open is deduped upstream; this is only a
      // safety net so the old promise can never hang.
      resolver.current?.(false);
      promptId.current += 1;
      busyRef.current = false;
      return new Promise<boolean>((resolve) => {
        resolver.current = resolve;
        setReason(why);
        setMethod(null);
        setPassword('');
        setError(null);
        setPending(false);
      });
    });
    return () => setUnlockHandler(null);
  }, []);

  // The prompt has to know which method protects this lock before rendering.
  // For Hello, start the OS verification automatically; the button below is a
  // retry path after a cancel/failure, never a second uncontrolled prompt.
  useEffect(() => {
    if (reason === null) return;
    let cancelled = false;
    const id = promptId.current;
    void appLockStatus()
      .then((status) => {
        if (cancelled || promptId.current !== id) return;
        const next = status.method ?? 'password';
        setMethod(next);
        if (next === 'hello') void runHello();
      })
      .catch((e) => {
        if (cancelled || promptId.current !== id) return;
        setMethod('password');
        setError(e instanceof Error ? e.message : 'Could not read the lock state.');
      });
    return () => {
      cancelled = true;
    };
  }, [reason, runHello]);

  const submit = async () => {
    if (!password || pending) return;
    const id = promptId.current;
    setPending(true);
    setError(null);
    try {
      const result = await appLockUnlock(password);
      if (promptId.current !== id) return;
      if (result.unlocked) finish(true);
      else setError(result.message ?? 'Wrong password.');
    } catch (e) {
      if (promptId.current !== id) return;
      setError(e instanceof Error ? e.message : 'Could not unlock.');
    } finally {
      if (promptId.current === id) setPending(false);
    }
  };

  const loading = reason !== null && method === null;

  return (
    <Dialog
      open={reason !== null}
      onOpenChange={(open) => {
        if (!open) finish(false);
      }}
      title="Unlock Nexus"
      description={reason ?? 'The app lock protects destructive actions.'}
    >
      {loading ? (
        <div className="flex items-center gap-2 py-3 text-xs text-fg-muted">
          <Spinner /> Reading the lock state…
        </div>
      ) : method === 'hello' ? (
        <div className="space-y-3">
          <div className="flex items-center gap-2 rounded-lg border border-border bg-list/40 px-3 py-2">
            <Fingerprint className="size-4 text-accent" aria-hidden />
            <p className="text-xs text-fg-muted">
              This lock is verified by Windows Hello (PIN, fingerprint or face).
            </p>
          </div>

          {error && <p className="text-[11px] text-danger">{error}</p>}

          <p className="text-[11px] text-fg-subtle">
            Windows checks your identity; Nexus never sees your PIN or biometrics. Cancelling leaves
            the action undone.
          </p>

          <div className="flex items-center justify-end gap-2">
            <Button type="button" variant="ghost" size="sm" onClick={() => finish(false)}>
              Cancel
            </Button>
            <Button type="button" size="sm" disabled={pending} onClick={() => void runHello()}>
              {pending ? <Spinner /> : <Fingerprint />}
              {pending ? 'Verifying…' : 'Verify with Windows Hello'}
            </Button>
          </div>
        </div>
      ) : (
        <form
          className="space-y-3"
          onSubmit={(event) => {
            event.preventDefault();
            void submit();
          }}
        >
          <label className="block space-y-1">
            <span className="text-xs font-medium text-fg-muted">App lock password</span>
            <input
              ref={inputRef}
              className="w-full rounded-lg border border-border bg-paper px-2.5 py-1.5 text-sm text-fg outline-none focus-visible:ring-2 focus-visible:ring-accent"
              type="password"
              autoComplete="current-password"
              value={password}
              onChange={(event) => setPassword(event.target.value)}
            />
          </label>

          {error && <p className="text-[11px] text-danger">{error}</p>}

          <p className="text-[11px] text-fg-subtle">
            Checked in Rust, on this machine. Cancelling the prompt leaves the action undone.
          </p>

          <div className="flex items-center justify-end gap-2">
            <Button type="button" variant="ghost" size="sm" onClick={() => finish(false)}>
              Cancel
            </Button>
            <Button type="submit" size="sm" disabled={!password || pending}>
              {pending ? <Spinner /> : <Lock />}
              {pending ? 'Unlocking…' : 'Unlock'}
            </Button>
          </div>
        </form>
      )}
    </Dialog>
  );
};
