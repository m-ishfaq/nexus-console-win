import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { ipc, ipcVoid, CMD } from '@/shared/tauri';
import {
  profileRunSchema,
  profileSchema,
  profileServicesSchema,
  profilesSchema,
  type Profile,
  type ProfileInput,
} from './profiles.schema';

const profilesKey = ['profiles'] as const;

export function useProfiles() {
  return useQuery({
    queryKey: profilesKey,
    queryFn: () => ipc(CMD.PROFILES_LIST, undefined, profilesSchema),
    staleTime: 10_000,
    retry: false,
  });
}

export function useCreateProfile() {
  const qc = useQueryClient();
  return useMutation({
    meta: { label: 'Saving profile' },
    mutationFn: (input: ProfileInput) => ipc(CMD.PROFILES_CREATE, { input }, profileSchema),
    onSettled: () => qc.invalidateQueries({ queryKey: profilesKey }),
  });
}

/** Replace an existing profile's settings. Its id and creation time are kept by
 * Rust, so an edit can never turn into a second profile. */
export function useUpdateProfile() {
  const qc = useQueryClient();
  return useMutation({
    meta: { label: 'Saving profile' },
    mutationFn: ({ id, input }: { id: string; input: ProfileInput }) =>
      ipc(CMD.PROFILES_UPDATE, { id, input }, profileSchema),
    onSettled: () => qc.invalidateQueries({ queryKey: profilesKey }),
  });
}

export function useDeleteProfile() {
  const qc = useQueryClient();
  return useMutation({
    meta: { label: 'Deleting profile' },
    mutationFn: ({ id }: { id: string }) => ipcVoid(CMD.PROFILES_DELETE, { id }),
    onSettled: () => qc.invalidateQueries({ queryKey: profilesKey }),
  });
}

export function useStartProfile() {
  const qc = useQueryClient();
  return useMutation({
    meta: { label: 'Starting profile' },
    mutationFn: ({ id }: { id: string }) => ipc(CMD.PROFILES_START, { id }, profileRunSchema),
    onSettled: () => {
      void qc.invalidateQueries({ queryKey: profilesKey });
      void qc.invalidateQueries({ queryKey: ['projects', 'runs'] });
      void qc.invalidateQueries({ queryKey: ['brew', 'services'] });
    },
  });
}

/** Which services a stop could shut down. Asked only when the user opens the
 * stop dialog, so a plain Stop never pays for the service scan. */
export function useStopPreview(id: string | null) {
  return useQuery({
    queryKey: ['profiles', 'stop-preview', id],
    queryFn: () => ipc(CMD.PROFILES_STOP_PREVIEW, { id }, profileServicesSchema),
    enabled: Boolean(id),
    staleTime: 0,
    retry: false,
  });
}

export function useStopProfile() {
  const qc = useQueryClient();
  return useMutation({
    meta: { label: 'Stopping profile' },
    mutationFn: ({
      id,
      stopServices = false,
      confirmed = false,
    }: {
      id: string;
      stopServices?: boolean;
      confirmed?: boolean;
    }) => ipc(CMD.PROFILES_STOP, { id, stopServices, confirmed }, profileRunSchema),
    onSettled: () => {
      void qc.invalidateQueries({ queryKey: profilesKey });
      void qc.invalidateQueries({ queryKey: ['projects', 'runs'] });
      void qc.invalidateQueries({ queryKey: ['brew', 'services'] });
      void qc.invalidateQueries({ queryKey: ['profiles', 'stop-preview'] });
    },
  });
}

export type { Profile };
