import { keepPreviousData, useQuery } from '@tanstack/react-query';
import { ipc, CMD } from '@/shared/tauri';
import { useAppSelector } from '@/shared/state/hooks';
import { useEffectivePollMs } from '@/shared/brew';
import { systemMetricsSchema } from './dashboard.schema';

/** Live system snapshot. Only polls while the Dashboard is the active tab —
 * the same "don't measure what nobody is looking at" rule the other pages use. */
export function useSystemMetrics() {
  const isDashboard = useAppSelector((s) => s.ui.activeTab === 'dashboard');
  const pollMs = useEffectivePollMs();
  const { data, isPending, isError, error, isFetching, refetch } = useQuery({
    queryKey: ['system', 'metrics'],
    queryFn: () => ipc(CMD.GET_SYSTEM_METRICS, undefined, systemMetricsSchema),
    enabled: isDashboard,
    // CPU needs a fresh sample; never poll faster than 2s even if the user
    // configured an aggressive interval for services.
    refetchInterval: isDashboard ? Math.max(pollMs, 2_000) : false,
    refetchIntervalInBackground: false,
    refetchOnWindowFocus: true,
    placeholderData: keepPreviousData,
  });
  // Rust stamps the sample itself, so the label reflects when the numbers were
  // read — not when React happened to render them.
  const lastUpdated = data ? new Date(data.lastUpdated) : null;
  return { data, isPending, isError, error, isFetching, refetch, lastUpdated };
}
