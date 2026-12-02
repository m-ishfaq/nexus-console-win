import { useQuery } from '@tanstack/react-query';
import { z } from 'zod';
import { ipc } from '@/shared/tauri';
import { CMD } from '@/shared/tauri/commands';

/** Whether Freebuff is on this machine. The Freebuff module hides entirely when it doesn't.
 * Checked once per app run — installing Freebuff mid-session needs a relaunch. */
export function useFreebuffInstalled(): boolean {
  const { data } = useQuery({
    queryKey: ['freebuff', 'installed'],
    queryFn: () => ipc(CMD.FREEBUFF_INSTALLED, undefined, z.boolean()),
    staleTime: Infinity,
  });
  return data === true;
}
