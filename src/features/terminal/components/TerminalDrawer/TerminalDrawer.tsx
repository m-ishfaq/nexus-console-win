import { useCallback, useRef, type PointerEvent as ReactPointerEvent } from 'react';
import { Maximize2, Minimize2, Minus, TerminalSquare, X } from 'lucide-react';
import { cn } from '@/shared/lib/cn';
import { useAppDispatch, useAppSelector } from '@/shared/state/hooks';
import {
  DEFAULT_PANEL_HEIGHT,
  MIN_PANEL_HEIGHT,
  setDrawerOpen,
  setPanelHeight,
  toggleMaximized,
} from '@/shared/state/terminalsSlice';
import { TerminalTabs } from '@/features/terminal/components/TerminalTabs';
import { XtermView } from '@/features/terminal/components/XtermView';

/** The docked terminal. Three sizes: compact, whatever height you dragged it to,
 * and maximized (which takes the whole work area). Hiding is CSS-only — an
 * unmounted XtermView would kill its PTY and the shell running in it. */
export const TerminalDrawer = () => {
  const dispatch = useAppDispatch();
  const sessions = useAppSelector((s) => s.terminals.sessions);
  const activeId = useAppSelector((s) => s.terminals.activeId);
  const drawerOpen = useAppSelector((s) => s.terminals.drawerOpen);
  const panelHeight = useAppSelector((s) => s.terminals.panelHeight);
  const maximized = useAppSelector((s) => s.terminals.maximized);
  const drag = useRef<{ startY: number; startHeight: number } | null>(null);

  const onPointerMove = useCallback(
    (event: PointerEvent) => {
      if (!drag.current) return;
      const delta = drag.current.startY - event.clientY;
      dispatch(setPanelHeight(drag.current.startHeight + delta));
    },
    [dispatch],
  );

  const endDrag = useCallback(() => {
    drag.current = null;
    window.removeEventListener('pointermove', onPointerMove);
    window.removeEventListener('pointerup', endDrag);
    document.body.style.cursor = '';
    document.body.style.userSelect = '';
  }, [onPointerMove]);

  const startDrag = (event: ReactPointerEvent) => {
    if (maximized) return;
    drag.current = { startY: event.clientY, startHeight: panelHeight };
    document.body.style.cursor = 'row-resize';
    document.body.style.userSelect = 'none';
    window.addEventListener('pointermove', onPointerMove);
    window.addEventListener('pointerup', endDrag);
  };

  // Unmount only when there are no sessions. "Hide" is CSS-only — unmounting
  // XtermViews would kill their PTYs (running shells silently destroyed).
  if (sessions.length === 0) return null;

  return (
    <div
      className={cn(
        'flex shrink-0 flex-col border-t border-border bg-paper',
        maximized && 'min-h-0 flex-1',
        !drawerOpen && 'hidden',
      )}
      style={maximized ? undefined : { height: panelHeight }}
    >
      <div
        onPointerDown={startDrag}
        role="presentation"
        title="Drag to resize"
        className={cn(
          'h-1.5 shrink-0',
          maximized ? 'cursor-default' : 'cursor-row-resize hover:bg-accent/40',
        )}
      />
      <div className="flex items-center justify-between gap-2 border-b border-border px-3 py-1.5">
        <div className="flex min-w-0 items-center gap-2">
          <TerminalSquare className="h-4 w-4 shrink-0 text-fg-muted" />
          <TerminalTabs />
        </div>
        <div className="flex shrink-0 items-center gap-1">
          <button
            type="button"
            aria-label="Compact terminal"
            title="Compact"
            onClick={() => dispatch(setPanelHeight(MIN_PANEL_HEIGHT))}
            className="rounded-md p-1 text-fg-muted hover:bg-list hover:text-fg"
          >
            <Minus className="h-4 w-4" />
          </button>
          <button
            type="button"
            aria-label="Default terminal size"
            title="Default height"
            onClick={() => dispatch(setPanelHeight(DEFAULT_PANEL_HEIGHT))}
            className="rounded-md px-1.5 py-0.5 text-[11px] text-fg-muted hover:bg-list hover:text-fg"
          >
            {panelHeight}px
          </button>
          <button
            type="button"
            aria-label={maximized ? 'Restore terminal' : 'Maximize terminal'}
            title={maximized ? 'Restore' : 'Maximize'}
            onClick={() => dispatch(toggleMaximized())}
            className="rounded-md p-1 text-fg-muted hover:bg-list hover:text-fg"
          >
            {maximized ? <Minimize2 className="h-4 w-4" /> : <Maximize2 className="h-4 w-4" />}
          </button>
          <button
            type="button"
            aria-label="Hide terminal"
            title="Hide (Ctrl+`)"
            onClick={() => dispatch(setDrawerOpen(false))}
            className="rounded-md p-1 text-fg-muted hover:bg-list hover:text-fg"
          >
            <X className="h-4 w-4" />
          </button>
        </div>
      </div>
      {/* All sessions stay mounted (PTYs persist) — inactive ones hidden via visibility. */}
      <div className="relative min-h-0 flex-1">
        {sessions.map((s) => (
          <div
            key={s.id}
            className="absolute inset-0 p-2"
            style={{ visibility: s.id === activeId ? 'visible' : 'hidden' }}
          >
            <XtermView session={s} active={s.id === activeId} visible={drawerOpen} />
          </div>
        ))}
      </div>
    </div>
  );
};
