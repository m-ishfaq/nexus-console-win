import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { z } from 'zod';
import {
  CMD,
  configRestoreSchema,
  configSnapshotSchema,
  ipc,
  type ConfigRestore,
  type ConfigSnapshot,
} from '@/shared/tauri';

export const configBackupsKey = ['config', 'backups'] as const;

/** Snapshots on disk, newest first. */
export function useConfigBackups() {
  return useQuery({
    queryKey: configBackupsKey,
    queryFn: () => ipc(CMD.CONFIG_BACKUPS, undefined, z.array(configSnapshotSchema)),
    staleTime: 10_000,
    retry: false,
  });
}

/** Snapshot the configuration files as they are on disk right now. */
export function useConfigBackupNow() {
  const qc = useQueryClient();
  return useMutation({
    meta: { label: 'Backing up' },
    mutationFn: (): Promise<ConfigSnapshot> =>
      ipc(CMD.CONFIG_BACKUP, undefined, configSnapshotSchema),
    onSuccess: () => qc.invalidateQueries({ queryKey: configBackupsKey }),
  });
}

/** Restore one snapshot. The native confirmation and the pre-restore safety
 * snapshot both happen in Rust — the UI cannot skip either. */
export function useConfigRestore() {
  const qc = useQueryClient();
  return useMutation({
    meta: { label: 'Restoring' },
    mutationFn: (path: string): Promise<ConfigRestore> =>
      ipc(CMD.CONFIG_RESTORE, { path }, configRestoreSchema),
    onSuccess: () => qc.invalidateQueries({ queryKey: configBackupsKey }),
  });
}
