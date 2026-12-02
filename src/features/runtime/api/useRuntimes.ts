import { useQuery } from '@tanstack/react-query';
import { ipc, CMD } from '@/shared/tauri';
import { runtimesSchema } from './runtime.schema';

/** Installed runtimes. Detection spawns a process per tool, so the result is
 * cached firmly — versions only change when the user installs something. */
export function useRuntimes() {
  return useQuery({
    queryKey: ['runtime', 'list'],
    queryFn: () => ipc(CMD.RUNTIME_LIST, undefined, runtimesSchema),
    staleTime: 10 * 60_000,
    retry: false,
  });
}
