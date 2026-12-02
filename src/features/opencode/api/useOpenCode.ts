import { useQuery } from '@tanstack/react-query';
import { ipc, CMD } from '@/shared/tauri';
import {
  openCodeMessagesSchema,
  openCodeProjectsSchema,
  openCodeSessionsSchema,
  openCodeVersionSchema,
} from './opencode.schema';

/** Version reported by the OpenCode CLI. Cheap and stable — cached for a while. */
export function useOpenCodeVersion() {
  return useQuery({
    queryKey: ['opencode', 'version'],
    queryFn: () => ipc(CMD.OPENCODE_VERSION, undefined, openCodeVersionSchema),
    staleTime: 5 * 60_000,
    retry: false,
  });
}

/** Sessions of one project, newest first (read-only). */
export function useOpenCodeSessions(projectId: string | null) {
  return useQuery({
    queryKey: ['opencode', 'sessions', projectId],
    queryFn: () => ipc(CMD.OPENCODE_SESSIONS, { projectId }, openCodeSessionsSchema),
    enabled: projectId != null,
    staleTime: 30_000,
    retry: false,
  });
}

/** The conversation inside one session (read-only). */
export function useOpenCodeMessages(sessionId: string | null) {
  return useQuery({
    queryKey: ['opencode', 'messages', sessionId],
    queryFn: () => ipc(CMD.OPENCODE_MESSAGES, { sessionId }, openCodeMessagesSchema),
    enabled: sessionId != null,
    staleTime: 30_000,
    retry: false,
  });
}

/** Projects OpenCode knows about, read from its own database (read-only). */
export function useOpenCodeProjects() {
  return useQuery({
    queryKey: ['opencode', 'projects'],
    queryFn: () => ipc(CMD.OPENCODE_PROJECTS, undefined, openCodeProjectsSchema),
    staleTime: 60_000,
    // A missing database is the normal "never used OpenCode here" state, not a
    // transient failure — the page explains it instead of retrying.
    retry: false,
  });
}
