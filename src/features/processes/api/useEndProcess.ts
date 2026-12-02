import { useMutation, useQueryClient } from '@tanstack/react-query';
import { ipcVoid, CMD } from '@/shared/tauri';

/** End a process tree. The destructive confirmation is a native Rust dialog —
 * cancelling it rejects with `cancelled`, so nothing is killed. */
export function useEndProcess() {
  const qc = useQueryClient();
  return useMutation({
    meta: { label: 'Ending' },
    mutationFn: ({ pid, name }: { pid: number; name: string }) =>
      ipcVoid(CMD.END_PROCESS, { pid, name }),
    onSettled: () => qc.invalidateQueries({ queryKey: ['processes'] }),
  });
}
