import { useEffect, useState, type ReactNode } from 'react';
import { Copy, Minus, Square, X } from 'lucide-react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import logo from '@/assets/logo.png';
import { cn } from '@/shared/lib/cn';

/** Runs a window command without leaving an unhandled rejection behind (the
 * webview can be mid-teardown when the close button is pressed). */
const run = (action: () => Promise<unknown>) => {
  try {
    void action().catch(() => {});
  } catch {
    // No Tauri window (or it is already gone) — nothing to control.
  }
};

const controlClass =
  'grid h-full w-11 place-items-center text-fg-muted transition-colors focus:outline-none focus-visible:ring-2 focus-visible:ring-accent focus-visible:ring-inset';

const WindowButton = ({
  label,
  onClick,
  danger,
  children,
}: {
  label: string;
  onClick: () => void;
  danger?: boolean;
  children: ReactNode;
}) => (
  <button
    type="button"
    aria-label={label}
    title={label}
    onClick={onClick}
    className={cn(
      controlClass,
      danger ? 'hover:bg-danger hover:text-paper' : 'hover:bg-list hover:text-fg',
    )}
  >
    {children}
  </button>
);

/** The Windows window chrome. Tauri removes the native frame on Windows, so
 * this single row carries the brand, the drag region and the three window
 * controls — no duplicated native header above the app.
 *
 * `data-tauri-drag-region="deep"` gives native drag, snap and double-click
 * maximise (Tauri sends a caption hit-test); buttons opt out because clickable
 * elements block dragging. macOS keeps its overlay titlebar and traffic lights,
 * so this component is not mounted there. */
export const TitleBar = () => {
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    const win = getCurrentWindow();
    let disposed = false;
    let unlisten: (() => void) | undefined;

    const sync = () => {
      void win
        .isMaximized()
        .then((value) => {
          if (!disposed) setMaximized(value);
        })
        .catch(() => {});
    };
    sync();
    void win
      .onResized(sync)
      .then((off) => {
        if (disposed) off();
        else unlisten = off;
      })
      .catch(() => {});

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  return (
    <header
      data-tauri-drag-region="deep"
      className="flex h-9 w-full shrink-0 items-center border-b border-border/80 bg-paper/80 pl-3 backdrop-blur-2xl select-none"
    >
      <div className="flex min-w-0 items-center gap-2.5">
        <img
          src={logo}
          alt=""
          draggable={false}
          className="h-5 w-5 shrink-0 rounded-md shadow-xs ring-1 ring-border/70"
        />
        <span className="truncate text-xs font-semibold tracking-tight text-fg">Nexus Console</span>
      </div>

      <div className="h-full min-w-0 flex-1" />

      <div className="flex h-full shrink-0 items-stretch" role="toolbar" aria-label="Window">
        <WindowButton label="Minimize" onClick={() => run(() => getCurrentWindow().minimize())}>
          <Minus className="h-3.5 w-3.5" aria-hidden />
        </WindowButton>
        <WindowButton
          label={maximized ? 'Restore' : 'Maximize'}
          onClick={() => run(() => getCurrentWindow().toggleMaximize())}
        >
          {maximized ? (
            <Copy className="h-3.5 w-3.5 -scale-x-100" aria-hidden />
          ) : (
            <Square className="h-3 w-3" aria-hidden />
          )}
        </WindowButton>
        <WindowButton label="Close" danger onClick={() => run(() => getCurrentWindow().close())}>
          <X className="h-4 w-4" aria-hidden />
        </WindowButton>
      </div>
    </header>
  );
};
