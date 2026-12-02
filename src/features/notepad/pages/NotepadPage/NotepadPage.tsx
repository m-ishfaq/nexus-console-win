import { useEffect, useRef, useState } from 'react';
import {
  ChevronDown,
  ChevronUp,
  ExternalLink,
  FilePlus2,
  FileText,
  FolderOpen,
  Redo2,
  Save,
  Search,
  Undo2,
  WrapText,
  X,
  ZoomIn,
  ZoomOut,
} from 'lucide-react';
import { toast } from 'sonner';
import { cn } from '@/shared/lib/cn';
import { useAppDispatch, useAppSelector } from '@/shared/state/hooks';
import {
  activateDocument,
  closeDocument,
  contentChanged,
  cycleDocument,
  documentSaved,
  encodingChanged,
  eolChanged,
  findOpenChanged,
  findQueryChanged,
  fontSizeChanged,
  isDirty,
  newDocument,
  openDocument,
  redo,
  replaceQueryChanged,
  undo,
  wordWrapToggled,
  type NotepadDoc,
} from '@/shared/state/notepadSlice';
import { confirmBulk, useAppContext } from '@/shared/tauri';
import { Button } from '@/shared/ui/Button';
import { Spinner } from '@/shared/ui/Spinner';
import { Tooltip } from '@/shared/ui/Tooltip';
import {
  notepadOpen,
  notepadOpenExternal,
  notepadPickFiles,
  notepadPickSavePath,
  notepadSave,
} from '../../api/notepad';

const ENCODINGS = [
  { value: 'utf-8', label: 'UTF-8' },
  { value: 'utf-8-bom', label: 'UTF-8 BOM' },
  { value: 'utf-16le', label: 'UTF-16 LE' },
  { value: 'utf-16be', label: 'UTF-16 BE' },
] as const;

const EOLS = [
  { value: 'crlf', label: 'CRLF (Windows)' },
  { value: 'lf', label: 'LF' },
  { value: 'cr', label: 'CR' },
] as const;

const message = (e: unknown): string => (e instanceof Error ? e.message : 'Something went wrong.');

export const NotepadPage = () => {
  const dispatch = useAppDispatch();
  const { docs, activeId, fontSize, wordWrap, hydrated } = useAppSelector((s) => s.notepad);
  const { data: appContext } = useAppContext();
  const isWindows = appContext?.platform === 'windows';

  const doc: NotepadDoc | undefined = docs.find((d) => d.id === activeId) ?? docs[0];
  const id = doc?.id ?? '';

  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const gutterRef = useRef<HTMLDivElement>(null);
  const findInputRef = useRef<HTMLInputElement>(null);
  const scrollByDoc = useRef(new Map<string, number>());
  const [caret, setCaret] = useState({ line: 1, col: 1 });
  const [busy, setBusy] = useState(false);

  const dirty = doc ? isDirty(doc) : false;
  const lineCount = doc ? doc.content.split('\n').length : 1;
  const matchCount = doc?.findQuery && doc ? doc.content.split(doc.findQuery).length - 1 : 0;
  const saveState = dirty
    ? { label: 'Unsaved changes', chip: 'bg-warn-soft text-warn', dot: 'bg-warn-dot' }
    : doc?.path
      ? { label: 'Saved', chip: 'bg-running-soft text-running', dot: 'bg-running-dot' }
      : {
          label: 'Draft kept on disk',
          chip: 'bg-stopped-soft text-stopped',
          dot: 'bg-stopped-dot',
        };

  // Restore this tab's scroll position when it becomes active again.
  useEffect(() => {
    const ta = textareaRef.current;
    if (!ta) return;
    ta.scrollTop = scrollByDoc.current.get(id) ?? 0;
    if (gutterRef.current) gutterRef.current.scrollTop = ta.scrollTop;
  }, [id]);

  const updateCaret = () => {
    const ta = textareaRef.current;
    if (!ta || !doc) return;
    const before = doc.content.slice(0, ta.selectionStart);
    const line = before.split('\n').length;
    const col = ta.selectionStart - (before.lastIndexOf('\n') + 1) + 1;
    setCaret({ line, col });
  };

  const run = async (work: () => Promise<void>) => {
    setBusy(true);
    try {
      await work();
    } catch (e) {
      toast.error(message(e));
    } finally {
      setBusy(false);
    }
  };

  /** Closing an unsaved tab throws its draft away, so it asks first — through the
   * native Rust-gated sheet, never a silent discard. */
  const confirmDiscard = async (target: NotepadDoc): Promise<boolean> => {
    if (!isDirty(target)) return true;
    try {
      return await confirmBulk({
        title: 'Close without saving?',
        message: `“${target.name}” has changes that were never saved to a file. Closing the tab deletes that draft.`,
        action: 'Close tab',
        destructive: true,
      });
    } catch {
      return false;
    }
  };

  const closeTab = async (target: NotepadDoc) => {
    if (target.id === id) scrollByDoc.current.delete(target.id);
    if (!(await confirmDiscard(target))) return;
    dispatch(closeDocument(target.id));
  };

  const openFiles = () =>
    run(async () => {
      const paths = await notepadPickFiles();
      if (paths.length === 0) return;
      const results = await Promise.allSettled(paths.map((path) => notepadOpen(path)));
      let opened = 0;
      const errors: string[] = [];
      results.forEach((result, index) => {
        if (result.status === 'fulfilled') {
          dispatch(openDocument(result.value));
          opened += 1;
        } else {
          errors.push(`${paths[index].split(/[\\/]/).pop()}: ${message(result.reason)}`);
        }
      });
      if (opened > 0) toast.success(`Opened ${opened} file${opened === 1 ? '' : 's'}`);
      if (errors.length > 0) toast.error(errors.join(' · '));
    });

  const saveFile = (saveAs = false) =>
    run(async () => {
      if (!doc) return;
      if (doc.readOnly) {
        toast.error('This file is read-only — its bytes are not valid UTF-8.');
        return;
      }
      let target = doc.path;
      if (!target || saveAs) {
        target = await notepadPickSavePath(doc.path ? doc.name : `${doc.name}.txt`);
        if (!target) return;
      }
      const file = await notepadSave({
        path: target,
        content: doc.content,
        encoding: doc.encoding,
        eol: doc.eol,
      });
      dispatch(
        documentSaved({
          id: doc.id,
          path: file.path,
          name: file.name,
          encoding: doc.encoding,
          eol: doc.eol,
        }),
      );
      toast.success(`Saved ${file.name}`);
    });

  const findNext = (backwards = false) => {
    const ta = textareaRef.current;
    if (!ta || !doc || !doc.findQuery) return;
    const query = doc.findQuery;
    const from = backwards ? Math.max(0, ta.selectionStart - 1) : ta.selectionEnd;
    let index = backwards ? doc.content.lastIndexOf(query, from) : doc.content.indexOf(query, from);
    if (index === -1) {
      index = backwards ? doc.content.lastIndexOf(query) : doc.content.indexOf(query);
    }
    if (index === -1) {
      toast.error(`No match for “${query}”`);
      return;
    }
    ta.focus();
    ta.setSelectionRange(index, index + query.length);
    requestAnimationFrame(updateCaret);
  };

  const replaceCurrent = () => {
    const ta = textareaRef.current;
    if (!ta || !doc || !doc.findQuery) return;
    if (doc.content.slice(ta.selectionStart, ta.selectionEnd) !== doc.findQuery) {
      findNext();
      return;
    }
    const start = ta.selectionStart;
    dispatch(
      contentChanged({
        id: doc.id,
        content:
          doc.content.slice(0, start) +
          doc.replaceQuery +
          doc.content.slice(start + doc.findQuery.length),
      }),
    );
    findNext();
  };

  const replaceAll = () => {
    if (!doc?.findQuery) return;
    dispatch(
      contentChanged({
        id: doc.id,
        content: doc.content.split(doc.findQuery).join(doc.replaceQuery),
      }),
    );
    toast.success(`Replaced ${matchCount} occurrence${matchCount === 1 ? '' : 's'}`);
  };

  const openInNotepad = () =>
    run(async () => {
      if (!doc?.path) return;
      await notepadOpenExternal(doc.path);
    });

  // Page-local shortcuts. Ctrl+N/W/Tab are what a tabbed editor is expected to
  // answer to; Ctrl+S/O/F/Z match the rest of Windows.
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const mod = event.ctrlKey || event.metaKey;
      if (!mod) {
        if (event.key === 'Escape' && doc?.findOpen) dispatch(findOpenChanged({ id, open: false }));
        return;
      }
      const key = event.key.toLowerCase();

      if (key === 'tab') {
        event.preventDefault();
        dispatch(cycleDocument(event.shiftKey ? -1 : 1));
        return;
      }
      if (key === 's') {
        event.preventDefault();
        void saveFile(event.shiftKey);
        return;
      }
      if (key === 'o') {
        event.preventDefault();
        void openFiles();
        return;
      }
      if (key === 'n') {
        event.preventDefault();
        dispatch(newDocument());
        requestAnimationFrame(() => textareaRef.current?.focus());
        return;
      }
      if (key === 'w') {
        event.preventDefault();
        if (doc) void closeTab(doc);
        return;
      }
      if (key === 'z') {
        event.preventDefault();
        dispatch(event.shiftKey ? redo(id) : undo(id));
        return;
      }
      if (key === 'y') {
        event.preventDefault();
        dispatch(redo(id));
        return;
      }
      if (key === 'f') {
        event.preventDefault();
        dispatch(findOpenChanged({ id, open: true }));
        requestAnimationFrame(() => findInputRef.current?.focus());
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  });

  if (!hydrated || !doc) {
    return (
      <div className="flex h-full items-center gap-2 p-6 text-sm text-fg-muted">
        <Spinner /> Restoring your drafts…
      </div>
    );
  }

  return (
    <div className="flex h-full flex-col">
      <header className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper/50 px-6 py-3 backdrop-blur-xl">
        <div className="flex min-w-0 items-center gap-3">
          <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-accent-soft text-accent shadow-xs">
            <FileText className="h-5 w-5" aria-hidden />
          </span>
          <div className="min-w-0">
            <h1 className="text-lg font-semibold tracking-tight text-fg">Notepad</h1>
            <p className="truncate text-sm text-fg-muted">
              {docs.length} tab{docs.length === 1 ? '' : 's'} · Ctrl+N new · Ctrl+W close · Ctrl+Tab
              switch · drafts survive a restart
            </p>
          </div>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <Button
            variant="secondary"
            size="sm"
            onClick={() => {
              dispatch(newDocument());
              requestAnimationFrame(() => textareaRef.current?.focus());
            }}
            disabled={busy}
          >
            <FilePlus2 className="h-3.5 w-3.5" /> New
          </Button>
          <Button variant="secondary" size="sm" onClick={() => void openFiles()} disabled={busy}>
            <FolderOpen className="h-3.5 w-3.5" /> Open
          </Button>
          <Button variant="primary" size="sm" onClick={() => void saveFile()} disabled={busy}>
            <Save className="h-3.5 w-3.5" /> Save
          </Button>
        </div>
      </header>

      <div
        role="tablist"
        aria-label="Open documents"
        className="flex items-center gap-1 overflow-x-auto border-b border-border bg-list/40 px-2 py-1.5"
      >
        {docs.map((tab) => {
          const active = tab.id === doc.id;
          return (
            <div
              key={tab.id}
              role="tab"
              aria-selected={active}
              tabIndex={0}
              onClick={() => dispatch(activateDocument(tab.id))}
              onKeyDown={(event) => {
                if (event.key === 'Enter' || event.key === ' ') {
                  event.preventDefault();
                  dispatch(activateDocument(tab.id));
                }
              }}
              onAuxClick={(event) => {
                if (event.button === 1) void closeTab(tab);
              }}
              title={tab.path ?? 'Not saved yet'}
              className={cn(
                'group flex max-w-[17rem] shrink-0 cursor-pointer items-center gap-2 rounded-lg border px-2.5 py-1.5 text-xs transition-colors',
                active
                  ? 'border-border bg-paper text-fg shadow-xs'
                  : 'border-transparent text-fg-muted hover:bg-paper/60',
              )}
            >
              <FileText
                className={cn('h-3.5 w-3.5 shrink-0', active ? 'text-accent' : 'text-fg-subtle')}
                aria-hidden
              />
              <span className="truncate">{tab.name}</span>
              {isDirty(tab) && (
                <span
                  className="h-1.5 w-1.5 shrink-0 rounded-full bg-warn-dot"
                  title="Unsaved changes"
                />
              )}
              <button
                type="button"
                aria-label={`Close ${tab.name}`}
                onClick={(event) => {
                  event.stopPropagation();
                  void closeTab(tab);
                }}
                className={cn(
                  'shrink-0 rounded p-0.5 text-fg-subtle transition-opacity hover:bg-list hover:text-fg focus-visible:opacity-100',
                  active ? 'opacity-100' : 'opacity-0 group-hover:opacity-100',
                )}
              >
                <X className="h-3 w-3" />
              </button>
            </div>
          );
        })}
        <button
          type="button"
          aria-label="New document"
          title="New document (Ctrl+N)"
          onClick={() => dispatch(newDocument())}
          className="ml-0.5 flex h-7 w-7 shrink-0 items-center justify-center rounded-md text-fg-subtle transition-colors hover:bg-paper/60 hover:text-fg"
        >
          <FilePlus2 className="h-3.5 w-3.5" />
        </button>
        <span className="ml-auto hidden shrink-0 items-center gap-1.5 pl-2 text-[11px] text-fg-subtle sm:flex">
          <span className={cn('h-1.5 w-1.5 rounded-full', saveState.dot)} aria-hidden />
          {saveState.label}
        </span>
      </div>

      <div className="flex flex-wrap items-center gap-1 border-b border-border bg-paper px-3 py-1.5">
        <Tooltip title="Undo (Ctrl+Z)">
          <Button
            variant="ghost"
            size="icon"
            className="h-8 w-8"
            aria-label="Undo"
            disabled={doc.undo.length === 0}
            onClick={() => dispatch(undo(id))}
          >
            <Undo2 className="h-4 w-4" />
          </Button>
        </Tooltip>
        <Tooltip title="Redo (Ctrl+Y)">
          <Button
            variant="ghost"
            size="icon"
            className="h-8 w-8"
            aria-label="Redo"
            disabled={doc.redo.length === 0}
            onClick={() => dispatch(redo(id))}
          >
            <Redo2 className="h-4 w-4" />
          </Button>
        </Tooltip>
        <span className="mx-1 h-5 w-px bg-border" aria-hidden />
        <Button
          variant={doc.findOpen ? 'primaryOutline' : 'ghost'}
          size="sm"
          className="h-8"
          aria-pressed={doc.findOpen}
          onClick={() => dispatch(findOpenChanged({ id, open: true }))}
        >
          <Search className="h-3.5 w-3.5" /> Find
        </Button>
        <Button
          variant={wordWrap ? 'primaryOutline' : 'ghost'}
          size="sm"
          className="h-8"
          aria-pressed={wordWrap}
          onClick={() => dispatch(wordWrapToggled())}
        >
          <WrapText className="h-3.5 w-3.5" /> Wrap
        </Button>
        <span className="mx-1 h-5 w-px bg-border" aria-hidden />
        <Tooltip title="Smaller text">
          <Button
            variant="ghost"
            size="icon"
            className="h-8 w-8"
            aria-label="Smaller text"
            onClick={() => dispatch(fontSizeChanged(fontSize - 1))}
          >
            <ZoomOut className="h-4 w-4" />
          </Button>
        </Tooltip>
        <span className="w-9 text-center text-[10.5px] font-medium text-fg-subtle tabular-nums">
          {fontSize}px
        </span>
        <Tooltip title="Larger text">
          <Button
            variant="ghost"
            size="icon"
            className="h-8 w-8"
            aria-label="Larger text"
            onClick={() => dispatch(fontSizeChanged(fontSize + 1))}
          >
            <ZoomIn className="h-4 w-4" />
          </Button>
        </Tooltip>
        <div className="ml-auto flex min-w-0 items-center gap-2 pl-2">
          {doc.readOnly && (
            <span className="shrink-0 rounded-full bg-warn-soft px-1.5 py-0.5 text-[10px] font-medium text-warn">
              read-only
            </span>
          )}
          <span
            className="hidden max-w-[34rem] truncate font-mono text-[10.5px] text-fg-subtle lg:block"
            title={doc.path ?? 'Not saved yet — the draft is kept on disk'}
          >
            {doc.path ?? 'Draft · not saved to a file'}
          </span>
          {isWindows && doc.path && (
            <Button variant="ghost" size="sm" className="h-8" onClick={() => void openInNotepad()}>
              <ExternalLink className="h-3.5 w-3.5" /> Open in Notepad
            </Button>
          )}
        </div>
      </div>

      {doc.findOpen && (
        <div className="border-b border-border bg-list/60 px-3 py-2">
          <div className="flex flex-wrap items-center gap-2">
            <div className="relative">
              <Search
                className="pointer-events-none absolute top-1/2 left-2 h-3.5 w-3.5 -translate-y-1/2 text-fg-subtle"
                aria-hidden
              />
              <input
                ref={findInputRef}
                value={doc.findQuery}
                onChange={(e) => dispatch(findQueryChanged({ id, query: e.target.value }))}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') {
                    e.preventDefault();
                    findNext(e.shiftKey);
                  }
                }}
                placeholder="Find"
                aria-label="Find text"
                className="h-8 w-52 rounded-md border border-border bg-paper pr-2 pl-7 text-sm text-fg placeholder:text-fg-subtle focus-visible:border-accent/60 focus-visible:outline-none"
              />
            </div>
            <span
              className={cn(
                'rounded-full px-2 py-0.5 text-[11px] font-medium tabular-nums',
                doc.findQuery && matchCount === 0
                  ? 'bg-danger-soft text-danger'
                  : 'bg-paper text-fg-subtle',
              )}
            >
              {matchCount} match{matchCount === 1 ? '' : 'es'}
            </span>
            <div className="flex items-center gap-0.5">
              <Button
                variant="ghost"
                size="icon"
                className="h-8 w-8"
                aria-label="Previous match"
                title="Previous match (Shift+Enter)"
                onClick={() => findNext(true)}
              >
                <ChevronUp className="h-4 w-4" />
              </Button>
              <Button
                variant="ghost"
                size="icon"
                className="h-8 w-8"
                aria-label="Next match"
                title="Next match (Enter)"
                onClick={() => findNext(false)}
              >
                <ChevronDown className="h-4 w-4" />
              </Button>
            </div>
            <span className="mx-1 h-5 w-px bg-border" aria-hidden />
            <input
              value={doc.replaceQuery}
              onChange={(e) => dispatch(replaceQueryChanged({ id, query: e.target.value }))}
              placeholder="Replace with"
              aria-label="Replace with"
              className="h-8 w-52 rounded-md border border-border bg-paper px-2 text-sm text-fg placeholder:text-fg-subtle focus-visible:border-accent/60 focus-visible:outline-none"
            />
            <Button variant="secondary" size="sm" className="h-8" onClick={replaceCurrent}>
              Replace
            </Button>
            <Button variant="secondary" size="sm" className="h-8" onClick={replaceAll}>
              Replace all
            </Button>
            <Button
              variant="ghost"
              size="icon"
              className="ml-auto h-8 w-8"
              aria-label="Close find bar"
              title="Close find bar (Esc)"
              onClick={() => dispatch(findOpenChanged({ id, open: false }))}
            >
              <X className="h-4 w-4" />
            </Button>
          </div>
        </div>
      )}

      <div className="flex min-h-0 flex-1">
        {!wordWrap && (
          <div
            ref={gutterRef}
            aria-hidden
            className="w-14 shrink-0 overflow-hidden border-r border-border bg-list/50 py-4 text-right font-mono leading-6 text-fg-subtle select-none"
            style={{ fontSize: `${fontSize}px` }}
          >
            {Array.from({ length: lineCount }, (_, i) => (
              <div key={i} className="px-2">
                {i + 1}
              </div>
            ))}
          </div>
        )}
        <textarea
          key={doc.id}
          ref={textareaRef}
          value={doc.content}
          onChange={(e) => {
            dispatch(contentChanged({ id, content: e.target.value }));
            requestAnimationFrame(updateCaret);
          }}
          onScroll={(e) => {
            scrollByDoc.current.set(id, e.currentTarget.scrollTop);
            if (gutterRef.current) gutterRef.current.scrollTop = e.currentTarget.scrollTop;
          }}
          onClick={updateCaret}
          onKeyUp={updateCaret}
          onSelect={updateCaret}
          readOnly={doc.readOnly}
          spellCheck={false}
          wrap={wordWrap ? 'soft' : 'off'}
          aria-label="Document text"
          placeholder="Start typing, or press Ctrl+O to open one or more files…"
          className="min-h-0 flex-1 resize-none bg-paper px-4 py-4 font-mono leading-6 text-fg caret-accent outline-none selection:bg-accent-soft placeholder:text-fg-subtle"
          style={{ fontSize: `${fontSize}px` }}
        />
      </div>

      <footer className="flex flex-wrap items-center justify-between gap-3 border-t border-border bg-paper/70 px-4 py-1.5 text-[11.5px] text-fg-muted">
        <div className="flex flex-wrap items-center gap-1.5 tabular-nums">
          <span className="rounded-md bg-list px-1.5 py-0.5 font-medium text-fg">
            Ln {caret.line}, Col {caret.col}
          </span>
          <span className="rounded-md px-1.5 py-0.5">{lineCount.toLocaleString()} lines</span>
          <span className="rounded-md px-1.5 py-0.5">
            {doc.content.length.toLocaleString()} chars
          </span>
          <span className="rounded-md px-1.5 py-0.5">
            {doc.readOnly ? 'read-only' : `${(doc.content.length / 1024).toFixed(1)} KB`}
          </span>
          <span
            className={cn('rounded-full px-1.5 py-0.5 text-[10.5px] font-medium', saveState.chip)}
            title={doc.path ?? 'Draft kept in the app data directory'}
          >
            {saveState.label}
          </span>
        </div>
        <div className="flex items-center gap-1.5">
          <label className="flex items-center gap-1.5 rounded-md border border-border bg-paper px-1.5 py-0.5">
            <span className="text-[10px] font-medium tracking-wide text-fg-subtle uppercase">
              Enc
            </span>
            <select
              value={doc.readOnly ? 'utf-8-lossy' : doc.encoding}
              disabled={doc.readOnly}
              onChange={(e) =>
                dispatch(
                  encodingChanged({
                    id,
                    encoding: e.target.value as (typeof ENCODINGS)[number]['value'],
                  }),
                )
              }
              className="bg-transparent text-[11.5px] text-fg outline-none disabled:opacity-60"
            >
              {doc.readOnly && <option value="utf-8-lossy">UTF-8 (lossy)</option>}
              {ENCODINGS.map((option) => (
                <option key={option.value} value={option.value}>
                  {option.label}
                </option>
              ))}
            </select>
          </label>
          <label className="flex items-center gap-1.5 rounded-md border border-border bg-paper px-1.5 py-0.5">
            <span className="text-[10px] font-medium tracking-wide text-fg-subtle uppercase">
              EOL
            </span>
            <select
              value={doc.eol}
              onChange={(e) =>
                dispatch(eolChanged({ id, eol: e.target.value as (typeof EOLS)[number]['value'] }))
              }
              className="bg-transparent text-[11.5px] text-fg outline-none"
            >
              {EOLS.map((option) => (
                <option key={option.value} value={option.value}>
                  {option.label}
                </option>
              ))}
            </select>
          </label>
        </div>
      </footer>
    </div>
  );
};
