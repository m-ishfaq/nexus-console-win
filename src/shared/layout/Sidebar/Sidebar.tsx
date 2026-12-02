import { Boxes } from 'lucide-react';
import { motion, useReducedMotion } from 'motion/react';
import { useAppDispatch, useAppSelector } from '@/shared/state/hooks';
import { setActiveTab } from '@/shared/state/uiSlice';
import { useModuleEnabled, useVisibleNav } from '@/shared/modules';
import { cn } from '@/shared/lib/cn';
import { ServicesBadge } from './ServicesBadge';

export const Sidebar = () => {
  const activeTab = useAppSelector((s) => s.ui.activeTab);
  const dispatch = useAppDispatch();
  const reduce = useReducedMotion();
  // Nav comes from the module registry — the only definition of which tabs exist.
  const navItems = useVisibleNav();
  const homebrewOn = useModuleEnabled('homebrew');

  return (
    // min-h-0 + overflow on the nav is what keeps every item reachable on a
    // short window; without it the list is simply clipped and unreachable.
    <aside className="flex h-full min-h-0 w-60 shrink-0 flex-col gap-6 border-r border-border/80 bg-paper/75 p-4 backdrop-blur-2xl">
      {/* pt-8 clears the inset traffic lights (overlay titlebar); drag-region
          "deep" makes the logo/title draggable too — interactive children still
          work normally, only this element's own background + non-interactive
          children become drag handles. */}
      <div data-tauri-drag-region="deep" className="flex shrink-0 items-center gap-3 px-2 pt-8">
        <div className="relative flex h-10 w-10 items-center justify-center overflow-hidden rounded-xl bg-linear-to-br from-accent to-accent-2 text-white shadow-glow">
          <span aria-hidden className="absolute inset-x-0 top-0 h-px bg-white/50" />
          <Boxes className="h-5 w-5" />
        </div>
        <div className="min-w-0">
          <p className="truncate text-sm font-semibold tracking-tight text-fg">Nexus Console</p>
          <p className="truncate text-[11px] tracking-wide text-fg-subtle uppercase">
            Windows workspace
          </p>
        </div>
      </div>

      <nav className="flex min-h-0 flex-1 flex-col gap-1 overflow-y-auto pr-1 pb-2">
        {navItems.map(({ tab, label, icon: Icon }) => {
          const isActive = tab === activeTab;
          return (
            <button
              key={tab}
              type="button"
              onClick={() => dispatch(setActiveTab(tab))}
              aria-current={isActive ? 'page' : undefined}
              className={cn(
                'group relative flex items-center gap-3 rounded-lg px-3 py-2 text-sm font-medium transition-colors',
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
                  className="absolute top-1/2 -left-4 h-5 w-[3px] -translate-y-1/2 rounded-r-full bg-linear-to-b from-accent to-accent-2"
                />
              )}
              <Icon className="relative z-10 h-4 w-4" />
              <span className="relative z-10 flex-1 text-left">{label}</span>
              {tab === 'services' && homebrewOn && <ServicesBadge />}
            </button>
          );
        })}
      </nav>
    </aside>
  );
};
