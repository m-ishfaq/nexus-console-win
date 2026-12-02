import { useMutation, useQueryClient } from '@tanstack/react-query';
import { CMD, ipcVoid } from '@/shared/tauri';

/** Launch Docker Desktop and let its engine boot. The mutation returns as soon
 * as the launcher starts, so readiness is whatever `docker_status` reports next. */
export function useDockerStartEngine() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: () => ipcVoid(CMD.DOCKER_START_ENGINE, undefined),
    onSettled: () => client.invalidateQueries({ queryKey: ['docker'] }),
  });
}

/** Start a stopped container. The CLI does the work; the list is refreshed after. */
export function useDockerStart() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (name: string) => ipcVoid(CMD.DOCKER_START_CONTAINER, { name }),
    onSettled: () => client.invalidateQueries({ queryKey: ['docker'] }),
  });
}

/** Stop a running container. `timeout` is the grace period Docker gets before
 * SIGKILL — 10 s is Docker's own default. */
export function useDockerStop() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (name: string) => ipcVoid(CMD.DOCKER_STOP_CONTAINER, { name, timeout: 10 }),
    onSettled: () => client.invalidateQueries({ queryKey: ['docker'] }),
  });
}
