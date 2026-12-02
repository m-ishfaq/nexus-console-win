import { useState } from 'react';
import { ExternalLink, MessageSquare, RefreshCw, Search } from 'lucide-react';
import { formatRelative } from '@/shared/lib/format';
import { Button } from '@/shared/ui/Button';
import { EmptyState } from '@/shared/ui/EmptyState';
import { SegmentedControl, type SegmentOption } from '@/shared/ui/SegmentedControl';
import { Spinner } from '@/shared/ui/Spinner';
import { TranscriptDialog } from '@/features/sessions/components/TranscriptDialog';
import { useAppDispatch } from '@/shared/state/hooks';
import { setActiveTab, type Tab } from '@/shared/state/uiSlice';
import type { ChatSession } from '../../api/chats.schema';
import { useChatIndex, useChatTranscript } from '../../api/useChats';

const ALL = 'all';

/** Per-tool pages still exist (Claude's archive, the other tools' reports) but
 * they no longer own sidebar rows — this is how you reach them from the one
 * place that lists every agent's conversations. */
const TOOL_PAGES: Record<string, { tab: Tab; label: string }> = {
  claude: { tab: 'archiver', label: 'Open Claude archive' },
  opencode: { tab: 'opencode', label: 'Open OpenCode report' },
  qoder: { tab: 'qoder', label: 'Open Qoder report' },
  freebuff: { tab: 'freebuff', label: 'Open Freebuff report' },
  cursor: { tab: 'cursor', label: 'Open Cursor report' },
};

/** Chat list row: no separate tool pages — one screen lists every local AI
 * conversation, and opening a row shows both sides of the conversation. */
const ChatRows = ({
  sessions,
  onOpen,
}: {
  sessions: ChatSession[];
  onOpen: (session: ChatSession) => void;
}) => (
  <div className="overflow-x-auto">
    <table className="w-full border-collapse text-sm">
      <thead>
        <tr className="border-b border-border text-left text-xs text-fg-subtle">
          <th className="px-4 py-2 font-medium">Chat</th>
          <th className="px-3 py-2 font-medium">Tool</th>
          <th className="px-3 py-2 text-right font-medium">Messages</th>
          <th className="w-28 px-4 py-2 text-right font-medium">Updated</th>
        </tr>
      </thead>
      <tbody>
        {sessions.map((session) => (
          <tr
            key={`${session.tool}:${session.id}`}
            onClick={() => onOpen(session)}
            className="cursor-pointer border-b border-border last:border-b-0 hover:bg-list/60"
          >
            <td className="max-w-0 px-4 py-2">
              <p className="truncate text-fg" title={session.title}>
                {session.title}
              </p>
              <p
                className="truncate font-mono text-xs text-fg-subtle"
                title={session.path ?? session.project ?? undefined}
              >
                {session.project ?? session.path ?? '—'}
              </p>
            </td>
            <td className="px-3 py-2 whitespace-nowrap">
              <span className="rounded-md border border-border bg-list px-1.5 py-0.5 text-xs text-fg-muted">
                {session.toolLabel}
              </span>
            </td>
            <td className="px-3 py-2 text-right text-fg-muted tabular-nums">
              {session.messages ?? '—'}
            </td>
            <td className="px-4 py-2 text-right text-xs text-fg-subtle tabular-nums">
              {session.updatedMs != null ? formatRelative(session.updatedMs) : '—'}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  </div>
);

/** Chats: Claude Code, OpenCode, Qoder, Freebuff and Cursor conversations in one
 * list. Read-only — the CLIs own their own stores and transport. */
export const ChatsPage = () => {
  const dispatch = useAppDispatch();
  const index = useChatIndex();
  const [tool, setTool] = useState<string>(ALL);
  const [query, setQuery] = useState('');
  const [active, setActive] = useState<ChatSession | null>(null);
  const transcript = useChatTranscript(active);

  const tools = index.data?.tools ?? [];
  const allSessions = index.data?.sessions ?? [];
  const needle = query.trim().toLowerCase();

  const byTool = tool === ALL ? allSessions : allSessions.filter((s) => s.tool === tool);
  const sessions = needle
    ? byTool.filter(
        (s) =>
          s.title.toLowerCase().includes(needle) ||
          s.toolLabel.toLowerCase().includes(needle) ||
          (s.project ?? '').toLowerCase().includes(needle) ||
          (s.path ?? '').toLowerCase().includes(needle),
      )
    : byTool;

  const options: SegmentOption<string>[] = [
    { value: ALL, label: `All (${allSessions.length})` },
    ...tools.map((entry) => ({ value: entry.id, label: `${entry.label} (${entry.sessions})` })),
  ];
  const selectedTool = tools.find((entry) => entry.id === tool);
  const note = selectedTool?.note;
  const toolPage = tool === ALL ? undefined : TOOL_PAGES[tool];

  return (
    <div className="flex h-full flex-col">
      <header className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper/50 px-6 py-4 backdrop-blur-xl">
        <div>
          <h1 className="text-lg font-semibold tracking-tight text-fg">Agents Chat</h1>
          <p className="text-sm text-fg-muted tabular-nums">
            {index.isPending
              ? 'Reading local chat stores…'
              : `${allSessions.length} conversation${allSessions.length === 1 ? '' : 's'} from ${
                  tools.length
                } tool${tools.length === 1 ? '' : 's'} · read-only`}
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <label className="flex items-center gap-2 rounded-lg border border-border bg-paper px-3 py-1.5">
            <Search className="h-3.5 w-3.5 text-fg-subtle" />
            <input
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              placeholder="Filter chats, projects or tools"
              className="w-56 bg-transparent text-sm text-fg outline-none placeholder:text-fg-subtle"
            />
          </label>
          <Button
            variant="secondary"
            size="sm"
            onClick={() => void index.refetch()}
            disabled={index.isFetching}
          >
            <RefreshCw className={`h-3.5 w-3.5 ${index.isFetching ? 'animate-spin' : ''}`} />
            Refresh
          </Button>
        </div>
      </header>

      <div className="min-h-0 flex-1 space-y-4 overflow-auto p-6">
        <SegmentedControl
          ariaLabel="Filter by tool"
          value={tool}
          options={options}
          onChange={(value) => {
            setTool(value);
            setActive(null);
          }}
        />

        {(note || toolPage) && (
          <div className="flex flex-wrap items-center justify-between gap-2">
            <p className="min-w-0 text-xs text-fg-muted">
              {note ? (
                <>
                  <span className="font-medium text-fg">{selectedTool?.label}:</span> {note}
                </>
              ) : (
                <span className="font-medium text-fg">{selectedTool?.label}</span>
              )}
            </p>
            {toolPage && (
              <Button
                variant="secondary"
                size="sm"
                onClick={() => dispatch(setActiveTab(toolPage.tab))}
                title={`${toolPage.label} — its own page, no longer in the sidebar`}
              >
                <ExternalLink className="h-3.5 w-3.5" />
                {toolPage.label}
              </Button>
            )}
          </div>
        )}

        <div className="overflow-hidden rounded-xl border border-border bg-paper">
          {index.isPending ? (
            <div className="flex items-center gap-2 px-4 py-6 text-sm text-fg-muted">
              <Spinner /> Scanning Claude Code, OpenCode, Qoder, Freebuff and Cursor…
            </div>
          ) : index.isError ? (
            <p className="px-4 py-6 text-sm text-danger">
              {index.error instanceof Error
                ? index.error.message
                : 'Could not read the local chat stores'}
            </p>
          ) : sessions.length === 0 ? (
            <EmptyState
              icon={<MessageSquare className="h-8 w-8" />}
              title={needle ? 'No matches' : 'No chats found'}
              description={
                needle
                  ? 'No chat title, project, path or tool contains that text.'
                  : (note ?? 'This tool has recorded no local conversations yet.')
              }
            />
          ) : (
            <ChatRows sessions={sessions} onOpen={setActive} />
          )}
        </div>
      </div>

      <TranscriptDialog
        open={active != null}
        onOpenChange={(open) => {
          if (!open) setActive(null);
        }}
        title={active?.title ?? 'Chat'}
        description={
          active ? [active.toolLabel, active.project].filter(Boolean).join(' · ') : undefined
        }
        messages={transcript.data ?? []}
        loading={active != null && transcript.isPending}
        error={transcript.error}
      />
    </div>
  );
};
