import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { z } from 'zod';
import { ipc, ipcVoid, CMD } from '@/shared/tauri';
import {
  credentialSchema,
  importSummarySchema,
  type Credential,
  type CredentialInput,
  type GenerateOptions,
} from './credential.schema';

export const credentialsKey = ['credentials'] as const;

/** Every vault entry. Passwords are not included — only `hasPassword`. */
export function useCredentials() {
  return useQuery({
    queryKey: credentialsKey,
    queryFn: () => ipc(CMD.CREDENTIALS_LIST, undefined, z.array(credentialSchema)),
    staleTime: 30_000,
    retry: false,
  });
}

export function useSaveCredential() {
  const queryClient = useQueryClient();
  return useMutation({
    meta: { label: 'Saving vault entry' },
    mutationFn: (input: CredentialInput): Promise<Credential> =>
      ipc(CMD.CREDENTIAL_SAVE, { input }, credentialSchema),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: credentialsKey });
    },
  });
}

/** Delete is confirmed by a native dialog raised in Rust. */
export function useDeleteCredential() {
  const queryClient = useQueryClient();
  return useMutation({
    meta: { label: 'Deleting vault entry' },
    mutationFn: (id: string) => ipcVoid(CMD.CREDENTIAL_DELETE, { id }),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: credentialsKey });
    },
  });
}

/** Delete several entries at once. One native confirmation in Rust covers the
 * whole selection; the command resolves with the number actually removed. */
export function useDeleteCredentials() {
  const queryClient = useQueryClient();
  return useMutation({
    meta: { label: 'Deleting vault entries' },
    mutationFn: (ids: string[]) => ipc(CMD.CREDENTIAL_DELETE_MANY, { ids }, z.number()),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: credentialsKey });
    },
  });
}

/** Fetch one password for an explicit reveal/copy. Never cached. */
export function useRevealCredential() {
  return useMutation({
    meta: { label: 'Reading password' },
    mutationFn: (id: string) => ipc(CMD.CREDENTIAL_REVEAL, { id }, z.string()),
  });
}

/** One-shot generator call. Not cached and not a mutation — the settings panel
 * asks for a fresh password whenever they change. */
export function generatePassword(options: GenerateOptions): Promise<string> {
  return ipc(CMD.CREDENTIAL_GENERATE, { ...options }, z.string());
}

export function useExportVault() {
  return useMutation({
    meta: { label: 'Exporting vault' },
    mutationFn: (passphrase: string) =>
      ipc(CMD.CREDENTIAL_EXPORT, { passphrase }, z.string().nullable()),
  });
}

export function useImportVault() {
  const queryClient = useQueryClient();
  return useMutation({
    meta: { label: 'Importing vault' },
    // `null` for plaintext JSON/CSV; required only for an encrypted .nxvault.
    mutationFn: (passphrase: string | null) =>
      ipc(CMD.CREDENTIAL_IMPORT, { passphrase }, importSummarySchema.nullable()),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: credentialsKey });
    },
  });
}
