import { useEffect, useRef, useState } from 'react';
import { Fingerprint, KeyRound, Lock, ShieldCheck, ShieldOff } from 'lucide-react';
import { Button } from '@/shared/ui/Button';
import { Dialog } from '@/shared/ui/Dialog';
import { Spinner } from '@/shared/ui/Spinner';

export type AppLockDialogMode =
  | 'enable'
  | 'change'
  | 'disable'
  | 'switch-to-hello'
  | 'switch-to-password';

export interface AppLockDialogValues {
  current: string;
  next: string;
}

const field =
  'w-full rounded-lg border border-border bg-paper px-2.5 py-1.5 text-sm text-fg outline-none focus-visible:ring-2 focus-visible:ring-accent';
const label = 'text-xs font-medium text-fg-muted';

const copy: Record<
  AppLockDialogMode,
  { title: string; description: string; action: string }
> = {
  enable: {
    title: 'Turn on the app lock',
    description:
      'Choose a password. Nexus will ask for it before destructive actions such as uninstalling software, killing processes, editing PATH or hosts, deleting vault entries and running destructive SQL.',
    action: 'Turn on',
  },
  change: {
    title: 'Change the app lock password',
    description: 'Enter the current password, then choose a new one.',
    action: 'Change password',
  },
  disable: {
    title: 'Turn off the app lock',
    description:
      'Enter the current password. Destructive actions will run without asking for a password again.',
    action: 'Turn off',
  },
  'switch-to-hello': {
    title: 'Use Windows Hello instead',
    description:
      'Enter your current password. Nexus will then ask Windows Hello to confirm the switch, so the lock never ends up in a state you cannot open.',
    action: 'Switch to Windows Hello',
  },
  'switch-to-password': {
    title: 'Use a password instead',
    description:
      'Choose a new password. Windows Hello will ask you to confirm the switch first.',
    action: 'Switch to password',
  },
};

/** Password prompt for the Settings panel. The unlock prompt for a refused
 * dangerous action is the separate global `AppLockGate`. */
export const AppLockPasswordDialog = ({
  mode,
  pending,
  onCancel,
  onSubmit,
}: {
  mode: AppLockDialogMode;
  pending: boolean;
  onCancel: () => void;
  onSubmit: (values: AppLockDialogValues) => void;
}) => {
  const [current, setCurrent] = useState('');
  const [next, setNext] = useState('');
  const [confirm, setConfirm] = useState('');
  // Focus the first field the user needs. A ref (not `autoFocus`) keeps the
  // a11y lint happy; the dialog mounts per open, so once is enough.
  const firstRef = useRef<HTMLInputElement>(null);
  useEffect(() => {
    firstRef.current?.focus();
  }, []);

  const needsCurrent =
    mode === 'change' || mode === 'disable' || mode === 'switch-to-hello';
  const needsNew =
    mode === 'enable' || mode === 'change' || mode === 'switch-to-password';
  const longEnough = next.length >= 8;
  const matches = !needsNew || next === confirm;
  const canSubmit =
    !pending &&
    (!needsNew || (longEnough && matches)) &&
    (!needsCurrent || current.length > 0);

  const text = copy[mode];
  const Icon =
    mode === 'disable'
      ? ShieldOff
      : mode === 'switch-to-hello'
        ? Fingerprint
        : mode === 'switch-to-password'
          ? KeyRound
          : mode === 'enable'
            ? Lock
            : ShieldCheck;

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onCancel();
      }}
      title={text.title}
      description={text.description}
    >
      <form
        className="space-y-3"
        onSubmit={(event) => {
          event.preventDefault();
          if (canSubmit) onSubmit({ current, next });
        }}
      >
        {needsCurrent && (
          <label className="block space-y-1">
            <span className={label}>Current password</span>
            <input
              ref={firstRef}
              className={field}
              type="password"
              value={current}
              onChange={(event) => setCurrent(event.target.value)}
              autoComplete="current-password"
            />
          </label>
        )}

        {needsNew && (
          <>
            <label className="block space-y-1">
              <span className={label}>
                {mode === 'change' || mode === 'switch-to-password'
                  ? 'New password'
                  : 'Password'}
              </span>
              <input
                ref={needsCurrent ? undefined : firstRef}
                className={field}
                type="password"
                value={next}
                onChange={(event) => setNext(event.target.value)}
                autoComplete="new-password"
                placeholder="At least 8 characters"
              />
            </label>

            <label className="block space-y-1">
              <span className={label}>Repeat the password</span>
              <input
                className={field}
                type="password"
                value={confirm}
                onChange={(event) => setConfirm(event.target.value)}
                autoComplete="new-password"
              />
              {confirm.length > 0 && !matches && (
                <span className="text-[11px] text-danger">The two passwords differ.</span>
              )}
            </label>
          </>
        )}

        <p className="text-[11px] text-fg-subtle">
          This is a convenience gate, not disk encryption: files on this machine are not
          scrambled, and someone with access to your Windows account can remove the lock file.
        </p>

        {mode === 'switch-to-hello' && (
          <p className="text-[11px] text-fg-subtle">
            After the switch, no password is stored by Nexus; Windows Hello verifies you
            instead.
          </p>
        )}

        <div className="mt-4 flex items-center justify-end gap-2">
          <Button type="button" variant="ghost" size="sm" onClick={onCancel}>
            Cancel
          </Button>
          <Button
            type="submit"
            size="sm"
            variant={mode === 'disable' ? 'dangerOutline' : 'primary'}
            disabled={!canSubmit}
          >
            {pending ? <Spinner /> : <Icon />}
            {pending ? 'Saving…' : text.action}
          </Button>
        </div>
      </form>
    </Dialog>
  );
};
