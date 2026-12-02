import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { CMD, ipc, ipcVoid } from '@/shared/tauri';
import { wslStatusSchema } from './wsl.schema';

/** Distros + WSL version. Cheap (two short-lived wsl.exe calls), refreshed on
 * demand and after any mutation rather than on a timer. */
export function useWslStatus() {
  return useQuery({
    queryKey: ['wsl', 'status'],
    queryFn: () => ipc(CMD.WSL_STATUS, undefined, wslStatusSchema),
    staleTime: 5_000,
    retry: false,
  });
}

export function useWslStart() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (name: string) => ipcVoid(CMD.WSL_START_DISTRO, { name }),
    onSettled: () => client.invalidateQueries({ queryKey: ['wsl', 'status'] }),
  });
}

export function useWslTerminate() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (name: string) => ipcVoid(CMD.WSL_TERMINATE_DISTRO, { name }),
    onSettled: () => client.invalidateQueries({ queryKey: ['wsl', 'status'] }),
  });
}

export function useWslShutdown() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: () => ipcVoid(CMD.WSL_SHUTDOWN),
    onSettled: () => client.invalidateQueries({ queryKey: ['wsl', 'status'] }),
  });
}
