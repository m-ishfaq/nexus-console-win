import { useQuery } from '@tanstack/react-query';
import { ipc, CMD } from '@/shared/tauri';
import { toolReportSchema } from './toolReport.schema';

/** One AI tool's local state: CLI, version, data files and projects. */
export function useToolReport(id: string) {
  return useQuery({
    queryKey: ['tool-report', id],
    queryFn: () => ipc(CMD.TOOL_REPORT, { id }, toolReportSchema),
    staleTime: 60_000,
    retry: false,
  });
}
