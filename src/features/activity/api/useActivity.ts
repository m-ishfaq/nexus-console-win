import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { ipc, ipcVoid, CMD } from '@/shared/tauri';
import { activityListSchema } from './activity.schema';

/** Events the app wrote itself — projects, services, packages, profiles. */
export function useActivity(limit = 200) {
  return useQuery({
    queryKey: ['activity', limit],
    queryFn: () => ipc(CMD.ACTIVITY_LIST, { limit }, activityListSchema),
    // The page unmounts when the user leaves the tab, so this only polls while
    // someone is looking at it.
    refetchInterval: 10_000,
  });
}

export function useClearActivity() {
  const qc = useQueryClient();
  return useMutation({
    meta: { label: 'Clearing activity' },
    mutationFn: () => ipcVoid(CMD.ACTIVITY_CLEAR),
    onSettled: () => qc.invalidateQueries({ queryKey: ['activity'] }),
  });
}
