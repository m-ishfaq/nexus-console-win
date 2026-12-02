import { useQuery } from '@tanstack/react-query';
import { z } from 'zod';
import { ipc } from '@/shared/tauri';
import { CMD } from '@/shared/tauri/commands';

/** Whether Qoder is on this machine. The Qoder module hides entirely when it doesn't.
 * Checked once per app run — installing Qoder mid-session needs a relaunch. */
export function useQoderInstalled(): boolean {
  const { data } = useQuery({
    queryKey: ['qoder', 'installed'],
    queryFn: () => ipc(CMD.QODER_INSTALLED, undefined, z.boolean()),
    staleTime: Infinity,
  });
  return data === true;
}
