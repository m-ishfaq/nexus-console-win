import { useEffect, useState } from 'react';
import { FileCode2, Network, RefreshCw, RotateCcw, Save, ShieldAlert } from 'lucide-react';
import { toast } from 'sonner';
import { cn } from '@/shared/lib/cn';
import { Button } from '@/shared/ui/Button';
import { EmptyState } from '@/shared/ui/EmptyState';
import { ErrorPanel } from '@/shared/ui/ErrorPanel';
import { Spinner } from '@/shared/ui/Spinner';
import { useHostsFile, useSaveHosts } from '../../api/system';

const statCard =
  'flex items-baseline gap-1.5 rounded-lg border border-border/70 bg-list/30 px-2.5 py-1';

export const HostsPage = () => {
  const { data, isPending, isError, error, refetch, isFetching } = useHostsFile();
  const save = useSaveHosts();
  const [draft, setDraft] = useState<string | null>(null);

  // A fresh read (or a save) resets the buffer to what's actually on disk.
  useEffect(() => {
    setDraft(null);
  }, [data]);

  const content = draft ?? data?.content ?? '';
  const dirty = draft !== null && draft !== data?.content;
  const lines = content.split('\n').length;

  const submit = () => {
    save.mutate(content, {
      onSuccess: (backup) =>
        backup === 'unchanged'
          ? toast.info('The file already matched — nothing written.')
          : toast.success('Hosts file saved', { description: `Previous version: ${backup}` }),
      onError: (e) => toast.error(e instanceof Error ? e.message : 'The save failed'),
    });
  };

  return (
    <div className="flex h-full flex-col">
      <header className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper/50 px-6 py-4 backdrop-blur-xl">
        <div className="flex min-w-0 items-center gap-3">
          <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-accent-2-soft text-accent-2 shadow-xs">
            <FileCode2 className="h-5 w-5" aria-hidden />
          </span>
          <div className="min-w-0">
            <h1 className="text-lg font-semibold tracking-tight text-fg">Hosts file</h1>
            <p className="truncate text-sm text-fg-muted">
              {data ? (
                <>
                  <code>{data.path}</code>
                  <span className="ml-2 tabular-nums">{data.entries.length} active entries</span>
                </>
              ) : (
                'Domain overrides for this machine'
              )}
            </p>
          </div>
        </div>
        <div className="flex items-center gap-2">
          <Button
            variant="secondary"
            size="sm"
            disabled={!dirty || save.isPending}
            onClick={() => setDraft(null)}
          >
            <RotateCcw className="h-3.5 w-3.5" /> Revert
          </Button>
          <Button
            variant="secondary"
            size="sm"
            onClick={() => void refetch()}
            disabled={isFetching}
          >
            <RefreshCw className={cn('h-3.5 w-3.5', isFetching && 'animate-spin')} /> Refresh
          </Button>
          <Button size="sm" disabled={!dirty || !data?.writable || save.isPending} onClick={submit}>
            <Save className="h-3.5 w-3.5" /> {save.isPending ? 'Saving…' : 'Save'}
          </Button>
        </div>
      </header>

      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper px-6 py-2.5">
        <dl className="flex flex-wrap items-center gap-1.5">
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Entries
            </dt>
            <dd className="text-sm font-semibold text-fg tabular-nums">
              {data?.entries.length ?? '—'}
            </dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Lines
            </dt>
            <dd className="text-sm font-semibold text-fg tabular-nums">{lines}</dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Encoding
            </dt>
            <dd className="text-sm font-semibold text-fg tabular-nums">{data?.encoding ?? '—'}</dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Access
            </dt>
            <dd className="text-sm font-semibold tabular-nums">
              <span className={data?.writable ? 'text-running' : 'text-warn'}>
                {data ? (data.writable ? 'writable' : 'read-only') : '—'}
              </span>
            </dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              State
            </dt>
            <dd
              className={cn(
                'text-sm font-semibold tabular-nums',
                dirty ? 'text-warn' : 'text-running',
              )}
            >
              {dirty ? 'unsaved' : 'in sync'}
            </dd>
          </div>
        </dl>
        <p className="hidden text-[11px] text-fg-subtle lg:block">
          Saving backs up the previous file first · one line per mapping.
        </p>
      </div>

      <div className="min-h-0 flex-1 overflow-auto p-6">
        {isPending ? (
          <div className="flex h-full items-center justify-center">
            <Spinner />
          </div>
        ) : isError ? (
          <ErrorPanel
            error={error}
            fallback="Could not read the hosts file"
            onRetry={() => void refetch()}
          />
        ) : !data ? (
          <div className="overflow-hidden rounded-xl border border-border bg-paper shadow-card">
            <EmptyState
              icon={<Network className="h-8 w-8" />}
              title="No hosts file"
              description="Windows did not report a hosts file at the expected path."
            />
          </div>
        ) : (
          <div className="flex h-full flex-col gap-4">
            {!data.writable && (
              <div className="flex items-start gap-3 rounded-xl border border-warn/30 bg-warn-soft px-4 py-3 text-sm">
                <ShieldAlert className="mt-0.5 h-4 w-4 shrink-0 text-warn" />
                <div>
                  <p className="font-medium text-fg">Read-only here</p>
                  <p className="text-fg-muted">
                    {data.readOnlyReason ??
                      'This build cannot write the file back in its current encoding.'}
                  </p>
                </div>
              </div>
            )}

            <textarea
              value={content}
              onChange={(event) => setDraft(event.target.value)}
              readOnly={!data.writable}
              spellCheck={false}
              aria-label="Hosts file contents"
              className="min-h-0 w-full flex-1 resize-none rounded-xl border border-border bg-paper p-4 font-mono text-[13px] leading-6 text-fg shadow-card outline-none read-only:opacity-80 focus:border-accent/60 focus-visible:ring-2 focus-visible:ring-accent/40"
            />

            <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-fg-muted">
              <span className="tabular-nums">
                {lines} lines · {dirty ? 'unsaved changes' : 'in sync with disk'}
              </span>
              <span className="flex items-center gap-1.5">
                <FileCode2 className="h-3.5 w-3.5" />A copy is written to Nexus&apos;s data folder
                before every save.
              </span>
            </div>
          </div>
        )}
      </div>
    </div>
  );
};
