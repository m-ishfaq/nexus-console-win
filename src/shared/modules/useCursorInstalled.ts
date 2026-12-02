import { useQuery } from '@tanstack/react-query';
import { z } from 'zod';
import { ipc } from '@/shared/tauri';
import { CMD } from '@/shared/tauri/commands';

/** Whether Cursor is on this machine. The Cursor module hides entirely when it doesn't.
 * Checked once per app run — installing Cursor mid-session needs a relaunch. */
export function useCursorInstalled(): boolean {
  const { data } = useQuery({
    queryKey: ['cursor', 'installed'],
    queryFn: () => ipc(CMD.CURSOR_INSTALLED, undefined, z.boolean()),
    staleTime: Infinity,
  });
  return data === true;
}
