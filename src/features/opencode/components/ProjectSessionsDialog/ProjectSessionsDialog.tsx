import { useState } from 'react';
import { Dialog } from '@/shared/ui/Dialog';
import { Spinner } from '@/shared/ui/Spinner';
import { formatRelative } from '@/shared/lib/format';
import { cn } from '@/shared/lib/cn';
import { TranscriptDialog } from '@/features/sessions/components/TranscriptDialog';
import { useOpenCodeMessages, useOpenCodeSessions } from '@/features/opencode/api/useOpenCode';
import type { OpenCodeProject } from '@/features/opencode/api/opencode.schema';

/** Sessions of one OpenCode project, with a read-only transcript viewer. The
 * page passes a fresh `key` per project, so state resets naturally. */
export const ProjectSessionsDialog = ({
  project,
  onClose,
}: {
  project: OpenCodeProject | null;
  onClose: () => void;
}) => {
  const sessions = useOpenCodeSessions(project?.id ?? null);
  const [openId, setOpenId] = useState<string | null>(null);
  const messages = useOpenCodeMessages(openId);
  const openSession = (sessions.data ?? []).find((s) => s.id === openId);

  return (
    <>
      <Dialog
        open={project != null}
        onOpenChange={(open) => {
          if (!open) onClose();
        }}
        title={project?.name ?? 'Sessions'}
        description={project ? `${project.path} · ${project.sessions} sessions` : undefined}
        wide
      >
        <div className="min-h-0 flex-1 overflow-y-auto rounded-lg border border-border">
          {sessions.isPending ? (
            <div className="flex justify-center p-6">
              <Spinner />
            </div>
          ) : sessions.isError ? (
            <p className="p-4 text-sm text-danger">
              {sessions.error instanceof Error
                ? sessions.error.message
                : 'Could not read this project’s sessions.'}
            </p>
          ) : (sessions.data ?? []).length === 0 ? (
            <p className="p-4 text-sm text-fg-muted">No sessions recorded for this project.</p>
          ) : (
            <ul>
              {(sessions.data ?? []).map((session) => (
                <li key={session.id}>
                  <button
                    type="button"
                    onClick={() => setOpenId(session.id)}
                    className="flex w-full items-start justify-between gap-4 border-b border-border px-4 py-3 text-left transition-colors last:border-b-0 hover:bg-list focus:outline-none focus-visible:ring-2 focus-visible:ring-accent focus-visible:ring-inset"
                  >
                    <span className="min-w-0 flex-1">
                      <span className="line-clamp-2 text-sm text-fg">{session.title}</span>
                      <span className="mt-0.5 block text-xs text-fg-subtle tabular-nums">
                        {session.updatedMs ? formatRelative(session.updatedMs) : '—'}
                      </span>
                    </span>
                    {session.outcome && (
                      <span
                        className={cn(
                          'shrink-0 rounded px-1.5 py-0.5 text-[10px] uppercase',
                          session.outcome === 'failed'
                            ? 'bg-danger-soft text-danger'
                            : 'bg-list text-fg-subtle',
                        )}
                      >
                        {session.outcome}
                      </span>
                    )}
                  </button>
                </li>
              ))}
            </ul>
          )}
        </div>
      </Dialog>

      <TranscriptDialog
        open={openId != null}
        onOpenChange={(open) => {
          if (!open) setOpenId(null);
        }}
        title={openSession?.title ?? 'Conversation'}
        description="Read-only · what was asked and answered in this OpenCode session"
        messages={messages.data ?? []}
        loading={messages.isPending}
        error={messages.error}
      />
    </>
  );
};
