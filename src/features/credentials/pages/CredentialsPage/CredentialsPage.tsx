import { useState } from 'react';
import {
  Clock3,
  Download,
  History,
  KeyRound,
  Plus,
  Search,
  ShieldCheck,
  Tags,
  Upload,
  Wand2,
} from 'lucide-react';
import { toast } from 'sonner';
import { cn } from '@/shared/lib/cn';
import { formatRelative } from '@/shared/lib/format';
import { Button } from '@/shared/ui/Button';
import { EmptyState } from '@/shared/ui/EmptyState';
import { ErrorPanel } from '@/shared/ui/ErrorPanel';
import { Spinner } from '@/shared/ui/Spinner';
import type { Credential } from '../../api/credential.schema';
import {
  useCredentials,
  useDeleteCredential,
  useExportVault,
  useImportVault,
  useSaveCredential,
} from '../../api/useCredentials';
import { CredentialEditor } from '../../components/CredentialEditor';
import { CredentialRow } from '../../components/CredentialRow';
import { PasswordGenerator } from '../../components/PasswordGenerator';
import { PassphraseDialog, type VaultTransferMode } from '../../components/PassphraseDialog';

const errorText = (error: unknown) =>
  error instanceof Error ? error.message : 'The command failed';

const isCancelled = (error: unknown) => /cancel/i.test(errorText(error));

const tagChip = (active: boolean) =>
  cn(
    'rounded-full px-2.5 py-1 text-[11px] font-medium transition-colors',
    active
      ? 'bg-accent text-accent-fg shadow-xs'
      : 'bg-list text-fg-muted hover:bg-list/70 hover:text-fg',
  );

const statCard = 'rounded-lg border border-border/70 bg-list/30 px-3 py-2';

/** Vault: every login in one list. Metadata lives in `credentials.json`,
 * passwords in the Windows credential vault; nothing secret is listed, and a
 * reveal or copy is the only thing that fetches one. */
export const CredentialsPage = () => {
  const credentials = useCredentials();
  const save = useSaveCredential();
  const remove = useDeleteCredential();
  const exportVault = useExportVault();
  const importVault = useImportVault();

  const [query, setQuery] = useState('');
  const [activeTag, setActiveTag] = useState<string | null>(null);
  const [editing, setEditing] = useState<Credential | 'new' | null>(null);
  const [deletingId, setDeletingId] = useState<string | null>(null);
  const [generatorOpen, setGeneratorOpen] = useState(false);
  const [transfer, setTransfer] = useState<VaultTransferMode | null>(null);

  const rows = credentials.data ?? [];
  const tags = [...new Set(rows.flatMap((row) => row.tags))].sort((a, b) => a.localeCompare(b));
  const needle = query.trim().toLowerCase();
  const visible = rows.filter((row) => {
    if (activeTag && !row.tags.some((tag) => tag.toLowerCase() === activeTag.toLowerCase())) {
      return false;
    }
    if (!needle) return true;
    return [row.title, row.username, row.url ?? '', row.notes ?? '', ...row.tags].some((value) =>
      value.toLowerCase().includes(needle),
    );
  });

  const protectedCount = rows.filter((row) => row.hasPassword).length;
  const protectedRatio = rows.length > 0 ? (protectedCount / rows.length) * 100 : 0;
  const filtering = query.trim().length > 0 || activeTag !== null;
  const recent = [...rows].sort((a, b) => b.updatedMs - a.updatedMs).slice(0, 5);

  const clearFilters = () => {
    setQuery('');
    setActiveTag(null);
  };

  const runDelete = (credential: Credential) => {
    setDeletingId(credential.id);
    remove.mutate(credential.id, {
      onSuccess: () => toast.success(`Deleted ${credential.title}`),
      onError: (error) => {
        if (!isCancelled(error)) toast.error(errorText(error));
      },
      onSettled: () => setDeletingId(null),
    });
  };

  const runTransfer = (passphrase: string) => {
    if (transfer === 'export') {
      exportVault.mutate(passphrase, {
        onSuccess: (path) => {
          setTransfer(null);
          if (path) {
            toast.success('Vault exported', { description: path });
          }
        },
        onError: (error) => toast.error(errorText(error)),
      });
      return;
    }
    importVault.mutate(passphrase, {
      onSuccess: (summary) => {
        setTransfer(null);
        if (!summary) return;
        toast.success(
          summary.imported === 0 ? 'Nothing new to import' : `Imported ${summary.imported} entries`,
          {
            description:
              summary.skipped > 0
                ? `${summary.skipped} were skipped because they already exist or were invalid.`
                : undefined,
          },
        );
      },
      onError: (error) => {
        if (!isCancelled(error)) toast.error(errorText(error));
      },
    });
  };

  return (
    <div className="flex h-full flex-col">
      <header className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper/50 px-6 py-4 backdrop-blur-xl">
        <div className="flex min-w-0 items-center gap-3">
          <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-accent-soft text-accent shadow-xs">
            <KeyRound className="h-5 w-5" aria-hidden />
          </span>
          <div className="min-w-0">
            <h1 className="text-lg font-semibold tracking-tight text-fg">Vault</h1>
            <p className="truncate text-sm text-fg-muted">
              {rows.length === 1 ? '1 entry' : `${rows.length} entries`} · passwords stay in the
              Windows credential vault
            </p>
          </div>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <Button variant="secondary" size="sm" onClick={() => setTransfer('import')}>
            <Upload className="h-3.5 w-3.5" />
            Import
          </Button>
          <Button
            variant="secondary"
            size="sm"
            disabled={rows.length === 0}
            onClick={() => setTransfer('export')}
          >
            <Download className="h-3.5 w-3.5" />
            Export
          </Button>
          <Button variant="secondary" size="sm" onClick={() => setGeneratorOpen(true)}>
            <Wand2 className="h-3.5 w-3.5" />
            Generate
          </Button>
          <Button size="sm" onClick={() => setEditing('new')}>
            <Plus className="h-3.5 w-3.5" />
            New entry
          </Button>
        </div>
      </header>

      <div className="min-h-0 flex-1 overflow-auto p-6">
        <div className="grid grid-cols-1 gap-4 xl:grid-cols-[minmax(0,1fr)_320px]">
          <div className="min-w-0 space-y-3">
            <div className="rounded-xl border border-border bg-paper p-3 shadow-card">
              <label className="relative block">
                <Search
                  className="pointer-events-none absolute top-1/2 left-3 h-4 w-4 -translate-y-1/2 text-fg-subtle"
                  aria-hidden
                />
                <input
                  value={query}
                  onChange={(event) => setQuery(event.target.value)}
                  placeholder="Search title, username, URL, notes or tag"
                  aria-label="Search the vault"
                  className="w-full rounded-lg border border-border bg-canvas py-2 pr-3 pl-9 text-sm text-fg outline-none focus-visible:ring-2 focus-visible:ring-accent"
                />
              </label>

              <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
                <button
                  type="button"
                  onClick={() => setActiveTag(null)}
                  className={tagChip(activeTag === null)}
                >
                  All
                </button>
                {tags.map((tag) => (
                  <button
                    key={tag}
                    type="button"
                    onClick={() => setActiveTag(activeTag === tag ? null : tag)}
                    className={tagChip(activeTag === tag)}
                  >
                    {tag}
                  </button>
                ))}
                <span className="ml-auto text-[11px] text-fg-subtle tabular-nums">
                  {filtering
                    ? `${visible.length} of ${rows.length} shown`
                    : `${rows.length} ${rows.length === 1 ? 'entry' : 'entries'}`}
                </span>
                {filtering && (
                  <button
                    type="button"
                    onClick={clearFilters}
                    className="text-[11px] font-medium text-accent hover:underline"
                  >
                    Clear
                  </button>
                )}
              </div>
            </div>

            {credentials.isPending ? (
              <div className="flex items-center gap-2 rounded-xl border border-border bg-paper px-4 py-6 text-sm text-fg-muted">
                <Spinner /> Reading the vault…
              </div>
            ) : credentials.isError ? (
              <ErrorPanel
                error={credentials.error}
                fallback="Could not read the vault"
                onRetry={() => void credentials.refetch()}
              />
            ) : rows.length === 0 ? (
              <div className="rounded-xl border border-border bg-paper">
                <EmptyState
                  icon={<KeyRound className="h-8 w-8" />}
                  title="Nothing saved yet"
                  description="Keep logins, API keys and URLs here. Passwords go to the Windows credential vault, not to a plain file."
                  action={
                    <Button size="sm" onClick={() => setEditing('new')}>
                      <Plus className="h-3.5 w-3.5" />
                      Add your first entry
                    </Button>
                  }
                />
              </div>
            ) : visible.length === 0 ? (
              <div className="rounded-xl border border-border bg-paper">
                <EmptyState
                  icon={<Search className="h-8 w-8" />}
                  title="No entries match"
                  description="Try a different search, or clear the tag filter."
                  action={
                    <Button variant="secondary" size="sm" onClick={clearFilters}>
                      Clear filters
                    </Button>
                  }
                />
              </div>
            ) : (
              <ul className="space-y-2">
                {visible.map((credential) => (
                  <CredentialRow
                    key={credential.id}
                    credential={credential}
                    deleting={deletingId === credential.id}
                    onEdit={() => setEditing(credential)}
                    onDelete={() => runDelete(credential)}
                  />
                ))}
              </ul>
            )}

            <p className="flex items-center gap-1.5 px-1 text-[11px] text-fg-subtle">
              <ShieldCheck className="h-3.5 w-3.5" aria-hidden />
              Nothing secret is listed here — a password is read only when you reveal or copy it.
            </p>
          </div>

          <aside className="space-y-4 xl:sticky xl:top-0 xl:self-start">
            <section className="rounded-xl border border-border bg-paper p-4 shadow-card">
              <h2 className="flex items-center gap-2 text-sm font-semibold text-fg">
                <KeyRound className="h-4 w-4 text-fg-subtle" aria-hidden />
                At a glance
              </h2>
              <dl className="mt-3 grid grid-cols-2 gap-2">
                <div className={statCard}>
                  <dt className="text-[10.5px] font-medium tracking-wider text-fg-subtle uppercase">
                    Entries
                  </dt>
                  <dd className="mt-0.5 text-lg font-semibold text-fg tabular-nums">
                    {rows.length}
                  </dd>
                </div>
                <div className={statCard}>
                  <dt className="text-[10.5px] font-medium tracking-wider text-fg-subtle uppercase">
                    Protected
                  </dt>
                  <dd className="mt-0.5 text-lg font-semibold text-fg tabular-nums">
                    {protectedCount}
                  </dd>
                </div>
                <div className={statCard}>
                  <dt className="text-[10.5px] font-medium tracking-wider text-fg-subtle uppercase">
                    Tags
                  </dt>
                  <dd className="mt-0.5 text-lg font-semibold text-fg tabular-nums">
                    {tags.length}
                  </dd>
                </div>
                <div className={statCard}>
                  <dt className="text-[10.5px] font-medium tracking-wider text-fg-subtle uppercase">
                    Showing
                  </dt>
                  <dd className="mt-0.5 text-lg font-semibold text-fg tabular-nums">
                    {visible.length}
                  </dd>
                </div>
              </dl>
              <div className="mt-3">
                <div className="flex items-center justify-between text-[11px] text-fg-subtle">
                  <span>Passwords stored</span>
                  <span className="tabular-nums">
                    {protectedCount}/{rows.length}
                  </span>
                </div>
                <div
                  className="mt-1 h-1.5 overflow-hidden rounded-full bg-list"
                  role="presentation"
                >
                  <div
                    className="h-full rounded-full bg-linear-to-r from-accent to-accent-2 transition-[width] duration-500"
                    style={{ width: `${protectedRatio}%` }}
                  />
                </div>
              </div>
            </section>

            <section className="rounded-xl border border-border bg-paper p-4 shadow-card">
              <h2 className="flex items-center gap-2 text-sm font-semibold text-fg">
                <History className="h-4 w-4 text-fg-subtle" aria-hidden />
                Recently updated
              </h2>
              {recent.length === 0 ? (
                <p className="mt-2 text-[11.5px] text-fg-subtle">
                  Entries you add or change will show up here.
                </p>
              ) : (
                <ul className="mt-2 space-y-0.5">
                  {recent.map((entry) => (
                    <li key={entry.id}>
                      <button
                        type="button"
                        onClick={() => setEditing(entry)}
                        className="flex w-full items-center justify-between gap-2 rounded-md px-2 py-1.5 text-left transition-colors hover:bg-list focus-visible:ring-2 focus-visible:ring-accent focus-visible:outline-none"
                      >
                        <span className="flex min-w-0 items-center gap-1.5">
                          <span
                            aria-hidden
                            className={cn(
                              'h-1.5 w-1.5 shrink-0 rounded-full',
                              entry.hasPassword ? 'bg-running-dot' : 'bg-warn-dot',
                            )}
                          />
                          <span className="truncate text-[12.5px] text-fg">{entry.title}</span>
                        </span>
                        <span className="shrink-0 text-[10.5px] text-fg-subtle tabular-nums">
                          {formatRelative(entry.updatedMs)}
                        </span>
                      </button>
                    </li>
                  ))}
                </ul>
              )}
            </section>

            <section className="rounded-xl border border-border bg-paper p-4 shadow-card">
              <h2 className="flex items-center gap-2 text-sm font-semibold text-fg">
                <Tags className="h-4 w-4 text-fg-subtle" aria-hidden />
                Storage &amp; safety
              </h2>
              <ul className="mt-2.5 space-y-2 text-[11.5px] leading-snug text-fg-muted">
                <li className="flex gap-2">
                  <ShieldCheck className="mt-0.5 h-3.5 w-3.5 shrink-0 text-running" aria-hidden />
                  Passwords are held by Windows Credential Manager, never written to a plain file.
                </li>
                <li className="flex gap-2">
                  <Clock3 className="mt-0.5 h-3.5 w-3.5 shrink-0 text-accent" aria-hidden />
                  Copied passwords clear from the clipboard after 30 seconds.
                </li>
                <li className="flex gap-2">
                  <KeyRound className="mt-0.5 h-3.5 w-3.5 shrink-0 text-fg-subtle" aria-hidden />
                  Revealed passwords hide themselves after 15 seconds.
                </li>
              </ul>
            </section>
          </aside>
        </div>
      </div>

      {editing && (
        <CredentialEditor
          credential={editing === 'new' ? null : editing}
          pending={save.isPending}
          onCancel={() => setEditing(null)}
          onSave={(input) =>
            save.mutate(input, {
              onSuccess: (saved) => {
                setEditing(null);
                toast.success(`Saved ${saved.title}`);
              },
              onError: (error) => toast.error(errorText(error)),
            })
          }
        />
      )}

      <PasswordGenerator open={generatorOpen} onClose={() => setGeneratorOpen(false)} />

      {transfer && (
        <PassphraseDialog
          mode={transfer}
          pending={exportVault.isPending || importVault.isPending}
          onCancel={() => setTransfer(null)}
          onSubmit={runTransfer}
        />
      )}
    </div>
  );
};
