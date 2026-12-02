import { keepPreviousData, useQuery } from '@tanstack/react-query';
import { ipc, CMD } from '@/shared/tauri';
import { useAppSelector } from '@/shared/state/hooks';
import { useEffectivePollMs } from '@/shared/brew';
import { portsSchema } from './ports.schema';

/** Listening ports (or all connections). Only runs while the Ports tab is
 * active — or when another page (the Dashboard) asks for it explicitly — so a
 * page nobody is looking at never runs the PowerShell query. Keeps the previous
 * list on screen across the `listeningOnly` toggle — it's a different queryKey,
 * so without this the table would flash to a skeleton. */
export function usePorts(listeningOnly: boolean, enabled?: boolean) {
  const isPortsTab = useAppSelector((s) => s.ui.activeTab === 'ports');
  const active = enabled ?? isPortsTab;
  const pollMs = useEffectivePollMs();
  return useQuery({
    queryKey: ['ports', listeningOnly],
    queryFn: () => ipc(CMD.LIST_PORTS, { listeningOnly }, portsSchema),
    enabled: active,
    refetchInterval: active ? pollMs : false,
    refetchIntervalInBackground: false,
    refetchOnWindowFocus: true,
    placeholderData: keepPreviousData,
  });
}
