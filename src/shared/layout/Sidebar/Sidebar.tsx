import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Lock, Power } from 'lucide-react';
import { motion, useReducedMotion } from 'motion/react';
import { toast } from 'sonner';
import logo from '@/assets/logo.png';
import {
  APP_LOCK_KEY,
  appLockLockNow,
  appLockStatus,
  quitApp,
  type AppLockStatus,
} from '@/shared/tauri';
import { useAppDispatch, useAppSelector } from '@/shared/state/hooks';
import { setActiveTab } from '@/shared/state/uiSlice';
import { useModuleEnabled, useVisibleNav } from '@/shared/modules';
import { cn } from '@/shared/lib/cn';
import { isWindows } from '@/shared/lib/platform';
import { ServicesBadge } from './ServicesBadge';
import { groupNav } from './Sidebar.groups';

export const Sidebar = () => {
  const activeTab = useAppSelector((s) => s.ui.activeTab);
  const dispatch = useAppDispatch();
  const reduce = useReducedMotion();
  // Nav comes from the module registry — the only definition of which tabs exist.
  const navItems = useVisibleNav();
  const sections = groupNav(navItems);
  const homebrewOn = useModuleEnabled('homebrew');
  const qc = useQueryClient();
  // Shares the query key with the entry gate and Settings, so locking here
  // switches the app to the lock screen right away.
  const lockStatus = useQuery({
    queryKey: APP_LOCK_KEY,
    queryFn: appLockStatus,
    staleTime: 5_000,
    retry: false,
  });
  const lockApp = useMutation({
    mutationFn: () => appLockLockNow(),
    onSuccess: (status: AppLockStatus) => qc.setQueryData(APP_LOCK_KEY, status),
    onError: (error) =>
      toast.error(error instanceof Error ? error.message : 'Could not lock Nexus Console'),
  });
  const lockEnabled = lockStatus.data?.enabled ?? false;

  const quit = () => {
    // Cancelling the native confirmation resolves false — that is not an error.
    void quitApp().catch((error) => {
      toast.error(error instanceof Error ? error.message : 'Could not quit Nexus Console');
    });
  };

  return (
    // min-h-0 on the nav is what keeps every group reachable on a short window
    // without pushing the footer out of view. The footer is sibling to the
    // scroll area, never inside it.
    <aside className="flex h-full min-h-0 w-60 shrink-0 flex-col border-r border-border/80 bg-paper/75 p-4 backdrop-blur-2xl">
      {/* macOS only: the overlay titlebar's traffic lights sit in this corner, so
          the brand needs pt-8 to clear them. Windows puts the brand in the shared
          TitleBar instead — rendering it here too would duplicate the header. */}
      {!isWindows && (
        <div
          data-tauri-drag-region="deep"
          className="mb-4 flex shrink-0 items-center gap-3 px-1 pt-8"
        >
          <div className="h-10 w-10 shrink-0 overflow-hidden rounded-xl shadow-sm ring-1 ring-border/70">
            <img src={logo} alt="" draggable={false} className="h-full w-full object-cover" />
          </div>
          <div className="min-w-0">
            <p className="truncate text-sm font-semibold tracking-tight text-fg">Nexus Console</p>
            <p className="truncate text-[11px] tracking-wide text-fg-subtle uppercase">
              Windows workspace
            </p>
          </div>
        </div>
      )}

      <nav className="min-h-0 flex-1 overflow-y-auto pr-1">
        {sections.map((section, index) => (
          <div
            key={section.id}
            className={cn(
              section.id === 'settings'
                ? 'mt-4 border-t border-border/70 pt-3'
                : index > 0 && 'mt-5',
            )}
          >
            {section.label && (
              <p className="mb-1.5 px-3 text-[10px] font-semibold tracking-[0.09em] text-fg-subtle uppercase">
                {section.label}
              </p>
            )}
            <div className="space-y-0.5">
              {section.items.map(({ tab, label, icon: Icon }) => {
                const isActive = tab === activeTab;
                return (
                  <button
                    key={tab}
                    type="button"
                    onClick={() => dispatch(setActiveTab(tab))}
                    aria-current={isActive ? 'page' : undefined}
                    className={cn(
                      'group relative flex w-full items-center gap-2.5 rounded-lg px-3 py-1.5 text-[13px] font-medium transition-colors',
                      isActive ? 'text-accent' : 'text-fg-muted hover:bg-list/80 hover:text-fg',
                    )}
                  >
                    {/* Shared-layout pill glides between items on selection; the hairline
                        rail on its left edge is the signature accent cue. */}
                    {isActive && (
                      <motion.span
                        aria-hidden
                        layoutId="sidebar-active"
                        className="absolute inset-0 rounded-lg bg-linear-to-r from-accent-soft to-accent-2-soft ring-1 ring-accent/20"
                        transition={
                          reduce ? { duration: 0 } : { type: 'spring', stiffness: 500, damping: 40 }
                        }
                      />
                    )}
                    {isActive && (
                      <span
                        aria-hidden
                        className="absolute top-1/2 left-0 h-5 w-0.75 -translate-y-1/2 rounded-full bg-linear-to-b from-accent to-accent-2"
                      />
                    )}
                    <Icon className="relative z-10 h-4 w-4 shrink-0" />
                    <span className="relative z-10 flex-1 truncate text-left">{label}</span>
                    {tab === 'services' && homebrewOn && <ServicesBadge />}
                  </button>
                );
              })}
            </div>
          </div>
        ))}
      </nav>

      {/* The window's X hides Nexus in the tray; this is the one control that
          really exits. Pinned outside the scroll area so it is always reachable —
          Windows hides new tray icons in the overflow by default. */}
      <div className="mt-3 shrink-0 space-y-0.5 border-t border-border/70 pt-3">
        {lockEnabled && (
          <button
            type="button"
            onClick={() => lockApp.mutate()}
            disabled={lockApp.isPending}
            title="Lock Nexus Console"
            aria-label="Lock Nexus Console"
            className="group flex w-full items-center gap-2.5 rounded-lg px-3 py-2 text-[13px] font-medium text-fg-muted transition-colors hover:bg-accent-soft hover:text-accent focus:outline-none focus-visible:ring-2 focus-visible:ring-accent disabled:opacity-50"
          >
            <Lock className="h-4 w-4 shrink-0" aria-hidden />
            <span className="flex-1 text-left">Lock app</span>
          </button>
        )}
        <button
          type="button"
          onClick={quit}
          title="Quit Nexus Console completely (Ctrl+Shift+Q)"
          aria-label="Quit Nexus Console completely (Ctrl+Shift+Q)"
          className="group flex w-full items-center gap-2.5 rounded-lg px-3 py-2 text-[13px] font-medium text-fg-muted transition-colors hover:bg-danger-soft hover:text-danger focus:outline-none focus-visible:ring-2 focus-visible:ring-accent"
        >
          <Power className="h-4 w-4 shrink-0" aria-hidden />
          <span className="flex-1 text-left">Quit Nexus</span>
        </button>
      </div>
    </aside>
  );
};
