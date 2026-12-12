import { useEffect, useState, type MouseEvent } from 'react';
import {
  ArrowLeft,
  ArrowRight,
  ArrowUp,
  ChevronDown,
  ChevronUp,
  ClipboardCopy,
  Disc3,
  File as FileIcon,
  Folder,
  FolderOpen,
  FolderPlus,
  FolderSearch,
  HardDrive,
  Home,
  Info,
  Network,
  PanelRight,
  Pencil,
  RefreshCw,
  Search,
  SquareTerminal,
  Trash2,
  Usb,
  ExternalLink,
  type LucideIcon,
} from 'lucide-react';
import { toast } from 'sonner';
import { cn } from '@/shared/lib/cn';
import { formatBytes } from '@/shared/lib/format';
import { IpcError } from '@/shared/tauri';
import { Button } from '@/shared/ui/Button';
import { Checkbox } from '@/shared/ui/Checkbox';
import { Dialog } from '@/shared/ui/Dialog';
import { EmptyState } from '@/shared/ui/EmptyState';
import { ErrorPanel } from '@/shared/ui/ErrorPanel';
import { Spinner } from '@/shared/ui/Spinner';
import {
  openFile,
  openTerminal,
  revealFile,
  useDeleteFile,
  useFileListing,
  useFilePreview,
  useFileProperties,
  useFileSearch,
  useFilesDrives,
  useFilesPlaces,
  useNewFolder,
  useRenameFile,
} from '../../api/files';
import type { FileEntry, LogicalDrive } from '../../api/files.schema';

type SortKey = 'name' | 'modified' | 'type' | 'size';

const DRIVE_ICON: Record<string, LucideIcon> = {
  removable: Usb,
  network: Network,
  cdrom: Disc3,
};

const driveIcon = (drive: LogicalDrive): LucideIcon => DRIVE_ICON[drive.driveType] ?? HardDrive;

const DRIVE_LABEL: Record<string, string> = {
  fixed: 'Local disk',
  removable: 'Removable',
  network: 'Network',
  cdrom: 'Optical',
  ramdisk: 'RAM disk',
  unknown: 'Drive',
};

const rootOf = (drive: LogicalDrive) => `${drive.letter}\\`;

const typeLabel = (entry: FileEntry) =>
  entry.isDir ? 'Folder' : entry.extension ? `${entry.extension.toUpperCase()} file` : 'File';

const dateLabel = (ms: number | null) =>
  ms == null
    ? '—'
    : new Date(ms).toLocaleString('en-US', {
        year: 'numeric',
        month: 'short',
        day: 'numeric',
        hour: 'numeric',
        minute: '2-digit',
      });

/** Turn `C:\Users\me` into clickable crumbs. A drive root is one crumb. */
function crumbs(path: string): { label: string; path: string }[] {
  const parts = path.split('\\').filter(Boolean);
  if (parts.length === 0) return [];
  const out = [{ label: parts[0], path: `${parts[0]}\\` }];
  let current = `${parts[0]}\\`;
  for (const part of parts.slice(1)) {
    current = `${current}${part}\\`;
    out.push({ label: part, path: current });
  }
  return out;
}

/** `C:\\Users\\me\\notes.txt` → `C:\\Users\\me`. Used only by search results. */
const folderOf = (path: string) => {
  const cut = path.lastIndexOf('\\');
  return cut > 2 ? path.slice(0, cut) : path;
};

const DriveRow = ({
  drive,
  active,
  onOpen,
}: {
  drive: LogicalDrive;
  active: boolean;
  onOpen: () => void;
}) => {
  const Icon = driveIcon(drive);
  const used = Math.max(0, drive.totalBytes - drive.freeBytes);
  const percent = drive.totalBytes > 0 ? Math.round((used / drive.totalBytes) * 100) : 0;
  return (
    <button
      type="button"
      onClick={onOpen}
      className={cn(
        'w-full rounded-lg border px-2.5 py-2 text-left transition-colors',
        active
          ? 'border-accent/40 bg-accent-soft/60'
          : 'border-transparent hover:border-border hover:bg-list/40',
      )}
    >
      <div className="flex items-center gap-2">
        <span
          className={cn(
            'flex h-7 w-7 shrink-0 items-center justify-center rounded-md ring-1',
            active
              ? 'bg-accent text-accent-fg ring-accent/30'
              : 'bg-list text-fg-muted ring-border',
          )}
        >
          <Icon className="h-3.5 w-3.5" aria-hidden />
        </span>
        <div className="min-w-0 flex-1">
          <p className="truncate text-xs font-semibold text-fg">
            {drive.letter}
            {drive.label && <span className="ml-1 font-normal text-fg-muted">{drive.label}</span>}
          </p>
          <p className="text-[10px] text-fg-subtle">
            {DRIVE_LABEL[drive.driveType] ?? drive.driveType}
            {!drive.ready && ' · no media'}
          </p>
        </div>
      </div>
      {drive.totalBytes > 0 && drive.ready && (
        <>
          <div className="mt-2 h-1 overflow-hidden rounded-full bg-list">
            <div
              className={cn('h-full rounded-full', percent >= 90 ? 'bg-danger' : 'bg-accent')}
              style={{ width: `${percent}%` }}
            />
          </div>
          <p className="mt-1 text-[10px] text-fg-subtle tabular-nums">
            {formatBytes(drive.freeBytes)} free of {formatBytes(drive.totalBytes)}
          </p>
        </>
      )}
    </button>
  );
};

const SortHeader = ({
  label,
  active,
  dir,
  onClick,
  className,
}: {
  label: string;
  active: boolean;
  dir: 1 | -1;
  onClick: () => void;
  className?: string;
}) => (
  <button
    type="button"
    onClick={onClick}
    className={cn(
      'flex items-center gap-1 text-[10.5px] font-medium tracking-wider uppercase transition-colors',
      active ? 'text-fg' : 'text-fg-subtle hover:text-fg-muted',
      className,
    )}
  >
    {label}
    {active &&
      (dir === 1 ? <ChevronUp className="h-3 w-3" /> : <ChevronDown className="h-3 w-3" />)}
  </button>
);

export const FileBrowserPanel = () => {
  const drives = useFilesDrives();
  const places = useFilesPlaces();
  const [nav, setNav] = useState<{ stack: string[]; index: number }>({ stack: [], index: -1 });
  // Selection is a set so Ctrl/Shift click can gather several items; the
  // anchor remembers where a Shift range started.
  const [selectedPaths, setSelectedPaths] = useState<Set<string>>(() => new Set());
  const [anchorIndex, setAnchorIndex] = useState<number | null>(null);
  const [propertiesPath, setPropertiesPath] = useState<string | null>(null);
  const [query, setQuery] = useState('');
  const [scope, setScope] = useState<'folder' | 'tree'>('folder');
  const [treeQuery, setTreeQuery] = useState('');
  const [showPreview, setShowPreview] = useState(false);
  const [showHidden, setShowHidden] = useState(false);
  const [sort, setSort] = useState<{ key: SortKey; dir: 1 | -1 }>({ key: 'name', dir: 1 });
  const [dialog, setDialog] = useState<'new-folder' | 'rename' | null>(null);
  const [draft, setDraft] = useState('');

  const path = nav.index >= 0 ? nav.stack[nav.index] : null;
  const listing = useFileListing(path);
  const properties = useFileProperties(propertiesPath);
  const treeSearch = useFileSearch(
    scope === 'tree' ? (listing.data?.path ?? path) : null,
    treeQuery,
    showHidden,
  );
  const createFolder = useNewFolder();
  const rename = useRenameFile();
  const remove = useDeleteFile();

  // Wait for a pause in typing before walking the tree; a search per keypress
  // would start a scan that the next keypress makes useless.
  useEffect(() => {
    if (scope !== 'tree') return;
    const id = window.setTimeout(() => setTreeQuery(query.trim()), 350);
    return () => window.clearTimeout(id);
  }, [query, scope]);

  const clearSelection = () => {
    setSelectedPaths(new Set());
    setAnchorIndex(null);
  };

  // Seed the browser with the first ready drive once the drive list lands, so
  // the page opens on a real folder instead of an empty pane.
  useEffect(() => {
    if (path) return;
    const first = drives.data?.find((drive) => drive.ready) ?? drives.data?.[0];
    if (!first) return;
    setNav({ stack: [rootOf(first)], index: 0 });
  }, [drives.data, path]);

  const navigate = (next: string) => {
    setNav((prev) => {
      const base = prev.index >= 0 ? prev.stack.slice(0, prev.index + 1) : [];
      if (base[base.length - 1] === next) return prev;
      const stack = [...base, next];
      return { stack, index: stack.length - 1 };
    });
    clearSelection();
    setQuery('');
  };

  const goBack = () => {
    if (nav.index <= 0) return;
    setNav({ stack: nav.stack, index: nav.index - 1 });
    clearSelection();
    setQuery('');
  };

  const goForward = () => {
    if (nav.index >= nav.stack.length - 1) return;
    setNav({ stack: nav.stack, index: nav.index + 1 });
    clearSelection();
    setQuery('');
  };

  const entries = listing.data?.entries ?? [];
  const needle = query.trim().toLowerCase();
  const treeMode = scope === 'tree';
  const source = treeMode ? (treeSearch.data?.matches ?? []) : entries;
  const rows = source
    .filter((entry) => (treeMode ? true : showHidden ? true : !entry.hidden && !entry.system))
    .filter((entry) => treeMode || !needle || entry.name.toLowerCase().includes(needle))
    .sort((a, b) => {
      if (a.isDir !== b.isDir) return a.isDir ? -1 : 1;
      switch (sort.key) {
        case 'modified':
          return ((a.modifiedMs ?? 0) - (b.modifiedMs ?? 0)) * sort.dir;
        case 'type':
          return typeLabel(a).localeCompare(typeLabel(b)) * sort.dir;
        case 'size':
          return (a.sizeBytes - b.sizeBytes) * sort.dir;
        default:
          return (
            a.name.localeCompare(b.name, undefined, { numeric: true, sensitivity: 'base' }) *
            sort.dir
          );
      }
    });

  // One selected item drives the single-item actions; several are allowed only
  // for copy-path and delete.
  const selectedEntries = rows.filter((entry) => selectedPaths.has(entry.path));
  const selected = selectedEntries.length === 1 ? selectedEntries[0] : null;
  const previewPath = showPreview && selected && !selected.isDir ? selected.path : null;
  const preview = useFilePreview(previewPath);

  const selectRow = (entry: FileEntry, index: number, event: MouseEvent) => {
    setSelectedPaths((prev) => {
      const next = new Set(prev);
      if (event.shiftKey && anchorIndex !== null) {
        const [from, to] = anchorIndex <= index ? [anchorIndex, index] : [index, anchorIndex];
        if (!event.ctrlKey) next.clear();
        for (const row of rows.slice(from, to + 1)) next.add(row.path);
      } else if (event.ctrlKey) {
        if (next.has(entry.path)) next.delete(entry.path);
        else next.add(entry.path);
      } else {
        next.clear();
        next.add(entry.path);
      }
      return next;
    });
    setAnchorIndex(index);
  };

  const currentDrive = drives.data?.find(
    (drive) => drive.letter.toLowerCase() === path?.slice(0, 2).toLowerCase(),
  );

  const toggleSort = (key: SortKey) =>
    setSort((prev) => (prev.key === key ? { key, dir: prev.dir === 1 ? -1 : 1 } : { key, dir: 1 }));

  const activate = (entry: FileEntry) => {
    if (entry.isDir) {
      navigate(entry.path);
      return;
    }
    openFile(entry.path).catch((error) =>
      toast.error(error instanceof Error ? error.message : 'Could not open that file'),
    );
  };

  const openSelected = () => {
    if (selected) activate(selected);
  };

  const revealSelected = () => {
    if (!selected) return;
    revealFile(selected.path).catch((error) =>
      toast.error(error instanceof Error ? error.message : 'Could not open Explorer'),
    );
  };

  const startRename = () => {
    if (!selected) return;
    setDraft(selected.name);
    setDialog('rename');
  };

  const submitDialog = () => {
    const name = draft.trim();
    if (!name) return;
    if (dialog === 'new-folder') {
      if (!listing.data) return;
      createFolder.mutate(
        { parent: listing.data.path, name },
        {
          onSuccess: (entry) => {
            toast.success(`Created “${entry.name}”`);
            setDialog(null);
            setDraft('');
            setSelectedPaths(new Set([entry.path]));
            setAnchorIndex(null);
          },
          onError: (error) =>
            toast.error(error instanceof Error ? error.message : 'Could not create the folder'),
        },
      );
    } else if (dialog === 'rename' && selected) {
      rename.mutate(
        { path: selected.path, newName: name },
        {
          onSuccess: (entry) => {
            toast.success(`Renamed to “${entry.name}”`);
            setDialog(null);
            setDraft('');
            setSelectedPaths(new Set([entry.path]));
            setAnchorIndex(null);
          },
          onError: (error) =>
            toast.error(error instanceof Error ? error.message : 'Could not rename it'),
        },
      );
    }
  };

  const deleteSelected = () => {
    if (selectedEntries.length === 0) return;
    const paths = selectedEntries.map((entry) => entry.path);
    remove.mutate(paths, {
      onSuccess: (moved) => {
        toast.success(
          moved === 1
            ? 'Moved 1 item to the Recycle Bin'
            : `Moved ${moved} items to the Recycle Bin`,
        );
        clearSelection();
      },
      onError: (error) => {
        if (error instanceof IpcError && error.kind === 'cancelled') return;
        toast.error(error instanceof Error ? error.message : 'Could not delete the selection');
      },
    });
  };

  const copySelectedPaths = () => {
    if (selectedEntries.length === 0) return;
    const text = selectedEntries.map((entry) => entry.path).join('\n');
    void navigator.clipboard.writeText(text).then(
      () =>
        toast.success(
          selectedEntries.length === 1 ? 'Path copied' : `${selectedEntries.length} paths copied`,
        ),
      () => toast.error('Could not copy the path to the clipboard'),
    );
  };

  const openTerminalHere = () => {
    const folder = listing.data?.path ?? path;
    if (!folder) return;
    openTerminal(folder).catch((error) =>
      toast.error(error instanceof Error ? error.message : 'Could not open PowerShell'),
    );
  };

  const pending = listing.isPending && !listing.data;
  const busy = createFolder.isPending || rename.isPending || remove.isPending;
  const dialogBusy = dialog === 'new-folder' ? createFolder.isPending : rename.isPending;
  const dialogError =
    dialog === 'new-folder' ? createFolder.error : dialog === 'rename' ? rename.error : null;
  const parentPath = listing.data?.parent ?? null;

  // Shortcuts mirror Explorer: Enter opens, F2 renames, Delete recycles,
  // Backspace goes up. Typing in the filter or a dialog is never intercepted.
  const handleKeyDown = (event: globalThis.KeyboardEvent) => {
    const target = event.target as HTMLElement | null;
    if (target?.closest('input, textarea, select, [contenteditable="true"], [role="dialog"]')) {
      return;
    }
    if (event.key === 'Enter' && selected) {
      event.preventDefault();
      activate(selected);
    } else if (event.key === 'F2' && selected) {
      event.preventDefault();
      startRename();
    } else if (event.key === 'Delete' && selectedEntries.length > 0) {
      event.preventDefault();
      deleteSelected();
    } else if (event.key === 'Backspace' && parentPath) {
      event.preventDefault();
      navigate(parentPath);
    }
  };

  // A window listener keeps the shortcuts working wherever focus sits on the
  // page; it is re-bound each render so it always sees the current selection.
  useEffect(() => {
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  });

  // Explorer may have changed a folder while Nexus was in the background, so
  // every return of focus re-reads the current view instead of trusting a
  // minutes-old cache. Re-bound each render to see the current query objects.
  useEffect(() => {
    const refresh = () => {
      void listing.refetch();
      void drives.refetch();
      void places.refetch();
      if (treeMode) void treeSearch.refetch();
    };
    window.addEventListener('focus', refresh);
    return () => window.removeEventListener('focus', refresh);
  });

  return (
    <div className="flex min-h-0 flex-1">
      <aside className="flex w-60 shrink-0 flex-col border-r border-border bg-paper/40">
        <div className="border-b border-border p-2">
          <p className="px-1 py-1 text-[10.5px] font-medium tracking-wider text-fg-subtle uppercase">
            Quick access
          </p>
          {places.isPending ? (
            <div className="flex h-10 items-center justify-center">
              <Spinner className="h-3.5 w-3.5" />
            </div>
          ) : (
            (places.data ?? []).map((place) => {
              const Icon = place.id === 'home' ? Home : Folder;
              const active =
                (listing.data?.path ?? path ?? '').toLowerCase() === place.path.toLowerCase();
              return (
                <button
                  key={place.id}
                  type="button"
                  onClick={() => navigate(place.path)}
                  title={place.path}
                  className={cn(
                    'flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-xs transition-colors',
                    active
                      ? 'bg-accent-soft text-fg'
                      : 'text-fg-muted hover:bg-list/40 hover:text-fg',
                  )}
                >
                  <Icon className="h-3.5 w-3.5 shrink-0" />
                  <span className="truncate">{place.label}</span>
                </button>
              );
            })
          )}
        </div>
        <div className="flex items-center justify-between border-b border-border px-3 py-2">
          <span className="text-[10.5px] font-medium tracking-wider text-fg-subtle uppercase">
            Drives
          </span>
          <Button
            variant="ghost"
            size="icon"
            aria-label="Refresh drives"
            onClick={() => void drives.refetch()}
            disabled={drives.isFetching}
          >
            <RefreshCw className={cn('h-3.5 w-3.5', drives.isFetching && 'animate-spin')} />
          </Button>
        </div>
        <div className="min-h-0 flex-1 space-y-1 overflow-auto p-2">
          {drives.isPending ? (
            <div className="flex h-24 items-center justify-center">
              <Spinner />
            </div>
          ) : drives.isError ? (
            <p className="px-2 py-3 text-xs text-danger">
              {drives.error instanceof Error ? drives.error.message : 'Could not list drives'}
            </p>
          ) : (drives.data ?? []).length === 0 ? (
            <p className="px-2 py-3 text-xs text-fg-muted">No drives reported by Windows.</p>
          ) : (
            (drives.data ?? []).map((drive) => (
              <DriveRow
                key={drive.letter}
                drive={drive}
                active={currentDrive?.letter === drive.letter}
                onOpen={() => navigate(rootOf(drive))}
              />
            ))
          )}
        </div>
      </aside>

      <section className="flex min-w-0 flex-1 flex-col">
        <div className="flex flex-wrap items-center gap-2 border-b border-border bg-paper px-4 py-2">
          <div className="flex items-center gap-1">
            <Button
              variant="ghost"
              size="icon"
              aria-label="Back"
              onClick={goBack}
              disabled={nav.index <= 0}
            >
              <ArrowLeft className="h-4 w-4" />
            </Button>
            <Button
              variant="ghost"
              size="icon"
              aria-label="Forward"
              onClick={goForward}
              disabled={nav.index >= nav.stack.length - 1}
            >
              <ArrowRight className="h-4 w-4" />
            </Button>
            <Button
              variant="ghost"
              size="icon"
              aria-label="Up one folder"
              onClick={() => parentPath && navigate(parentPath)}
              disabled={!parentPath}
            >
              <ArrowUp className="h-4 w-4" />
            </Button>
            <Button
              variant="ghost"
              size="icon"
              aria-label="Refresh folder"
              onClick={() => void listing.refetch()}
              disabled={listing.isFetching}
            >
              <RefreshCw className={cn('h-4 w-4', listing.isFetching && 'animate-spin')} />
            </Button>
          </div>

          <nav aria-label="Breadcrumb" className="flex min-w-0 flex-1 items-center gap-1">
            {crumbs(listing.data?.path ?? path ?? '').map((crumb, index, all) => (
              <span key={crumb.path} className="flex min-w-0 items-center gap-1">
                {index > 0 && <span className="text-fg-subtle">/</span>}
                <button
                  type="button"
                  onClick={() => navigate(crumb.path)}
                  className={cn(
                    'max-w-40 truncate rounded px-1.5 py-0.5 text-xs transition-colors hover:bg-list',
                    index === all.length - 1 ? 'font-medium text-fg' : 'text-fg-muted',
                  )}
                  title={crumb.path}
                >
                  {crumb.label}
                </button>
              </span>
            ))}
          </nav>

          <div className="flex items-center gap-1.5">
            <label className="flex h-8 items-center gap-2 rounded-md border border-border bg-canvas px-2.5 focus-within:border-accent/60">
              <Search className="h-3.5 w-3.5 shrink-0 text-fg-subtle" />
              <input
                value={query}
                onChange={(event) => setQuery(event.target.value)}
                placeholder={treeMode ? 'Search all subfolders' : 'Filter this folder'}
                aria-label={treeMode ? 'Search every subfolder' : 'Filter files in this folder'}
                className="w-44 bg-transparent text-sm text-fg outline-none placeholder:text-fg-subtle"
              />
            </label>
            <Button
              variant="secondary"
              size="sm"
              onClick={() => setScope(treeMode ? 'folder' : 'tree')}
              aria-pressed={treeMode}
              title={
                treeMode
                  ? 'Search only the folder you are viewing'
                  : 'Search the current folder and every subfolder'
              }
            >
              <FolderSearch className="h-3.5 w-3.5" />
              {treeMode ? 'Subfolders' : 'This folder'}
            </Button>
          </div>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-border bg-paper/60 px-4 py-2">
          <div className="flex flex-wrap items-center gap-1.5">
            <Button
              variant="secondary"
              size="sm"
              onClick={() => {
                setDraft('');
                setDialog('new-folder');
              }}
              disabled={!listing.data || busy}
            >
              <FolderPlus className="h-3.5 w-3.5" /> New folder
            </Button>
            <Button
              variant="secondary"
              size="sm"
              onClick={startRename}
              disabled={!selected || busy}
            >
              <Pencil className="h-3.5 w-3.5" /> Rename
            </Button>
            <Button
              variant="secondary"
              size="sm"
              onClick={openSelected}
              disabled={!selected || busy}
            >
              {selected?.isDir ? (
                <FolderOpen className="h-3.5 w-3.5" />
              ) : (
                <ExternalLink className="h-3.5 w-3.5" />
              )}
              Open
            </Button>
            <Button
              variant="secondary"
              size="sm"
              onClick={revealSelected}
              disabled={!selected || busy}
            >
              <FolderOpen className="h-3.5 w-3.5" /> Show in Explorer
            </Button>
            <Button
              variant="secondary"
              size="sm"
              onClick={copySelectedPaths}
              disabled={selectedEntries.length === 0}
            >
              <ClipboardCopy className="h-3.5 w-3.5" /> Copy path
            </Button>
            <Button
              variant="secondary"
              size="sm"
              onClick={() => selected && setPropertiesPath(selected.path)}
              disabled={!selected}
            >
              <Info className="h-3.5 w-3.5" /> Properties
            </Button>
            <Button
              variant="secondary"
              size="sm"
              onClick={() => setShowPreview((value) => !value)}
              aria-pressed={showPreview}
              title="Show or hide the preview pane"
            >
              <PanelRight className="h-3.5 w-3.5" /> Preview
            </Button>
            <Button
              variant="secondary"
              size="sm"
              onClick={openTerminalHere}
              disabled={!listing.data || busy}
              title="Open PowerShell in this folder"
            >
              <SquareTerminal className="h-3.5 w-3.5" /> PowerShell
            </Button>
            <Button
              variant="danger"
              size="sm"
              onClick={deleteSelected}
              disabled={selectedEntries.length === 0 || busy}
            >
              <Trash2 className="h-3.5 w-3.5" />
              {selectedEntries.length > 1 ? `Delete (${selectedEntries.length})` : 'Delete'}
            </Button>
          </div>
          <label className="flex items-center gap-2 text-[11px] text-fg-muted">
            <Checkbox
              checked={showHidden}
              onChange={setShowHidden}
              ariaLabel="Show hidden and system files"
            />
            Show hidden
            {listing.data && listing.data.hiddenCount > 0 && (
              <span className="text-fg-subtle">({listing.data.hiddenCount})</span>
            )}
          </label>
        </div>

        <div className="min-h-0 flex-1 overflow-auto">
          {pending || (treeMode && treeQuery.length >= 2 && treeSearch.isPending) ? (
            <div className="flex h-40 items-center justify-center">
              <Spinner />
            </div>
          ) : treeMode ? (
            treeSearch.isError ? (
              <div className="p-4">
                <ErrorPanel
                  error={treeSearch.error}
                  fallback="Could not search these folders"
                  onRetry={() => void treeSearch.refetch()}
                />
              </div>
            ) : rows.length === 0 ? (
              <EmptyState
                icon={<FolderSearch className="h-8 w-8" />}
                title={treeQuery.length < 2 ? 'Search this folder tree' : 'No matching files'}
                description={
                  treeQuery.length < 2
                    ? 'Type at least 2 characters. The search includes every subfolder.'
                    : treeSearch.data?.truncated
                      ? 'The search stopped at the safe limit. Type more of the name to narrow it.'
                      : `Nothing under this folder matches “${treeQuery}”.`
                }
              />
            ) : null
          ) : listing.isError ? (
            <div className="p-4">
              <ErrorPanel
                error={listing.error}
                fallback="Could not read this folder"
                onRetry={() => void listing.refetch()}
              />
            </div>
          ) : rows.length === 0 ? (
            <EmptyState
              icon={<Folder className="h-8 w-8" />}
              title={needle ? 'No matching items' : 'This folder is empty'}
              description={
                needle
                  ? `Nothing in this folder matches “${query.trim()}”.`
                  : listing.data?.truncated
                    ? 'The listing stopped at the safe limit.'
                    : 'Create a folder here, or browse to another drive.'
              }
            />
          ) : (
            <table className="w-full border-collapse text-sm">
              <thead className="sticky top-0 z-10 bg-paper">
                <tr className="border-b border-border">
                  <th className="px-4 py-2 text-left">
                    <SortHeader
                      label="Name"
                      active={sort.key === 'name'}
                      dir={sort.dir}
                      onClick={() => toggleSort('name')}
                    />
                  </th>
                  {treeMode && (
                    <th className="w-56 px-4 py-2 text-left text-[10.5px] font-medium tracking-wider text-fg-subtle uppercase">
                      Folder
                    </th>
                  )}
                  <th className="w-52 px-4 py-2 text-left">
                    <SortHeader
                      label="Date modified"
                      active={sort.key === 'modified'}
                      dir={sort.dir}
                      onClick={() => toggleSort('modified')}
                    />
                  </th>
                  <th className="w-32 px-4 py-2 text-left">
                    <SortHeader
                      label="Type"
                      active={sort.key === 'type'}
                      dir={sort.dir}
                      onClick={() => toggleSort('type')}
                    />
                  </th>
                  <th className="w-24 px-4 py-2 text-right">
                    <SortHeader
                      label="Size"
                      active={sort.key === 'size'}
                      dir={sort.dir}
                      onClick={() => toggleSort('size')}
                      className="ml-auto"
                    />
                  </th>
                </tr>
              </thead>
              <tbody>
                {rows.map((entry, index) => (
                  <tr
                    key={entry.path}
                    tabIndex={0}
                    aria-selected={selectedPaths.has(entry.path)}
                    onClick={(event) => selectRow(entry, index, event)}
                    onDoubleClick={() => activate(entry)}
                    onKeyDown={(event) => {
                      if (event.key === 'Enter') activate(entry);
                    }}
                    className={cn(
                      'cursor-default border-b border-border/60 transition-colors last:border-0 focus:outline-none',
                      selectedPaths.has(entry.path)
                        ? 'bg-accent-soft text-fg'
                        : 'hover:bg-list/30 focus:bg-list/40',
                    )}
                  >
                    <td className="px-4 py-1.5">
                      <div className="flex min-w-0 items-center gap-2">
                        <span
                          className={cn('shrink-0', entry.isDir ? 'text-accent' : 'text-fg-subtle')}
                        >
                          {entry.isDir ? (
                            <Folder className="h-4 w-4" />
                          ) : (
                            <FileIcon className="h-4 w-4" />
                          )}
                        </span>
                        <span className="truncate text-fg" title={entry.path}>
                          {entry.name}
                        </span>
                        {entry.readonly && (
                          <span className="rounded bg-list px-1.5 py-0.5 text-[10px] text-fg-subtle">
                            read-only
                          </span>
                        )}
                        {(entry.hidden || entry.system) && showHidden && (
                          <span className="rounded bg-list px-1.5 py-0.5 text-[10px] text-fg-subtle">
                            {entry.system ? 'system' : 'hidden'}
                          </span>
                        )}
                      </div>
                    </td>
                    {treeMode && (
                      <td
                        className="max-w-56 truncate px-4 py-1.5 text-xs text-fg-subtle"
                        title={folderOf(entry.path)}
                      >
                        {folderOf(entry.path)}
                      </td>
                    )}
                    <td className="px-4 py-1.5 text-xs text-fg-muted tabular-nums">
                      {dateLabel(entry.modifiedMs)}
                    </td>
                    <td className="px-4 py-1.5 text-xs text-fg-muted">{typeLabel(entry)}</td>
                    <td className="px-4 py-1.5 text-right text-xs text-fg-muted tabular-nums">
                      {entry.isDir ? '—' : formatBytes(entry.sizeBytes)}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>

        <footer className="flex flex-wrap items-center justify-between gap-2 border-t border-border bg-paper px-4 py-1.5 text-[11px] text-fg-subtle">
          <span className="tabular-nums">
            {rows.length} {treeMode ? 'match' : 'item'}
            {rows.length === 1 ? '' : treeMode ? 'es' : 's'}
            {!treeMode && needle && ` of ${entries.length}`}
            {treeMode && treeSearch.data && ` · ${treeSearch.data.scanned} entries scanned`}
            {!treeMode && listing.data?.truncated && ' · listing stopped at the safe limit'}
            {treeMode && treeSearch.data?.truncated && ' · search stopped at the safe limit'}
          </span>
          <span className="truncate">
            {selectedEntries.length > 1
              ? `${selectedEntries.length} selected`
              : selected
                ? `${selected.name} · ${selected.isDir ? 'Folder' : formatBytes(selected.sizeBytes)}`
                : (path ?? '')}
          </span>
        </footer>
      </section>

      {showPreview && (
        <aside
          className="flex w-80 shrink-0 flex-col border-l border-border bg-paper/40"
          aria-label="Preview"
        >
          <div className="flex items-center justify-between border-b border-border px-3 py-2">
            <span className="text-[10.5px] font-medium tracking-wider text-fg-subtle uppercase">
              Preview
            </span>
            <Button
              variant="ghost"
              size="icon"
              aria-label="Close preview"
              onClick={() => setShowPreview(false)}
            >
              <PanelRight className="h-3.5 w-3.5" />
            </Button>
          </div>
          <div className="min-h-0 flex-1 overflow-auto p-3">
            {!selected ? (
              <p className="text-xs text-fg-muted">Select a file to see it here.</p>
            ) : selected.isDir ? (
              <p className="text-xs text-fg-muted">
                “{selected.name}” is a folder. Select a file to preview its contents.
              </p>
            ) : preview.isPending ? (
              <div className="flex h-24 items-center justify-center">
                <Spinner />
              </div>
            ) : preview.isError ? (
              <p className="text-xs text-danger">
                {preview.error instanceof Error
                  ? preview.error.message
                  : 'Could not load the preview'}
              </p>
            ) : preview.data?.kind === 'image' && preview.data.data ? (
              <img
                src={preview.data.data}
                alt={selected.name}
                className="w-full rounded-md border border-border bg-canvas"
              />
            ) : preview.data?.kind === 'text' ? (
              <div className="space-y-2">
                <pre className="font-mono text-[11px] leading-relaxed break-words whitespace-pre-wrap text-fg">
                  {preview.data.text}
                </pre>
                {preview.data.truncated && (
                  <p className="text-[10.5px] text-fg-subtle">Showing the first 256 KB.</p>
                )}
              </div>
            ) : (
              <p className="text-xs text-fg-muted">
                {preview.data?.reason ?? 'Preview is not available.'}
              </p>
            )}
          </div>
        </aside>
      )}

      <Dialog
        open={propertiesPath !== null}
        onOpenChange={(open) => {
          if (!open) setPropertiesPath(null);
        }}
        title="Properties"
        description={propertiesPath ?? undefined}
      >
        {properties.isPending ? (
          <div className="flex h-24 items-center justify-center">
            <Spinner />
          </div>
        ) : properties.isError ? (
          <ErrorPanel
            error={properties.error}
            fallback="Could not read the properties"
            onRetry={() => void properties.refetch()}
          />
        ) : properties.data ? (
          <dl className="grid grid-cols-[8rem_1fr] gap-x-4 gap-y-2 text-sm">
            {[
              ['Name', properties.data.name],
              [
                'Type',
                properties.data.isDir
                  ? 'Folder'
                  : properties.data.extension
                    ? `${properties.data.extension.toUpperCase()} file`
                    : 'File',
              ],
              ['Location', properties.data.parent ?? '—'],
              [
                'Size',
                properties.data.isDir
                  ? 'Not measured for folders'
                  : formatBytes(properties.data.sizeBytes),
              ],
              ['Created', dateLabel(properties.data.createdMs)],
              ['Modified', dateLabel(properties.data.modifiedMs)],
              ['Accessed', dateLabel(properties.data.accessedMs)],
              [
                'Attributes',
                [
                  properties.data.hidden ? 'Hidden' : null,
                  properties.data.system ? 'System' : null,
                  properties.data.readonly ? 'Read-only' : null,
                ]
                  .filter(Boolean)
                  .join(', ') || 'Normal',
              ],
            ].map(([label, value]) => (
              <div key={label} className="contents">
                <dt className="text-fg-muted">{label}</dt>
                <dd className="min-w-0 break-words text-fg">{value}</dd>
              </div>
            ))}
          </dl>
        ) : null}
      </Dialog>

      <Dialog
        open={dialog !== null}
        onOpenChange={(open) => {
          if (open) return;
          setDialog(null);
          setDraft('');
          createFolder.reset();
          rename.reset();
        }}
        title={dialog === 'rename' ? 'Rename' : 'New folder'}
        description={
          dialog === 'rename'
            ? 'The item keeps its contents; only its name changes.'
            : 'Created inside the folder you are viewing.'
        }
      >
        <form
          className="space-y-3"
          onSubmit={(event) => {
            event.preventDefault();
            submitDialog();
          }}
        >
          <label className="block space-y-1">
            <span className="text-xs font-medium text-fg-muted">Name</span>
            <input
              value={draft}
              onChange={(event) => setDraft(event.target.value)}
              spellCheck={false}
              placeholder={dialog === 'rename' ? 'New name' : 'New folder'}
              className="h-9 w-full rounded-md border border-border bg-canvas px-3 text-sm text-fg placeholder:text-fg-subtle focus:ring-2 focus:ring-accent focus:outline-none"
            />
            <span className="block text-[11px] text-fg-subtle">
              Windows names cannot contain {'< > : " / \\ | ? *'}.
            </span>
          </label>

          {dialogError && (
            <p className="rounded-lg border border-danger/30 bg-danger-soft px-3 py-2 text-xs text-danger">
              {dialogError instanceof Error ? dialogError.message : 'Could not save the name.'}
            </p>
          )}

          <div className="flex justify-end gap-2">
            <Button
              variant="secondary"
              size="sm"
              onClick={() => {
                setDialog(null);
                setDraft('');
              }}
            >
              Cancel
            </Button>
            <Button type="submit" size="sm" disabled={!draft.trim() || dialogBusy}>
              {dialogBusy ? (
                <Spinner className="h-3.5 w-3.5" />
              ) : (
                <FolderPlus className="h-3.5 w-3.5" />
              )}
              {dialog === 'rename' ? 'Rename' : 'Create'}
            </Button>
          </div>
        </form>
      </Dialog>

      <output className="sr-only">
        {listing.isFetching ? 'Loading folder' : `${rows.length} items`}
      </output>
    </div>
  );
};
