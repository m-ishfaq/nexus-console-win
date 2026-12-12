import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { z } from 'zod';
import { CMD, ipc, ipcVoid } from '@/shared/tauri';
import {
  fileEntrySchema,
  fileListingSchema,
  filePlaceSchema,
  filePreviewSchema,
  filePropertiesSchema,
  fileSearchResultSchema,
  logicalDriveSchema,
  type FileEntry,
} from './files.schema';

const drivesKey = ['files-drives'] as const;
const placesKey = ['files-places'] as const;
const listingKey = (path: string) => ['files-listing', path.toLowerCase()] as const;

/** Every attached drive. Refreshed on demand and after a mutation so free
 * space stays honest; nothing polls, because removable media changes when a
 * person plugs something in, not on a timer. */
export function useFilesDrives() {
  return useQuery({
    queryKey: drivesKey,
    queryFn: () => ipc(CMD.FILES_DRIVES, undefined, logicalDriveSchema.array()),
    staleTime: 30_000,
    retry: false,
  });
}

/** One folder listing. Hidden/system entries are included by Rust; the panel
 * decides whether to show them. */
export function useFileListing(path: string | null) {
  return useQuery({
    queryKey: listingKey(path ?? ''),
    queryFn: () => ipc(CMD.FILES_LIST, { path }, fileListingSchema),
    enabled: path !== null,
    staleTime: 10_000,
    retry: false,
    // Keep the previous folder on screen while the new one loads, so the table
    // doesn't collapse into a spinner between two adjacent folders.
    placeholderData: (previous) => previous,
  });
}

/** Shell shortcuts for the rail. Static per profile, so they rarely refetch. */
export function useFilesPlaces() {
  return useQuery({
    queryKey: placesKey,
    queryFn: () => ipc(CMD.FILES_PLACES, undefined, filePlaceSchema.array()),
    staleTime: 5 * 60_000,
    retry: false,
  });
}

/** Recursive name search under one folder. Only runs while the tree scope is
 * active; Rust caps the walk and reports when it stopped early. */
export function useFileSearch(root: string | null, query: string, includeHidden: boolean) {
  return useQuery({
    queryKey: ['files-search', root?.toLowerCase() ?? '', query.toLowerCase(), includeHidden],
    queryFn: () => ipc(CMD.FILES_SEARCH, { root, query, includeHidden }, fileSearchResultSchema),
    enabled: root !== null && query.trim().length >= 2,
    staleTime: 15_000,
    retry: false,
  });
}

/** Preview for the selected file; only runs while the pane shows something. */
export function useFilePreview(path: string | null) {
  return useQuery({
    queryKey: ['files-preview', path?.toLowerCase() ?? ''],
    queryFn: () => ipc(CMD.FILES_PREVIEW, { path }, filePreviewSchema),
    enabled: path !== null,
    staleTime: 30_000,
    retry: false,
  });
}

/** Read-only properties for the dialog; only runs while the dialog is open. */
export function useFileProperties(path: string | null) {
  return useQuery({
    queryKey: ['files-properties', path?.toLowerCase() ?? ''],
    queryFn: () => ipc(CMD.FILES_PROPERTIES, { path }, filePropertiesSchema),
    enabled: path !== null,
    staleTime: 0,
    retry: false,
  });
}

function useRefreshFiles() {
  const client = useQueryClient();
  return () => {
    void client.invalidateQueries({ queryKey: ['files-listing'] });
    void client.invalidateQueries({ queryKey: ['files-search'] });
    void client.invalidateQueries({ queryKey: drivesKey });
  };
}

export function useNewFolder() {
  const refresh = useRefreshFiles();
  return useMutation({
    mutationFn: (vars: { parent: string; name: string }) =>
      ipc(CMD.FILES_NEW_FOLDER, vars, fileEntrySchema),
    onSettled: refresh,
  });
}

export function useRenameFile() {
  const refresh = useRefreshFiles();
  return useMutation({
    mutationFn: (vars: { path: string; newName: string }) =>
      ipc(CMD.FILES_RENAME, vars, fileEntrySchema),
    onSettled: refresh,
  });
}

/** Rust re-validates every path, raises one native prompt for the whole
 * selection, then moves the items to the Recycle Bin. A dismissed prompt
 * arrives as `cancelled`, not as a failure. Resolves to the count moved. */
export function useDeleteFile() {
  const refresh = useRefreshFiles();
  return useMutation({
    mutationFn: (paths: string[]) => ipc(CMD.FILES_DELETE, { paths }, z.number()),
    onSettled: refresh,
  });
}

export function openFile(path: string): Promise<void> {
  return ipcVoid(CMD.FILES_OPEN, { path });
}

export function revealFile(path: string): Promise<void> {
  return ipcVoid(CMD.FILES_REVEAL, { path });
}

export function openTerminal(path: string): Promise<void> {
  return ipcVoid(CMD.FILES_OPEN_TERMINAL, { path });
}

export type { FileEntry };
