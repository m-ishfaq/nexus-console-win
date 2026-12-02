import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { z } from 'zod';
import { CMD, ipc, ipcVoid } from '@/shared/tauri';
import { envSchema, hostsFileSchema, startupItemSchema } from './system.schema';

const hostsKey = ['hosts'] as const;
const envKey = ['env'] as const;
const startupKey = ['startup'] as const;

/** The hosts file: raw text plus the parsed mappings. Read on demand — nothing
 * polls a file that changes only when a person edits it. */
export function useHostsFile() {
  return useQuery({
    queryKey: hostsKey,
    queryFn: () => ipc(CMD.HOSTS_READ, undefined, hostsFileSchema),
    staleTime: 5_000,
    retry: false,
  });
}

/** Returns the backup path Rust wrote, or `"unchanged"`. */
export function useSaveHosts() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (content: string) => ipc(CMD.HOSTS_SAVE, { content }, z.string()),
    onSettled: () => client.invalidateQueries({ queryKey: hostsKey }),
  });
}

/** User environment + PATH, read straight from HKCU\Environment. */
export function useEnv() {
  return useQuery({
    queryKey: envKey,
    queryFn: () => ipc(CMD.ENV_LIST, undefined, envSchema),
    staleTime: 5_000,
    retry: false,
  });
}

export function useEnvSet() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (vars: { name: string; value: string; expand: boolean }) =>
      ipcVoid(CMD.ENV_SET, vars),
    onSettled: () => client.invalidateQueries({ queryKey: envKey }),
  });
}

export function useEnvDelete() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (name: string) => ipcVoid(CMD.ENV_DELETE, { name }),
    onSettled: () => client.invalidateQueries({ queryKey: envKey }),
  });
}

export function useEnvPathSet() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (vars: { entries: string[]; expand: boolean }) => ipcVoid(CMD.ENV_PATH_SET, vars),
    onSettled: () => client.invalidateQueries({ queryKey: envKey }),
  });
}

export function useStartupItems() {
  return useQuery({
    queryKey: startupKey,
    queryFn: () => ipc(CMD.STARTUP_LIST, undefined, startupItemSchema.array()),
    staleTime: 15_000,
    retry: false,
  });
}

export function useStartupToggle() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (vars: { id: string; enabled: boolean }) => ipcVoid(CMD.STARTUP_SET_ENABLED, vars),
    onSettled: () => client.invalidateQueries({ queryKey: startupKey }),
  });
}
