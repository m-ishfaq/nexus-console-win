import { Fingerprint, KeyRound, ShieldAlert, ShieldCheck } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/shared/ui/Button';
import { Dialog } from '@/shared/ui/Dialog';
import { SettingsRow, SettingsSection } from '@/features/settings/components/SettingsSection';
import {
  AppLockPasswordDialog,
  type AppLockDialogMode,
} from '@/features/settings/components/AppLockPasswordDialog';
import { Switch } from '@/shared/ui/Switch';
import { Spinner } from '@/shared/ui/Spinner';
import { IpcError, type HelloAvailability, type ProtectedAction } from '@/shared/tauri';
import {
  useAppLock,
  useChangeAppLock,
  useDisableAppLock,
  useEnableAppLock,
  useEnableAppLockHello,
  useHelloAvailability,
  useLockNow,
  useSetAppLockGrace,
  useSwitchAppLockToHello,
  useSwitchAppLockToPassword,
} from '../../api/useAppLock';

const GRACE_OPTIONS: { value: number; label: string }[] = [
  { value: 0, label: 'Every action' },
  { value: 60, label: '1 minute' },
  { value: 300, label: '5 minutes' },
  { value: 900, label: '15 minutes' },
  { value: 86_400, label: 'Until Nexus quits' },
];

const selectClass =
  'rounded-lg border border-border bg-paper px-2.5 py-1.5 text-sm text-fg outline-none focus-visible:ring-2 focus-visible:ring-accent';

const HELLO_PROBLEM: Record<Exclude<HelloAvailability, 'available'>, string> = {
  deviceNotPresent:
    'Windows Hello needs a PIN, fingerprint reader or supported camera. Set one up in Windows Settings.',
  notConfiguredForUser:
    'Windows Hello is not set up for this account. Add a PIN in Windows Settings, then try again.',
  disabledByPolicy: 'Windows Hello is disabled by policy on this PC.',
  deviceBusy: 'Windows Hello is busy. Close any other prompt and try again.',
  unsupported: 'Windows Hello is not available on this platform.',
};

type SectionDialog = AppLockDialogMode | 'choose';

/** Optional password / Windows Hello gate in front of the app-wide
 * dangerous-action list. The list itself is shipped from Rust (the guard
 * registry), so this panel cannot advertise something that is not actually
 * enforced. */
export const AppLockSection = () => {
  const status = useAppLock();
  const hello = useHelloAvailability();
  const enable = useEnableAppLock();
  const enableHello = useEnableAppLockHello();
  const change = useChangeAppLock();
  const disable = useDisableAppLock();
  const switchToHello = useSwitchAppLockToHello();
  const switchToPassword = useSwitchAppLockToPassword();
  const setGrace = useSetAppLockGrace();
  const lockNow = useLockNow();
  const [dialog, setDialog] = useState<SectionDialog | null>(null);

  const data = status.data;
  const enabled = data?.enabled ?? false;
  const method = data?.method ?? null;
  const pending =
    enable.isPending ||
    enableHello.isPending ||
    change.isPending ||
    disable.isPending ||
    switchToHello.isPending ||
    switchToPassword.isPending;

  const close = () => setDialog(null);
  const done = (message: string) => {
    close();
    toast.success(message);
  };
  const failed = (error: Error) => {
    // Dismissing the Windows Hello prompt is not an error worth a toast.
    if (error instanceof IpcError && error.kind === 'cancelled') return;
    toast.error(error.message);
  };

  const submit = (values: { current: string; next: string }) => {
    if (!dialog || dialog === 'choose') return;
    if (dialog === 'enable') {
      enable.mutate(values.next, {
        onSuccess: () => done('App lock is on'),
        onError: failed,
      });
    } else if (dialog === 'change') {
      change.mutate(values, {
        onSuccess: () => done('App lock password changed'),
        onError: failed,
      });
    } else if (dialog === 'disable') {
      disable.mutate(values.current, {
        onSuccess: () => done('App lock is off'),
        onError: failed,
      });
    } else if (dialog === 'switch-to-hello') {
      switchToHello.mutate(values.current, {
        onSuccess: () => done('Now unlocking with Windows Hello'),
        onError: failed,
      });
    } else if (dialog === 'switch-to-password') {
      switchToPassword.mutate(values.next, {
        onSuccess: () => done('Now unlocking with a password'),
        onError: failed,
      });
    }
  };

  const turnOff = () => {
    if (method === 'hello') {
      // The OS prompt itself is the confirmation, so no password field.
      disable.mutate(undefined, {
        onSuccess: () => toast.success('App lock is off'),
        onError: failed,
      });
    } else {
      setDialog('disable');
    }
  };

  const helloProblem = hello.data && hello.data !== 'available' ? HELLO_PROBLEM[hello.data] : null;

  const groups = new Map<string, ProtectedAction[]>();
  for (const action of data?.protected ?? []) {
    const list = groups.get(action.group) ?? [];
    list.push(action);
    groups.set(action.group, list);
  }

  return (
    <SettingsSection
      icon={enabled ? ShieldCheck : ShieldAlert}
      title="App lock"
      description="Ask for a password or use Windows Hello before destructive actions. Rust enforces the check, so a page cannot skip it."
    >
      {status.isPending ? (
        <div className="flex items-center gap-2 py-3 text-xs text-fg-muted">
          <Spinner /> Reading the lock state…
        </div>
      ) : status.isError ? (
        <p className="py-3 text-xs text-danger">{status.error.message}</p>
      ) : data ? (
        <div className="divide-y divide-border">
          {data.corrupted && (
            <p className="mb-2 rounded-lg bg-warn-soft px-3 py-2 text-xs text-warn">
              The lock file could not be read, so protection is currently off. Turn the lock
              on to replace it.
            </p>
          )}

          <SettingsRow
            label="Protect dangerous actions"
            description={
              enabled
                ? method === 'hello'
                  ? 'On — Windows Hello verifies you before the actions listed below.'
                  : 'On — Nexus asks for the password before the actions listed below.'
                : 'Off — every action runs without a password.'
            }
            control={
              <Switch
                ariaLabel="App lock"
                checked={enabled}
                onChange={(on) => {
                  if (on) setDialog('choose');
                  else turnOff();
                }}
              />
            }
          />

          {enabled && (
            <>
              <SettingsRow
                label="Unlock window"
                description="How long one unlock lasts. “Every action” asks again each time."
                control={
                  <select
                    className={selectClass}
                    value={String(data.graceSecs)}
                    onChange={(event) => {
                      setGrace.mutate(Number(event.target.value), {
                        onError: (error) => toast.error(error.message),
                      });
                    }}
                  >
                    {GRACE_OPTIONS.map((option) => (
                      <option key={option.value} value={option.value}>
                        {option.label}
                      </option>
                    ))}
                  </select>
                }
              />

              <SettingsRow
                label="Lock method"
                description={
                  method === 'hello'
                    ? 'Windows Hello — your PIN, fingerprint or face confirms it.'
                    : 'Password — chosen in Nexus and stored only as a hash.'
                }
                control={
                  method === 'hello' ? (
                    <Button
                      size="sm"
                      variant="secondary"
                      disabled={pending}
                      onClick={() => setDialog('switch-to-password')}
                    >
                      <KeyRound /> Use a password
                    </Button>
                  ) : (
                    <Button
                      size="sm"
                      variant="secondary"
                      disabled={pending || hello.data !== 'available'}
                      onClick={() => setDialog('switch-to-hello')}
                    >
                      <Fingerprint /> Use Windows Hello
                    </Button>
                  )
                }
              />

              {method === 'password' && (helloProblem || hello.isError) && (
                <p className="py-2 text-[11px] text-fg-subtle">
                  {helloProblem ?? hello.error?.message}
                </p>
              )}

              {method === 'password' && (
                <SettingsRow
                  label="Password"
                  description="Change the password, or lock the app immediately."
                  control={
                    <div className="flex gap-2">
                      <Button
                        size="sm"
                        variant="secondary"
                        onClick={() => setDialog('change')}
                        disabled={pending}
                      >
                        Change
                      </Button>
                      <Button
                        size="sm"
                        variant="secondary"
                        disabled={lockNow.isPending}
                        onClick={() =>
                          lockNow.mutate(undefined, {
                            onSuccess: () => toast.success('Locked'),
                            onError: (error) => toast.error(error.message),
                          })
                        }
                      >
                        Lock now
                      </Button>
                    </div>
                  }
                />
              )}

              {method === 'hello' && (
                <SettingsRow
                  label="Windows Hello"
                  description="Lock the app immediately; the next action asks the OS to verify you."
                  control={
                    <Button
                      size="sm"
                      variant="secondary"
                      disabled={lockNow.isPending}
                      onClick={() =>
                        lockNow.mutate(undefined, {
                          onSuccess: () => toast.success('Locked'),
                          onError: (error) => toast.error(error.message),
                        })
                      }
                    >
                      Lock now
                    </Button>
                  }
                />
              )}
            </>
          )}

          <details className="mt-2 rounded-lg border border-border/70 bg-list/40 px-3 py-2">
            <summary className="cursor-pointer text-xs font-medium text-fg-muted">
              What the lock protects ({data.protected.length})
            </summary>
            <div className="mt-2 grid gap-3 sm:grid-cols-2 xl:grid-cols-3">
              {[...groups].map(([group, actions]) => (
                <div key={group}>
                  <p className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
                    {group}
                  </p>
                  <ul className="mt-1 space-y-0.5">
                    {actions.map((action) => (
                      <li key={action.id} className="text-[11.5px] text-fg-muted">
                        {action.label}
                      </li>
                    ))}
                  </ul>
                </div>
              ))}
            </div>
            <p className="mt-3 border-t border-border/70 pt-2 text-[11px] text-fg-subtle">
              This is a convenience gate, not disk encryption. It keeps someone using an
              already-open window out of destructive actions; it does not scramble files or
              defend against access to your Windows account.
            </p>
          </details>
        </div>
      ) : null}

      {dialog === 'choose' && (
        <Dialog
          open
          onOpenChange={(open) => {
            if (!open) close();
          }}
          title="Choose how to unlock"
          description="Both methods gate the same dangerous actions. You can switch later in Settings."
        >
          <div className="space-y-2">
            <button
              type="button"
              className="flex w-full items-start gap-3 rounded-lg border border-border bg-paper px-3 py-2.5 text-left transition-colors hover:border-accent/60 disabled:opacity-50"
              disabled={pending}
              onClick={() => setDialog('enable')}
            >
              <KeyRound className="mt-0.5 size-4 shrink-0 text-accent" aria-hidden />
              <span className="space-y-0.5">
                <span className="block text-sm font-medium text-fg">Password</span>
                <span className="block text-[11px] text-fg-muted">
                  Choose a password and type it when an action is locked.
                </span>
              </span>
            </button>

            <button
              type="button"
              className="flex w-full items-start gap-3 rounded-lg border border-border bg-paper px-3 py-2.5 text-left transition-colors hover:border-accent/60 disabled:opacity-50"
              disabled={pending || hello.data !== 'available'}
              onClick={() =>
                enableHello.mutate(undefined, {
                  onSuccess: () => done('App lock is on — unlock with Windows Hello'),
                  onError: failed,
                })
              }
            >
              <Fingerprint className="mt-0.5 size-4 shrink-0 text-accent" aria-hidden />
              <span className="space-y-0.5">
                <span className="block text-sm font-medium text-fg">Windows Hello</span>
                <span className="block text-[11px] text-fg-muted">
                  Confirm with your PIN, fingerprint or face. Nothing extra to remember.
                </span>
              </span>
            </button>

            {helloProblem && <p className="text-[11px] text-fg-subtle">{helloProblem}</p>}
            {hello.isError && (
              <p className="text-[11px] text-danger">{hello.error.message}</p>
            )}

            <div className="flex justify-end pt-1">
              <Button type="button" variant="ghost" size="sm" onClick={close}>
                Cancel
              </Button>
            </div>
          </div>
        </Dialog>
      )}

      {dialog && dialog !== 'choose' && (
        <AppLockPasswordDialog
          mode={dialog}
          pending={pending}
          onCancel={close}
          onSubmit={submit}
        />
      )}
    </SettingsSection>
  );
};
