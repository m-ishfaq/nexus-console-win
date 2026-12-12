import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { CMD, ipc } from '@/shared/tauri';
import { tempCleanReportSchema, tempScanSchema } from './temp.schema';

const tempKey = ['temp-scan'] as const;

/** Read-only temp-folder scan. Nothing polls: a temp folder changes when a
 * person acts, not every few seconds. */
export function useTempScan() {
  return useQuery({
    queryKey: tempKey,
    queryFn: () => ipc(CMD.TEMP_SCAN, undefined, tempScanSchema),
    staleTime: 60_000,
    retry: false,
  });
}

/** Rust re-discovers the selected ids and raises its own native confirm. */
export function useTempClean() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (vars: { ids: string[]; minAgeSecs: number }) =>
      ipc(CMD.TEMP_CLEAN, vars, tempCleanReportSchema),
    onSettled: () => client.invalidateQueries({ queryKey: tempKey }),
  });
}
