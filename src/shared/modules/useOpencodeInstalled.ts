import { useQuery } from '@tanstack/react-query';
import { z } from 'zod';
import { ipc } from '@/shared/tauri';
import { CMD } from '@/shared/tauri/commands';

/** Whether OpenCode is on this machine. The OpenCode module hides entirely when it doesn't.
 * Checked once per app run — installing OpenCode mid-session needs a relaunch. */
export function useOpencodeInstalled(): boolean {
  const { data } = useQuery({
    queryKey: ['opencode', 'installed'],
    queryFn: () => ipc(CMD.OPENCODE_INSTALLED, undefined, z.boolean()),
    staleTime: Infinity,
  });
  return data === true;
}
