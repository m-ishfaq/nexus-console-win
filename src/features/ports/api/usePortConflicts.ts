import { useQuery } from '@tanstack/react-query';
import { ipc, CMD } from '@/shared/tauri';
import { useAppSelector } from '@/shared/state/hooks';
import { portConflictsSchema } from './ports.schema';

/** For each port, the foreign listener squatting on it (if any). One IPC call
 * covers every port; `ownPids` are the supervised runs the app started itself.
 * Only polls while a tab that renders conflicts is visible. */
export function usePortConflicts(ports: number[], ownPids: number[] = []) {
  const isVisible = useAppSelector(
    (s) =>
      s.ui.activeTab === 'ports' || s.ui.activeTab === 'dashboard' || s.ui.activeTab === 'projects',
  );

  return useQuery({
    queryKey: ['port-conflicts', ports, ownPids],
    queryFn: () => ipc(CMD.CHECK_PORT_CONFLICTS, { ports, ownPids }, portConflictsSchema),
    enabled: isVisible && ports.length > 0,
    refetchInterval: false,
    refetchIntervalInBackground: false,
    refetchOnWindowFocus: true,
  });
}
