import { Dialog } from '@/shared/ui/Dialog';
import { Spinner } from '@/shared/ui/Spinner';
import { cn } from '@/shared/lib/cn';

export interface TranscriptMessage {
  role: string;
  text: string;
}

interface Props {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  description?: string;
  messages: TranscriptMessage[];
  loading?: boolean;
  error?: unknown;
}

/** Read-only conversation viewer shared by Claude Code and OpenCode. Only what
 * was actually typed and answered is shown — no tool calls, no thinking. */
export const TranscriptDialog = ({
  open,
  onOpenChange,
  title,
  description,
  messages,
  loading,
  error,
}: Props) => (
  <Dialog open={open} onOpenChange={onOpenChange} title={title} description={description} wide>
    <div className="min-h-0 flex-1 overflow-y-auto rounded-lg border border-border bg-canvas p-3">
      {loading ? (
        <div className="flex justify-center p-6">
          <Spinner />
        </div>
      ) : error ? (
        <p className="p-3 text-sm text-danger">
          {error instanceof Error ? error.message : 'Could not read this session.'}
        </p>
      ) : messages.length === 0 ? (
        <p className="p-3 text-sm text-fg-muted">No readable messages in this session.</p>
      ) : (
        <ol className="space-y-3">
          {messages.map((message, index) => (
            <li
              key={`${index}-${message.role}`}
              className={cn(
                'rounded-lg border px-3 py-2',
                message.role === 'user'
                  ? 'border-border bg-paper'
                  : 'border-transparent bg-accent-soft/40',
              )}
            >
              <p className="mb-1 text-[10px] font-medium tracking-wide text-fg-subtle uppercase">
                {message.role === 'user' ? 'You' : 'Assistant'}
              </p>
              <pre className="selectable font-sans text-sm leading-relaxed break-words whitespace-pre-wrap text-fg">
                {message.text}
              </pre>
            </li>
          ))}
        </ol>
      )}
    </div>
  </Dialog>
);
