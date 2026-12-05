import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  appLockChange,
  appLockDisable,
  appLockEnable,
  appLockEnableHello,
  appLockHelloAvailability,
  appLockLockNow,
  appLockSetGrace,
  appLockStatus,
  appLockSwitchToHello,
  appLockSwitchToPassword,
  type AppLockStatus,
} from '@/shared/tauri';

export const appLockKey = ['app-lock'] as const;
export const helloAvailabilityKey = ['app-lock', 'hello-availability'] as const;

/** Current lock state + the exact protected-action list from Rust. */
export function useAppLock() {
  return useQuery({
    queryKey: appLockKey,
    queryFn: appLockStatus,
    staleTime: 5_000,
    retry: false,
  });
}

/** Whether Windows Hello can be used on this PC, so Settings can explain rather
 * than showing a dead button. The Rust side asks the OS, never fabricates. */
export function useHelloAvailability() {
  return useQuery({
    queryKey: helloAvailabilityKey,
    queryFn: appLockHelloAvailability,
    staleTime: 30_000,
    retry: false,
  });
}

function useLockMutation<TArg>(fn: (arg: TArg) => Promise<AppLockStatus>) {
  const qc = useQueryClient();
  return useMutation({
    // Settings reports these inline; skip the global error toast so a wrong
    // current password does not produce two notifications.
    meta: { silent: true },
    mutationFn: fn,
    onSuccess: (status) => {
      qc.setQueryData(appLockKey, status);
      // Enabling/switching can change what the Hello row should say.
      void qc.invalidateQueries({ queryKey: helloAvailabilityKey });
    },
  });
}

export const useEnableAppLock = () => useLockMutation<string>(appLockEnable);

export const useEnableAppLockHello = () =>
  useLockMutation<void>(() => appLockEnableHello());

export const useSwitchAppLockToHello = () =>
  useLockMutation<string>(appLockSwitchToHello);

export const useSwitchAppLockToPassword = () =>
  useLockMutation<string>(appLockSwitchToPassword);

export const useChangeAppLock = () =>
  useLockMutation<{ current: string; next: string }>(({ current, next }) =>
    appLockChange(current, next),
  );

export const useDisableAppLock = () =>
  useLockMutation<string | undefined>(appLockDisable);

export const useSetAppLockGrace = () => useLockMutation<number>(appLockSetGrace);

export const useLockNow = () => useLockMutation<void>(() => appLockLockNow());
