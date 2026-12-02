import { useQuery } from '@tanstack/react-query';
import { ipc, CMD } from '@/shared/tauri';
import { dockerContainersSchema, dockerStatusSchema } from './docker.schema';

/** Engine + CLI state. Polls gently so a started engine shows up on its own;
 * the CLI call is one process, so 15s is cheap. */
export function useDockerStatus() {
  return useQuery({
    queryKey: ['docker', 'status'],
    queryFn: () => ipc(CMD.DOCKER_STATUS, undefined, dockerStatusSchema),
    refetchInterval: 15_000,
    retry: false,
  });
}

/** All containers, including stopped ones. Only asked for once the engine is up —
 * with the daemon down there is nothing to list and the page explains why. */
export function useDockerContainers(enabled: boolean) {
  return useQuery({
    queryKey: ['docker', 'containers'],
    queryFn: () => ipc(CMD.DOCKER_CONTAINERS, undefined, dockerContainersSchema),
    enabled,
    staleTime: 5_000,
    retry: false,
  });
}
