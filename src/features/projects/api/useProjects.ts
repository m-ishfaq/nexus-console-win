import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { z } from 'zod';
import {
  ipc,
  ipcVoid,
  CMD,
  projectGitStatusSchema,
  projectInfoSchema,
  projectRunSchema,
  type ProjectInfo,
} from '@/shared/tauri';
import { useAppDispatch, useAppSelector } from '@/shared/state/hooks';
import {
  addProject,
  updateProject,
  markProjectMissing,
  removeProject,
  type ProjectRecord,
} from '@/shared/state/projectsSlice';

const detect = (path: string) => ipc(CMD.DETECT_PROJECT, { path }, projectInfoSchema);

export const projectRunsKey = ['projects', 'runs'] as const;

/** Supervised processes. Polled only while the Projects tab is open. */
export function useProjectRuns() {
  const isProjects = useAppSelector((s) => s.ui.activeTab === 'projects');
  return useQuery({
    queryKey: projectRunsKey,
    queryFn: () => ipc(CMD.LIST_PROJECT_RUNS, undefined, z.array(projectRunSchema)),
    enabled: isProjects,
    refetchInterval: isProjects ? 4_000 : false,
    refetchOnWindowFocus: true,
  });
}

/** Launch the project. If a custom dev command was provided it will be used;
 * otherwise Rust re-derives it from the folder. */
export function useLaunchProject() {
  const qc = useQueryClient();
  return useMutation({
    meta: { label: 'Starting' },
    mutationFn: ({ path, command }: { path: string; command: string }) =>
      ipc(CMD.LAUNCH_PROJECT, { path, command }, z.number()),
    onSettled: () => qc.invalidateQueries({ queryKey: projectRunsKey }),
  });
}

/// Bounded rolling output (last ~400 lines, server-side). Polls faster than the
/// run list so a failure is visible quickly; stops polling once the process is gone.
export function useProjectOutput(path: string, enabled: boolean, live: boolean) {
  return useQuery({
    queryKey: ['projects', 'output', path],
    queryFn: () => ipc(CMD.PROJECT_OUTPUT, { path }, z.array(z.string())),
    enabled,
    refetchInterval: enabled && live ? 1_500 : false,
    refetchOnWindowFocus: false,
  });
}

export type EditorId = 'vscode' | 'cursor' | 'qoder';

/** Open the on-disk log in Explorer/Finder with the file selected. */
export function useRevealProjectLog() {
  return useMutation({
    meta: { label: 'Opening log' },
    mutationFn: (path: string) => ipcVoid(CMD.PROJECT_LOG_REVEAL, { path }),
  });
}

/** Copy the on-disk log to a file the user picks. `null` = dialog cancelled. */
export function useExportProjectLog() {
  return useMutation({
    meta: { label: 'Exporting log' },
    mutationFn: (path: string) => ipc(CMD.PROJECT_LOG_EXPORT, { path }, z.string().nullable()),
  });
}

/** Read-only git summary for one folder. Refetched rarely: a branch and a dirty
 * count do not change on every poll, and each call spawns git. */
export function useProjectGitStatus(path: string, enabled = true) {
  return useQuery({
    queryKey: ['projects', 'git', path],
    queryFn: () => ipc(CMD.GIT_STATUS, { path }, projectGitStatusSchema),
    enabled: enabled && path.length > 0,
    staleTime: 15_000,
    refetchInterval: 30_000,
    retry: false,
  });
}

/** Open the run's local URL in the default browser (URL built in Rust from the
 * port — the UI never passes an arbitrary URL). */
export function useOpenProjectUrl() {
  return useMutation({
    meta: { label: 'Opening' },
    mutationFn: (port: number) => ipcVoid(CMD.OPEN_PROJECT_URL, { port }),
  });
}

/** Open the project folder in an installed editor. `editor` omitted → Rust picks
 * the first of VS Code / Cursor / Qoder that is on PATH. */
export function useOpenProjectInEditor() {
  return useMutation({
    meta: { label: 'Opening editor' },
    mutationFn: ({ path, editor }: { path: string; editor?: EditorId }) =>
      ipcVoid(CMD.OPEN_PROJECT_IN_EDITOR, { path, editor }),
  });
}

export function useStopProject() {
  const qc = useQueryClient();
  return useMutation({
    meta: { label: 'Stopping' },
    mutationFn: ({ path }: { path: string; name: string }) => ipcVoid(CMD.STOP_PROJECT, { path }),
    onSettled: () => qc.invalidateQueries({ queryKey: projectRunsKey }),
  });
}

export const useProjects = (): ProjectRecord[] => useAppSelector((s) => s.projects.items);
export const useProjectsHydrated = (): boolean => useAppSelector((s) => s.projects.hydrated);

/** Pick a folder, detect what's in it, and register it. `null` = user cancelled. */
export function useAddProject() {
  const dispatch = useAppDispatch();
  return useMutation({
    meta: { label: 'Detecting project' },
    mutationFn: async (): Promise<ProjectInfo | null> => {
      const folder = await ipc(CMD.PICK_PROJECT_FOLDER, undefined, z.string().nullable());
      if (!folder) return null;
      return detect(folder);
    },
    onSuccess: (info) => {
      if (info) dispatch(addProject({ info, addedAt: Date.now() }));
    },
  });
}

/** Re-detect every registered folder. A folder that vanished is marked missing —
 * never silently dropped, and never left looking fresh. */
export function useRefreshProjects() {
  const dispatch = useAppDispatch();
  return useMutation({
    meta: { silent: true },
    mutationFn: async (records: ProjectRecord[]) =>
      Promise.all(
        records.map(async (record) => {
          try {
            return { path: record.path, info: await detect(record.path) };
          } catch {
            return { path: record.path, info: null };
          }
        }),
      ),
    onSuccess: (results) => {
      for (const { path, info } of results) {
        if (info) dispatch(updateProject(info));
        else dispatch(markProjectMissing(path));
      }
    },
  });
}

export function useRemoveProject() {
  const dispatch = useAppDispatch();
  return (path: string) => dispatch(removeProject(path));
}
