import { useState } from 'react';
import {
  Box,
  CalendarDays,
  Clock3,
  Cog,
  FolderKanban,
  History,
  Layers,
  Package,
  RefreshCw,
  Settings,
  ShieldCheck,
  Trash2,
  type LucideIcon,
} from 'lucide-react';
import { cn } from '@/shared/lib/cn';
import { formatRelative } from '@/shared/lib/format';
import { confirmBulk } from '@/shared/tauri/confirm';
import { Button } from '@/shared/ui/Button';
import { EmptyState } from '@/shared/ui/EmptyState';
import { ErrorPanel } from '@/shared/ui/ErrorPanel';
import { Spinner } from '@/shared/ui/Spinner';
import type { ActivityEvent } from '../../api/activity.schema';
import { useActivity, useClearActivity } from '../../api/useActivity';

const CATEGORIES = ['system', 'project', 'service', 'package', 'profile', 'docker'] as const;
type Category = (typeof CATEGORIES)[number];
type Filter = 'all' | Category;

const CATEGORY_META: Record<
  Category,
  { label: string; icon: LucideIcon; tone: string; dot: string; chip: string }
> = {
  system: {
    label: 'System',
    icon: Settings,
    tone: 'bg-stopped-soft text-stopped',
    dot: 'bg-stopped-dot',
    chip: 'bg-stopped-soft text-stopped',
  },
  project: {
    label: 'Project',
    icon: FolderKanban,
    tone: 'bg-accent-soft text-accent',
    dot: 'bg-accent',
    chip: 'bg-accent-soft text-accent',
  },
  service: {
    label: 'Service',
    icon: Cog,
    tone: 'bg-running-soft text-running',
    dot: 'bg-running-dot',
    chip: 'bg-running-soft text-running',
  },
  package: {
    label: 'Package',
    icon: Package,
    tone: 'bg-accent-2-soft text-accent-2',
    dot: 'bg-accent-2',
    chip: 'bg-accent-2-soft text-accent-2',
  },
  profile: {
    label: 'Profile',
    icon: Layers,
    tone: 'bg-warn-soft text-warn',
    dot: 'bg-warn-dot',
    chip: 'bg-warn-soft text-warn',
  },
  docker: {
    label: 'Docker',
    icon: Box,
    tone: 'bg-danger-soft text-danger',
    dot: 'bg-danger-dot',
    chip: 'bg-danger-soft text-danger',
  },
};

const ALL_FILTER = { label: 'All events', dot: 'bg-accent', chip: 'bg-accent-soft text-accent' };

const DAY_MS = 86_400_000;

const startOfDay = (ms: number): number => {
  const date = new Date(ms);
  return new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
};

const dayLabel = (dayStart: number, todayStart: number): string => {
  const daysAgo = Math.round((todayStart - dayStart) / DAY_MS);
  if (daysAgo <= 0) return 'Today';
  if (daysAgo === 1) return 'Yesterday';
  return new Date(dayStart).toLocaleDateString('en-US', {
    weekday: 'short',
    month: 'short',
    day: 'numeric',
  });
};

const statCard = 'rounded-lg border border-border/70 bg-list/30 px-2.5 py-2';

/** Activity: the app's own record of what it started, stopped and changed.
 * Nothing here is inferred — each row is an event written when it happened. */
export const ActivityPage = () => {
  const events = useActivity();
  const clear = useClearActivity();
  const [filter, setFilter] = useState<Filter>('all');

  const allEvents = events.data ?? [];
  const counts = Object.fromEntries(
    CATEGORIES.map((category) => [
      category,
      allEvents.filter((event) => event.category === category).length,
    ]),
  ) as Record<Category, number>;
  const rows =
    filter === 'all' ? allEvents : allEvents.filter((event) => event.category === filter);

  const now = Date.now();
  const todayStart = startOfDay(now);
  const todayCount = allEvents.filter((event) => event.timestampMs >= todayStart).length;
  const weekCount = allEvents.filter((event) => event.timestampMs >= now - 7 * DAY_MS).length;
  const newest = allEvents[0]?.timestampMs;
  const categoriesPresent = CATEGORIES.filter((category) => counts[category] > 0).length;

  const groups: Array<{ key: number; label: string; events: ActivityEvent[] }> = [];
  for (const event of rows) {
    const key = startOfDay(event.timestampMs);
    const current = groups[groups.length - 1];
    if (current && current.key === key) current.events.push(event);
    else groups.push({ key, label: dayLabel(key, todayStart), events: [event] });
  }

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
        <div className="flex min-w-0 items-center gap-3">
          <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-accent-soft text-accent shadow-xs">
            <History className="h-5 w-5" aria-hidden />
          </span>
          <div className="min-w-0">
            <h1 className="text-lg font-semibold tracking-tight text-fg">Activity</h1>
            <p className="truncate text-sm text-fg-muted tabular-nums">
              {events.isPending
                ? 'Reading the log…'
                : `${allEvents.length} recent event${allEvents.length === 1 ? '' : 's'}`}
              {newest != null && ` · newest ${formatRelative(newest, now)}`}
            </p>
          </div>
        </div>
        <div className="flex items-center gap-2">
          <Button
            variant="secondary"
            size="sm"
            onClick={() => void events.refetch()}
            disabled={events.isFetching}
          >
            {events.isFetching ? (
              <Spinner className="h-3.5 w-3.5 text-current" />
            ) : (
              <RefreshCw className="h-3.5 w-3.5" />
            )}
            Refresh
          </Button>
          <Button
            variant="secondary"
            size="sm"
            onClick={() => void onClear()}
            disabled={clear.isPending || allEvents.length === 0}
          >
            <Trash2 className="h-3.5 w-3.5" />
            Clear
          </Button>
        </div>
      </header>

      <div className="min-h-0 flex-1 overflow-auto p-6">
        <div className="grid grid-cols-1 gap-4 xl:grid-cols-[minmax(0,1fr)_300px]">
          <aside className="order-1 space-y-4 xl:sticky xl:top-0 xl:order-2 xl:self-start">
            <section className="rounded-xl border border-border bg-paper p-3 shadow-card">
              <h2 className="px-1 text-[10.5px] font-medium tracking-wider text-fg-subtle uppercase">
                Filters
              </h2>
              <ul className="mt-2 space-y-0.5">
                {(['all', ...CATEGORIES] as const).map((option) => {
                  const meta = option === 'all' ? ALL_FILTER : CATEGORY_META[option];
                  const count = option === 'all' ? allEvents.length : counts[option];
                  const active = filter === option;
                  return (
                    <li key={option}>
                      <button
                        type="button"
                        onClick={() => setFilter(option)}
                        aria-pressed={active}
                        className={cn(
                          'flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left text-[12.5px] transition-colors',
                          active
                            ? 'bg-accent-soft font-medium text-accent'
                            : 'text-fg-muted hover:bg-list hover:text-fg',
                        )}
                      >
                        <span
                          aria-hidden
                          className={cn('h-1.5 w-1.5 shrink-0 rounded-full', meta.dot)}
                        />
                        <span className="flex-1 truncate">
                          {option === 'all' ? ALL_FILTER.label : meta.label}
                        </span>
                        <span className="shrink-0 text-[11px] text-fg-subtle tabular-nums">
                          {count}
                        </span>
                      </button>
                    </li>
                  );
                })}
              </ul>
            </section>

            <section className="rounded-xl border border-border bg-paper p-4 shadow-card">
              <h2 className="flex items-center gap-2 text-sm font-semibold text-fg">
                <Clock3 className="h-4 w-4 text-fg-subtle" aria-hidden />
                At a glance
              </h2>
              <dl className="mt-3 grid grid-cols-3 gap-2">
                <div className={statCard}>
                  <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
                    Total
                  </dt>
                  <dd className="mt-0.5 text-base font-semibold text-fg tabular-nums">
                    {allEvents.length}
                  </dd>
                </div>
                <div className={statCard}>
                  <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
                    Today
                  </dt>
                  <dd className="mt-0.5 text-base font-semibold text-fg tabular-nums">
                    {todayCount}
                  </dd>
                </div>
                <div className={statCard}>
                  <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
                    7 days
                  </dt>
                  <dd className="mt-0.5 text-base font-semibold text-fg tabular-nums">
                    {weekCount}
                  </dd>
                </div>
              </dl>
              <p className="mt-2 text-[11px] text-fg-subtle">
                {categoriesPresent} categor{categoriesPresent === 1 ? 'y' : 'ies'} in this window
              </p>
            </section>

            <section className="rounded-xl border border-border bg-paper p-4 shadow-card">
              <h2 className="flex items-center gap-2 text-sm font-semibold text-fg">
                <ShieldCheck className="h-4 w-4 text-fg-subtle" aria-hidden />
                About this log
              </h2>
              <ul className="mt-2.5 space-y-2 text-[11.5px] leading-snug text-fg-muted">
                <li className="flex gap-2">
                  <span
                    className="mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full bg-accent"
                    aria-hidden
                  />
                  Nexus writes an entry when it starts, stops or changes something. Nothing is
                  inferred.
                </li>
                <li className="flex gap-2">
                  <span
                    className="mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full bg-accent-2"
                    aria-hidden
                  />
                  The file trims itself as it grows, keeping the newest events. This view shows the
                  latest 200.
                </li>
                <li className="flex gap-2">
                  <span
                    className="mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full bg-warn-dot"
                    aria-hidden
                  />
                  Clear removes this history only — running projects and services are untouched.
                </li>
              </ul>
            </section>
          </aside>

          <div className="order-2 min-w-0 xl:order-1">
            {events.isPending ? (
              <div className="overflow-hidden rounded-xl border border-border bg-paper shadow-card">
                {[0, 1, 2, 3, 4].map((i) => (
                  <div
                    key={i}
                    className="flex gap-3 border-b border-border/60 px-4 py-3 last:border-b-0"
                  >
                    <div className="h-8 w-8 animate-pulse rounded-lg bg-list" aria-hidden />
                    <div className="flex-1 space-y-2">
                      <div className="h-3 w-40 animate-pulse rounded bg-list" />
                      <div className="h-3 w-2/3 animate-pulse rounded bg-list" />
                    </div>
                  </div>
                ))}
              </div>
            ) : events.isError ? (
              <ErrorPanel
                error={events.error}
                fallback="Could not read the log"
                onRetry={() => void events.refetch()}
              />
            ) : rows.length === 0 ? (
              <div className="rounded-xl border border-border bg-paper">
                <EmptyState
                  icon={<History className="h-8 w-8" />}
                  title={
                    filter === 'all'
                      ? 'Nothing recorded yet'
                      : `No ${CATEGORY_META[filter].label.toLowerCase()} events yet`
                  }
                  description="Start a project, a profile or a service and it will be recorded here."
                  action={
                    filter !== 'all' ? (
                      <Button variant="secondary" size="sm" onClick={() => setFilter('all')}>
                        Show all events
                      </Button>
                    ) : undefined
                  }
                />
              </div>
            ) : (
              <div className="space-y-5">
                {groups.map((group) => (
                  <section key={group.key}>
                    <div className="mb-2 flex items-center gap-2 px-1">
                      <CalendarDays className="h-3.5 w-3.5 text-fg-subtle" aria-hidden />
                      <h2 className="text-[11px] font-medium tracking-wider text-fg-subtle uppercase">
                        {group.label}
                      </h2>
                      <span className="rounded-full bg-list px-1.5 py-0.5 text-[10px] text-fg-subtle tabular-nums">
                        {group.events.length}
                      </span>
                    </div>
                    <ol className="overflow-hidden rounded-xl border border-border bg-paper shadow-card">
                      {group.events.map((event, index) => {
                        const meta = CATEGORY_META[event.category];
                        const EventIcon = meta.icon;
                        return (
                          <li
                            key={event.id}
                            className={cn(
                              'flex items-start gap-3 px-4 py-3 transition-colors hover:bg-list/30',
                              index > 0 && 'border-t border-border/60',
                            )}
                          >
                            <span
                              className={cn(
                                'mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-lg',
                                meta.tone,
                              )}
                              aria-hidden
                            >
                              <EventIcon className="h-4 w-4" />
                            </span>
                            <div className="min-w-0 flex-1">
                              <div className="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-1">
                                <div className="flex min-w-0 flex-wrap items-center gap-2">
                                  <span className="truncate text-[13px] font-medium text-fg">
                                    {event.title}
                                  </span>
                                  <span
                                    className={cn(
                                      'rounded-full px-1.5 py-0.5 text-[10px] font-medium',
                                      meta.chip,
                                    )}
                                  >
                                    {meta.label}
                                  </span>
                                </div>
                                <time
                                  dateTime={new Date(event.timestampMs).toISOString()}
                                  title={new Date(event.timestampMs).toLocaleString()}
                                  className="shrink-0 text-[11px] text-fg-subtle tabular-nums"
                                >
                                  {formatRelative(event.timestampMs, now)}
                                </time>
                              </div>
                              <p
                                className="mt-0.5 line-clamp-2 text-[11.5px] leading-snug break-all text-fg-muted"
                                title={event.message}
                              >
                                {event.message}
                              </p>
                            </div>
                          </li>
                        );
                      })}
                    </ol>
                  </section>
                ))}
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
};
