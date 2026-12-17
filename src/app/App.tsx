import { lazy, Suspense } from 'react';
import { useAppLock } from '@/features/settings/api/useAppLock';
import { AppShell } from '@/shared/layout/AppShell';
import { WindowChrome } from '@/shared/layout/WindowChrome';
import { useModuleEnabled } from '@/shared/modules';
import { useAppSelector } from '@/shared/state/hooks';
import { Button } from '@/shared/ui/Button';
import { Spinner } from '@/shared/ui/Spinner';
import { AppLockGate } from './AppLockGate';
import { AppLockScreen } from './AppLockScreen';
import { Bootstrap } from './Bootstrap';
import { HomebrewBackground } from './HomebrewBackground';
import { MainView } from './MainView';
import { useKeyboardShortcuts } from './useKeyboardShortcuts';

// xterm (+addon+css) loads only when a terminal session actually exists.
const TerminalDrawer = lazy(() =>
  import('@/features/terminal/components/TerminalDrawer').then((m) => ({
    default: m.TerminalDrawer,
  })),
);

// The gate lives OUTSIDE the lazy component — React.lazy fetches the chunk on
// first render even if the component itself returns null.
const TerminalDrawerGate = () => {
  const hasSessions = useAppSelector((s) => s.terminals.sessions.length > 0);
  if (!hasSessions) return null;
  return (
    <Suspense fallback={null}>
      <TerminalDrawer />
    </Suspense>
  );
};

/** Entry gate: while the app lock is on and locked, the shell and every page
 * stay unmounted behind the full-screen lock prompt. */
const AppEntry = () => {
  const lock = useAppLock();

  // Wait for the lock state before rendering the app — otherwise a locked
  // launch would flash the whole UI before the lock screen replaced it.
  if (lock.isPending) {
    return (
      <div className="flex h-full items-center justify-center">
        <Spinner />
      </div>
    );
  }

  if (lock.isError) {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-3 px-6 text-center">
        <p className="text-sm text-fg">Could not read the app lock state.</p>
        <p className="text-xs text-fg-muted">{lock.error.message}</p>
        <Button size="sm" variant="secondary" onClick={() => void lock.refetch()}>
          Try again
        </Button>
      </div>
    );
  }

  if (lock.data.entryLocked) return <AppLockScreen status={lock.data} />;

  return (
    <>
      <AppShell footer={<TerminalDrawerGate />}>
        <MainView />
      </AppShell>
      <AppLockGate />
    </>
  );
};

export const App = () => {
  useKeyboardShortcuts();
  // Gated by MOUNT, not by a flag inside the hooks: unmounting is what actually
  // stops the 4s Homebrew poll for someone who doesn't use the module.
  const homebrewOn = useModuleEnabled('homebrew');

  return (
    <WindowChrome>
      <Bootstrap>
        {homebrewOn && <HomebrewBackground />}
        <AppEntry />
      </Bootstrap>
    </WindowChrome>
  );
};
