import type { PropsWithChildren } from 'react';
import { TitleBar } from '@/shared/layout/TitleBar';
import { isWindows } from '@/shared/lib/platform';

/** The window frame every screen shares, including the splash and first-run
 * picker. On Windows the native frame is removed in Rust and this row replaces
 * it; on macOS nothing is added because the overlay titlebar/traffic lights are
 * still native. */
export const WindowChrome = ({ children }: PropsWithChildren) => (
  <div className="flex h-screen w-screen flex-col overflow-hidden bg-transparent text-fg">
    {isWindows && <TitleBar />}
    <div className="relative min-h-0 flex-1">{children}</div>
  </div>
);
