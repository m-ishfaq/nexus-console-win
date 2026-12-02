import { keepPreviousData, useQuery } from '@tanstack/react-query';
import { ipc, CMD } from '@/shared/tauri';
import { useAppSelector } from '@/shared/state/hooks';
import { useEffectivePollMs } from '@/shared/brew';
import { processesSchema } from './processes.schema';

/** Live process list. Only polls while the Processes tab is open; Rust samples
 * CPU over 300 ms per call, so never poll faster than 2 s. */
export function useProcesses() {
  const isProcessesTab = useAppSelector((s) => s.ui.activeTab === 'processes');
  const pollMs = useEffectivePollMs();
  return useQuery({
    queryKey: ['processes'],
    queryFn: () => ipc(CMD.LIST_PROCESSES, undefined, processesSchema),
    enabled: isProcessesTab,
    refetchInterval: isProcessesTab ? Math.max(pollMs, 2_000) : false,
    refetchIntervalInBackground: false,
    refetchOnWindowFocus: true,
    placeholderData: keepPreviousData,
  });
}
