import { useCallback, useEffect, useRef, useState } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { Fingerprint, KeyRound, Lock } from 'lucide-react';
import logo from '@/assets/logo.png';
import {
  APP_LOCK_KEY,
  appLockUnlock,
  appLockUnlockHello,
  type AppLockStatus,
} from '@/shared/tauri';
import { Button } from '@/shared/ui/Button';
import { Spinner } from '@/shared/ui/Spinner';

interface AppLockScreenProps {
  status: AppLockStatus;
}

/** Full-screen gate shown while the app lock is on and locked. The sidebar and
 * every page are not rendered until the password / Windows Hello check passes,
 * so nothing behind the lock can be reached from the UI. */
export const AppLockScreen = ({ status }: AppLockScreenProps) => {
  const qc = useQueryClient();
  const method = status.method ?? 'password';
  const [password, setPassword] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [pending, setPending] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);
  const helloStarted = useRef(false);

  const applyStatus = useCallback(
    (next: AppLockStatus) => {
      qc.setQueryData(APP_LOCK_KEY, next);
    },
    [qc],
  );

  const submit = useCallback(async () => {
    if (!password || pending) return;
    setPending(true);
    setError(null);
    try {
      const result = await appLockUnlock(password);
      if (result.unlocked) {
        setPassword('');
        applyStatus(result.status);
      } else {
        setError(result.message ?? 'Wrong password.');
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Could not unlock.');
    } finally {
      setPending(false);
    }
  }, [applyStatus, password, pending]);

  const verifyHello = useCallback(async () => {
    if (pending) return;
    setPending(true);
    setError(null);
    try {
      const result = await appLockUnlockHello();
      if (result.unlocked) applyStatus(result.status);
      else setError(result.message ?? 'Windows Hello did not verify you.');
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Could not verify with Windows Hello.');
    } finally {
      setPending(false);
    }
  }, [applyStatus, pending]);

  // Ask the OS to verify once when the lock screen opens with Hello. The
  // button below is the retry path after a cancel or failure.
  useEffect(() => {
    if (method !== 'hello' || helloStarted.current) return;
    helloStarted.current = true;
    void verifyHello();
    // Only on first mount for this method; verifyHello changes with `pending`,
    // and re-running it would loop the prompt.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [method]);

  useEffect(() => {
    if (method === 'password') inputRef.current?.focus();
  }, [method]);

  return (
    <div className="flex h-full w-full flex-col items-center justify-center bg-canvas px-6 text-fg">
      <div className="w-full max-w-sm space-y-6">
        <header className="flex flex-col items-center gap-3 text-center">
          <div className="relative">
            <img
              src={logo}
              alt=""
              draggable={false}
              className="h-14 w-14 rounded-2xl shadow-sm ring-1 ring-border/70"
            />
            <span className="absolute -right-1.5 -bottom-1.5 flex size-6 items-center justify-center rounded-full bg-paper text-fg ring-1 ring-border">
              <Lock className="size-3.5" aria-hidden />
            </span>
          </div>
          <div className="space-y-1">
            <h1 className="text-lg font-semibold tracking-tight text-fg">
              Nexus Console is locked
            </h1>
            <p className="text-xs text-fg-muted">
              {method === 'hello'
                ? 'Verify with Windows Hello to enter the app.'
                : 'Enter your app lock password to enter the app.'}
            </p>
          </div>
        </header>

        {method === 'hello' ? (
          <div className="space-y-3">
            <div className="flex items-center gap-2 rounded-lg border border-border bg-list/40 px-3 py-2">
              <Fingerprint className="size-4 shrink-0 text-accent" aria-hidden />
              <p className="text-xs text-fg-muted">
                Windows checks your identity. Nexus never sees your PIN or biometrics.
              </p>
            </div>

            {error && (
              <p role="alert" className="text-center text-[11px] text-danger">
                {error}
              </p>
            )}

            <Button className="w-full" disabled={pending} onClick={() => void verifyHello()}>
              {pending ? <Spinner /> : <Fingerprint />}
              {pending ? 'Verifying…' : 'Verify with Windows Hello'}
            </Button>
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
              <div className="relative">
                <KeyRound
                  className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-fg-subtle"
                  aria-hidden
                />
                <input
                  ref={inputRef}
                  type="password"
                  className="w-full rounded-lg border border-border bg-paper py-2 pr-3 pl-9 text-sm text-fg outline-none focus-visible:ring-2 focus-visible:ring-accent"
                  value={password}
                  onChange={(event) => setPassword(event.target.value)}
                  autoComplete="current-password"
                  placeholder="Password"
                  disabled={pending}
                />
              </div>
            </label>

            {error && (
              <p role="alert" className="text-[11px] text-danger">
                {error}
              </p>
            )}

            <Button type="submit" className="w-full" disabled={!password || pending}>
              {pending ? <Spinner /> : <Lock />}
              {pending ? 'Unlocking…' : 'Unlock'}
            </Button>
          </form>
        )}
      </div>
    </div>
  );
};
