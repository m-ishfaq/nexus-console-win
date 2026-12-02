import { useState } from 'react';
import { History, Trash2 } from 'lucide-react';
import { formatRelative } from '@/shared/lib/format';
import { confirmBulk } from '@/shared/tauri/confirm';
import { Button } from '@/shared/ui/Button';
import { EmptyState } from '@/shared/ui/EmptyState';
import { Spinner } from '@/shared/ui/Spinner';
import { useActivity, useClearActivity } from '../../api/useActivity';

const CATEGORIES = ['all', 'project', 'service', 'package', 'profile'] as const;
type Filter = (typeof CATEGORIES)[number];

/** Activity: the app's own record of what it started, stopped and changed.
 * Nothing here is inferred — each row is an event written when it happened. */
export const ActivityPage = () => {
  const events = useActivity();
  const clear = useClearActivity();
  const [filter, setFilter] = useState<Filter>('all');

  const rows = (events.data ?? []).filter((event) => filter === 'all' || event.category === filter);

  const onClear = async () => {
    const confirmed = await confirmBulk({
      title: 'Clear the activity log?',
      message:
        'This removes the history shown here. Running projects and services are not touched.',
      action: 'Clear log',
      destructive: true,
    });
    if (confirmed) clear.mutate();
  };

  return (
    <div className="flex h-full flex-col">
      <header className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper/50 px-6 py-4 backdrop-blur-xl">
        <div>
          <h1 className="text-lg font-semibold tracking-tight text-fg">Activity</h1>
          <p className="text-sm text-fg-muted tabular-nums">
            {events.isPending
              ? 'Reading the log…'
              : `${events.data?.length ?? 0} recent event${events.data?.length === 1 ? '' : 's'}`}
          </p>
        </div>
        <Button
          variant="secondary"
          size="sm"
          onClick={() => void onClear()}
          disabled={clear.isPending}
        >
          <Trash2 className="h-3.5 w-3.5" />
          Clear
        </Button>
      </header>

      <div className="min-h-0 flex-1 space-y-4 overflow-auto p-6">
        <div className="flex flex-wrap gap-2">
          {CATEGORIES.map((category) => (
            <button
              key={category}
              type="button"
              onClick={() => setFilter(category)}
              aria-pressed={filter === category}
              className={`rounded-full border px-3 py-1 text-xs capitalize transition-colors ${
                filter === category
                  ? 'border-accent bg-accent-soft text-accent'
                  : 'border-border text-fg-muted hover:text-fg'
              }`}
            >
              {category}
            </button>
          ))}
        </div>

        <section className="overflow-hidden rounded-xl border border-border bg-paper">
          {events.isPending ? (
            <div className="flex items-center gap-2 px-4 py-6 text-sm text-fg-muted">
              <Spinner /> Reading the log…
            </div>
          ) : events.isError ? (
            <p className="px-4 py-6 text-sm text-danger">
              {events.error instanceof Error ? events.error.message : 'Could not read the log'}
            </p>
          ) : rows.length === 0 ? (
            <EmptyState
              icon={<History className="h-8 w-8" />}
              title={filter === 'all' ? 'Nothing recorded yet' : `No ${filter} events yet`}
              description="Start a project, a profile or a service and it will be recorded here."
            />
          ) : (
            <ul>
              {rows.map((event) => (
                <li
                  key={event.id}
                  className="flex items-start justify-between gap-4 border-b border-border px-4 py-2.5 last:border-b-0"
                >
                  <div className="min-w-0">
                    <p className="text-sm text-fg">
                      {event.title}
                      <span className="ml-2 rounded-full border border-border px-2 py-0.5 text-[10px] tracking-wide text-fg-subtle uppercase">
                        {event.category}
                      </span>
                    </p>
                    <p className="truncate text-xs text-fg-muted" title={event.message}>
                      {event.message}
                    </p>
                  </div>
                  <span className="shrink-0 text-xs text-fg-subtle tabular-nums">
                    {formatRelative(event.timestampMs)}
                  </span>
                </li>
              ))}
            </ul>
          )}
        </section>
      </div>
    </div>
  );
};
