import { useEffect, useRef } from 'react';
import { toast } from 'sonner';
import { useVisibleTabs } from '@/shared/modules';
import { useAppDispatch, useAppSelector } from '@/shared/state/hooks';
import { setActiveTab } from '@/shared/state/uiSlice';
import { setDrawerOpen, toggleMaximized } from '@/shared/state/terminalsSlice';
import { quitApp } from '@/shared/tauri';

/** Global shortcuts: Cmd/Ctrl+1..N switch tabs in sidebar order, Cmd/Ctrl+,
 * opens Settings (the standard "Preferences" shortcut), Cmd/Ctrl+F focuses the
 * active tab's search/filter input, if it has one (marked
 * `data-nx-page-search`; Sessions/Settings have none, so it is a no-op there).
 *
 * Both modifiers are accepted because the app ships on Windows (Ctrl) and keeps
 * the upstream macOS behaviour (Cmd). Shortcuts are skipped while a text field
 * or terminal has focus, so Ctrl+1 in a shell is not stolen.
 *
 * The numbers are derived from the VISIBLE tabs, so a disabled module never
 * leaves a dead key and the run is always contiguous. */
export function useKeyboardShortcuts(): void {
  const dispatch = useAppDispatch();
  const visibleTabs = useVisibleTabs();
  // Read through a ref so the listener is registered once, not re-subscribed on
  // every render (the hook returns a fresh array each time).
  const tabsRef = useRef(visibleTabs);
  tabsRef.current = visibleTabs;
  // Both read through the ref so the listener stays subscribed exactly once.
  const drawerOpen = useAppSelector((s) => s.terminals.drawerOpen);
  const terminalCount = useAppSelector((s) => s.terminals.sessions.length);
  const terminalRef = useRef({ drawerOpen, hasSessions: terminalCount > 0 });
  terminalRef.current = { drawerOpen, hasSessions: terminalCount > 0 };

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      // Ctrl+Shift+Q quits for real; the window's X only hides Nexus to the
      // tray. Not plain Ctrl+Q — inside a shell that is XON/XOFF.
      if (e.ctrlKey && e.shiftKey && !e.metaKey && !e.altKey && e.key.toLowerCase() === 'q') {
        e.preventDefault();
        void quitApp().catch((error) => {
          toast.error(error instanceof Error ? error.message : 'Could not quit Nexus Console');
        });
        return;
      }
      // Windows parity: Ctrl+` toggles the terminal, Ctrl+Shift+` maximizes it.
      // Skipped while typing, so a shell or Notepad never loses a keystroke.
      const target = e.target as HTMLElement | null;
      const typing =
        !!target && (/^(INPUT|TEXTAREA|SELECT)$/.test(target.tagName) || target.isContentEditable);
      if (e.ctrlKey && !e.metaKey && !e.altKey && e.key === '`') {
        if (typing) return;
        e.preventDefault();
        const terminal = terminalRef.current;
        if (!terminal.hasSessions) return;
        if (e.shiftKey) dispatch(toggleMaximized());
        else dispatch(setDrawerOpen(!terminal.drawerOpen));
        return;
      }
      // Ctrl on Windows, Cmd on macOS. Alt combos belong to the OS/other apps.
      if ((!e.ctrlKey && !e.metaKey) || e.altKey || typing) return;

      const tabs = tabsRef.current;
      const nth = Number(e.key);
      if (Number.isInteger(nth) && nth >= 1 && nth <= tabs.length) {
        e.preventDefault();
        dispatch(setActiveTab(tabs[nth - 1]));
        return;
      }
      if (e.key === ',') {
        e.preventDefault();
        dispatch(setActiveTab('settings'));
        return;
      }
      if (e.key.toLowerCase() === 'f') {
        const input = document.querySelector<HTMLInputElement>('[data-nx-page-search]');
        if (!input) return;
        e.preventDefault();
        input.focus();
        input.select();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [dispatch]);
}
