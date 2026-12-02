import { useEffect, useState } from 'react';
import {
  FolderPlus,
  Plus,
  RefreshCw,
  Save,
  SlidersHorizontal,
  Trash2,
  TriangleAlert,
} from 'lucide-react';
import { toast } from 'sonner';
import { confirmBulk } from '@/shared/tauri';
import { cn } from '@/shared/lib/cn';
import { Button } from '@/shared/ui/Button';
import { Checkbox } from '@/shared/ui/Checkbox';
import { EmptyState } from '@/shared/ui/EmptyState';
import { ErrorPanel } from '@/shared/ui/ErrorPanel';
import { Spinner } from '@/shared/ui/Spinner';
import { useEnv, useEnvDelete, useEnvPathSet, useEnvSet } from '../../api/system';
import type { EnvVar } from '../../api/system.schema';

const statCard =
  'flex items-baseline gap-1.5 rounded-lg border border-border/70 bg-list/30 px-2.5 py-1';

interface Editor {
  name: string;
  value: string;
  expand: boolean;
  isNew: boolean;
}

const samePath = (a: string, b: string) =>
  a.replace(/\\/g, '/').toLowerCase() === b.replace(/\\/g, '/').toLowerCase();

/** A real user environment holds API keys and tokens. Anything that looks like
 * one is masked until the person asks to see it — the page never puts a secret
 * on screen by accident (or into a screenshot). */
const SECRET_NAME = /(key|token|secret|password|passwd|credential|auth)/i;
const isSecret = (name: string) => SECRET_NAME.test(name);

export const EnvPage = () => {
  const { data, isPending, isError, error, refetch, isFetching } = useEnv();
  const setVar = useEnvSet();
  const deleteVar = useEnvDelete();
  const setPath = useEnvPathSet();

  const [pathDraft, setPathDraft] = useState<string[] | null>(null);
  const [newEntry, setNewEntry] = useState('');
  const [editor, setEditor] = useState<Editor | null>(null);
  const [filter, setFilter] = useState('');
  const [revealSecrets, setRevealSecrets] = useState(false);

  useEffect(() => {
    setPathDraft(null);
    setEditor(null);
  }, [data]);

  const entries = pathDraft ?? data?.pathEntries.map((entry) => entry.entry) ?? [];
  const pathDirty =
    pathDraft !== null && pathDraft.join(';').toLowerCase() !== (data?.pathRaw ?? '').toLowerCase();

  const addEntry = () => {
    const value = newEntry.trim();
    if (!value) return;
    if (entries.some((entry) => samePath(entry, value))) {
      toast.error('That folder is already in PATH.');
      return;
    }
    setPathDraft([...entries, value]);
    setNewEntry('');
  };

  const removeEntry = async (entry: string) => {
    const ok = await confirmBulk({
      title: 'Remove from PATH?',
      message: `“${entry}” is removed from your user PATH. Tools installed there stop being found in newly started terminals. Nothing is written until you press Save PATH.`,
      action: 'Remove',
      destructive: true,
    }).catch(() => false);
    if (!ok) return;
    setPathDraft(entries.filter((candidate) => candidate !== entry));
  };

  const submitPath = () => {
    if (!data) return;
    setPath.mutate(
      { entries, expand: data.pathExpandable },
      {
        onSuccess: () => toast.success('PATH saved'),
        onError: (e) => toast.error(e instanceof Error ? e.message : 'Could not save PATH'),
      },
    );
  };

  const submitVar = () => {
    if (!editor) return;
    setVar.mutate(
      { name: editor.name.trim(), value: editor.value, expand: editor.expand },
      {
        onSuccess: () => {
          toast.success(`${editor.name.trim()} saved`);
          setEditor(null);
        },
        onError: (e) => toast.error(e instanceof Error ? e.message : 'Could not save the variable'),
      },
    );
  };

  const removeVar = async (variable: EnvVar) => {
    const ok = await confirmBulk({
      title: `Remove ${variable.name}?`,
      message: `${variable.name} is deleted from your user environment. A snapshot of every user variable is saved first.`,
      action: 'Remove',
      destructive: true,
    }).catch(() => false);
    if (!ok) return;
    deleteVar.mutate(variable.name, {
      onSuccess: () => toast.success(`${variable.name} removed`),
      onError: (e) => toast.error(e instanceof Error ? e.message : 'Could not remove it'),
    });
  };

  const variables = (data?.variables ?? []).filter((variable) =>
    variable.name.toLowerCase().includes(filter.trim().toLowerCase()),
  );

  const allVariables = data?.variables ?? [];
  const missingEntries = (data?.pathEntries ?? []).filter((entry) => !entry.exists).length;
  const expandableCount = allVariables.filter((v) => v.kind === 'expandString').length;
  const protectedCount = allVariables.filter((v) => v.protected).length;

  return (
    <div className="flex h-full flex-col">
      <header className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper/50 px-6 py-4 backdrop-blur-xl">
        <div className="flex min-w-0 items-center gap-3">
          <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-accent-2-soft text-accent-2 shadow-xs">
            <SlidersHorizontal className="h-5 w-5" aria-hidden />
          </span>
          <div className="min-w-0">
            <h1 className="text-lg font-semibold tracking-tight text-fg">Environment</h1>
            <p className="truncate text-sm text-fg-muted">
              Your user variables (<code>HKCU\Environment</code>) · newly started programs pick
              changes up
            </p>
          </div>
        </div>
        <Button variant="secondary" size="sm" onClick={() => void refetch()} disabled={isFetching}>
          <RefreshCw className={cn('h-3.5 w-3.5', isFetching && 'animate-spin')} /> Refresh
        </Button>
      </header>

      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper px-6 py-2.5">
        <dl className="flex flex-wrap items-center gap-1.5">
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              PATH entries
            </dt>
            <dd className="text-sm font-semibold text-fg tabular-nums">{entries.length}</dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Missing
            </dt>
            <dd
              className={cn(
                'text-sm font-semibold tabular-nums',
                missingEntries > 0 ? 'text-warn' : 'text-fg',
              )}
            >
              {missingEntries}
            </dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Variables
            </dt>
            <dd className="text-sm font-semibold text-fg tabular-nums">{allVariables.length}</dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Expandable
            </dt>
            <dd className="text-sm font-semibold text-accent tabular-nums">{expandableCount}</dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Required
            </dt>
            <dd className="text-sm font-semibold text-fg tabular-nums">{protectedCount}</dd>
          </div>
        </dl>
        <p className="hidden text-[11px] text-fg-subtle lg:block">
          User hive only — no administrator prompt, nothing machine-wide.
        </p>
      </div>

      <div className="min-h-0 flex-1 space-y-6 overflow-auto p-6">
        {isPending ? (
          <div className="flex h-40 items-center justify-center">
            <Spinner />
          </div>
        ) : isError ? (
          <ErrorPanel
            error={error}
            fallback="Could not read environment variables"
            onRetry={() => void refetch()}
          />
        ) : (
          <>
            <section className="overflow-hidden rounded-xl border border-border bg-paper shadow-card">
              <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border px-4 py-3">
                <h2 className="text-sm font-semibold text-fg">
                  PATH
                  <span className="ml-2 font-normal text-fg-subtle tabular-nums">
                    {entries.length} entries
                    {data?.pathExpandable ? ' · expands variables' : ''}
                  </span>
                </h2>
                <div className="flex items-center gap-2">
                  <Button
                    variant="secondary"
                    size="sm"
                    disabled={!pathDirty}
                    onClick={() => setPathDraft(null)}
                  >
                    Revert
                  </Button>
                  <Button size="sm" disabled={!pathDirty || setPath.isPending} onClick={submitPath}>
                    <Save className="h-3.5 w-3.5" /> Save PATH
                  </Button>
                </div>
              </div>

              {entries.length === 0 ? (
                <p className="px-4 py-6 text-sm text-fg-muted">
                  PATH is empty for this user — nothing is resolved by name.
                </p>
              ) : (
                <ul>
                  {entries.map((entry) => {
                    const meta = data?.pathEntries.find((candidate) => candidate.entry === entry);
                    return (
                      <li
                        key={entry}
                        className="flex items-center justify-between gap-3 border-b border-border px-4 py-2 transition-colors last:border-0 hover:bg-list/30"
                      >
                        <div className="flex min-w-0 items-center gap-2">
                          <FolderPlus className="h-3.5 w-3.5 shrink-0 text-fg-subtle" />
                          <span className="truncate font-mono text-xs text-fg">{entry}</span>
                          {meta?.expandable && (
                            <span className="shrink-0 rounded-full bg-accent-soft px-2 py-0.5 text-[11px] text-accent">
                              expands
                            </span>
                          )}
                          {meta && !meta.exists && (
                            <span className="flex shrink-0 items-center gap-1 rounded-full bg-warn-soft px-2 py-0.5 text-[11px] text-warn">
                              <TriangleAlert className="h-3 w-3" /> missing
                            </span>
                          )}
                        </div>
                        <Button
                          variant="dangerGhost"
                          size="sm"
                          aria-label={`Remove ${entry} from PATH`}
                          onClick={() => void removeEntry(entry)}
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </Button>
                      </li>
                    );
                  })}
                </ul>
              )}

              <div className="flex flex-wrap items-center gap-2 border-t border-border px-4 py-3">
                <input
                  value={newEntry}
                  onChange={(event) => setNewEntry(event.target.value)}
                  onKeyDown={(event) => event.key === 'Enter' && addEntry()}
                  placeholder="C:\Tools\bin"
                  aria-label="Folder to add to PATH"
                  className="h-8 min-w-0 flex-1 rounded-lg border border-border bg-paper px-3 font-mono text-xs text-fg outline-none focus:border-accent/60 focus-visible:ring-2 focus-visible:ring-accent/40"
                />
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={addEntry}
                  disabled={!newEntry.trim()}
                >
                  <Plus className="h-3.5 w-3.5" /> Add
                </Button>
              </div>
            </section>

            <section className="overflow-hidden rounded-xl border border-border bg-paper shadow-card">
              <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border px-4 py-3">
                <h2 className="text-sm font-semibold text-fg">
                  Variables
                  <span className="ml-2 font-normal text-fg-subtle tabular-nums">
                    {variables.length} of {data?.variables.length ?? 0}
                  </span>
                </h2>
                <div className="flex items-center gap-2">
                  <input
                    value={filter}
                    onChange={(event) => setFilter(event.target.value)}
                    placeholder="Filter"
                    aria-label="Filter variables"
                    className="h-8 w-40 rounded-lg border border-border bg-paper px-3 text-xs text-fg outline-none focus:border-accent/60 focus-visible:ring-2 focus-visible:ring-accent/40"
                  />
                  <div className="flex items-center gap-2 text-xs text-fg-muted">
                    <Checkbox
                      checked={revealSecrets}
                      onChange={setRevealSecrets}
                      ariaLabel="Show values of secret-looking variables"
                    />
                    <span>Show secrets</span>
                  </div>
                  <Button
                    size="sm"
                    variant="secondary"
                    onClick={() => setEditor({ name: '', value: '', expand: false, isNew: true })}
                  >
                    <Plus className="h-3.5 w-3.5" /> New
                  </Button>
                </div>
              </div>

              {variables.length === 0 ? (
                <EmptyState
                  icon={<FolderPlus className="h-6 w-6" />}
                  title={filter ? 'No variable matches that filter' : 'No user variables'}
                  description={
                    filter
                      ? undefined
                      : 'Add one with New — it applies to programs started afterwards.'
                  }
                />
              ) : (
                <ul>
                  {variables.map((variable) => (
                    <li
                      key={variable.name}
                      className="flex flex-wrap items-center justify-between gap-3 border-b border-border px-4 py-2.5 transition-colors last:border-0 hover:bg-list/30"
                    >
                      <div className="min-w-0">
                        <div className="flex items-center gap-2">
                          <span className="text-sm font-medium text-fg">{variable.name}</span>
                          <span className="rounded-full bg-list px-2 py-0.5 text-[11px] text-fg-subtle">
                            {variable.kind === 'expandString' ? 'expandable' : 'string'}
                          </span>
                          {variable.protected && (
                            <span className="rounded-full bg-warn-soft px-2 py-0.5 text-[11px] text-warn">
                              required
                            </span>
                          )}
                        </div>
                        <p className="mt-0.5 max-w-2xl truncate font-mono text-xs text-fg-muted">
                          {variable.value
                            ? isSecret(variable.name) && !revealSecrets
                              ? '••••••••'
                              : variable.value
                            : '—'}
                        </p>
                      </div>
                      <div className="flex items-center gap-2">
                        <Button
                          variant="secondary"
                          size="sm"
                          onClick={() =>
                            setEditor({
                              name: variable.name,
                              value: variable.value,
                              expand: variable.kind === 'expandString',
                              isNew: false,
                            })
                          }
                        >
                          Edit
                        </Button>
                        <Button
                          variant="dangerGhost"
                          size="sm"
                          disabled={variable.protected}
                          aria-label={`Remove ${variable.name}`}
                          onClick={() => void removeVar(variable)}
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </Button>
                      </div>
                    </li>
                  ))}
                </ul>
              )}
            </section>

            {editor && (
              <section className="rounded-xl border border-accent/40 bg-paper p-4 shadow-card">
                <h2 className="text-sm font-semibold text-fg">
                  {editor.isNew ? 'New variable' : `Edit ${editor.name}`}
                </h2>
                <div className="mt-3 space-y-3">
                  <input
                    value={editor.name}
                    readOnly={!editor.isNew}
                    onChange={(event) => setEditor({ ...editor, name: event.target.value })}
                    placeholder="NAME"
                    aria-label="Variable name"
                    className="h-8 w-full max-w-xs rounded-lg border border-border bg-paper px-3 font-mono text-xs text-fg outline-none read-only:opacity-60 focus:border-accent/60 focus-visible:ring-2 focus-visible:ring-accent/40"
                  />
                  <input
                    value={editor.value}
                    onChange={(event) => setEditor({ ...editor, value: event.target.value })}
                    placeholder="value"
                    aria-label="Variable value"
                    className="h-8 w-full rounded-lg border border-border bg-paper px-3 font-mono text-xs text-fg outline-none focus:border-accent/60 focus-visible:ring-2 focus-visible:ring-accent/40"
                  />
                  <div className="flex items-center gap-2 text-xs text-fg-muted">
                    <Checkbox
                      checked={editor.expand}
                      onChange={(expand) => setEditor({ ...editor, expand })}
                      ariaLabel="Expand %VAR% references in this value"
                    />
                    Keep <code className="mx-1">%VAR%</code> expandable (REG_EXPAND_SZ)
                  </div>
                  <div className="flex items-center gap-2">
                    <Button
                      size="sm"
                      disabled={!editor.name.trim() || setVar.isPending}
                      onClick={submitVar}
                    >
                      <Save className="h-3.5 w-3.5" /> Save
                    </Button>
                    <Button variant="ghost" size="sm" onClick={() => setEditor(null)}>
                      Cancel
                    </Button>
                  </div>
                </div>
              </section>
            )}

            <p className="text-xs text-fg-muted">
              Writes go to your user hive only — no administrator prompt, nothing machine-wide. A
              snapshot of every user variable is saved to Nexus&apos;s data folder before each
              change.
            </p>
          </>
        )}
      </div>
    </div>
  );
};
