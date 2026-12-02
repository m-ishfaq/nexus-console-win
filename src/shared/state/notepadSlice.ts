import { createSlice, type PayloadAction } from '@reduxjs/toolkit';
import type { TextEncoding, TextEol } from '@/features/notepad/api/notepad.schema';

/** One open document. Everything lives in the store (not the page) so closing a
 * tab, switching tabs, or reacting to a global shortcut never touches — let alone
 * loses — unsaved text. Dirty is derived (`content !== savedContent`). */
export interface NotepadDoc {
  id: string;
  path: string | null;
  name: string;
  content: string;
  savedContent: string;
  encoding: TextEncoding;
  eol: TextEol;
  readOnly: boolean;
  findOpen: boolean;
  findQuery: string;
  replaceQuery: string;
  /** Snapshot undo stack (newest last). Not persisted — see notepadPersist. */
  undo: string[];
  redo: string[];
}

/** What `openDocument` accepts: a file read by Rust. */
export type OpenedFile = {
  path: string;
  name: string;
  content: string;
  encoding: TextEncoding;
  eol: TextEol;
  readOnly: boolean;
};

export interface NotepadState {
  docs: NotepadDoc[];
  activeId: string | null;
  /** View preferences shared by every tab. */
  fontSize: number;
  wordWrap: boolean;
  hydrated: boolean;
}

/** Undo history is bounded twice: by entry count and by total characters, so a
 * huge pasted file cannot turn the undo stack into a memory leak. */
const HISTORY_ENTRIES = 120;
const HISTORY_CHARS = 2_000_000;

const newId = () =>
  typeof crypto !== 'undefined' && 'randomUUID' in crypto
    ? crypto.randomUUID()
    : `doc-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;

export const blankDoc = (name = 'Untitled', id = newId()): NotepadDoc => ({
  id,
  path: null,
  name,
  content: '',
  savedContent: '',
  encoding: 'utf-8',
  eol: 'crlf',
  readOnly: false,
  findOpen: false,
  findQuery: '',
  replaceQuery: '',
  undo: [],
  redo: [],
});

/** `Untitled`, `Untitled 2`, … — never two identical tab titles side by side. */
const nextUntitled = (docs: NotepadDoc[]) => {
  const taken = new Set(docs.map((doc) => doc.name));
  if (!taken.has('Untitled')) return 'Untitled';
  let n = 2;
  while (taken.has(`Untitled ${n}`)) n += 1;
  return `Untitled ${n}`;
};

const pushHistory = (doc: NotepadDoc, previous: string) => {
  if (previous === doc.content) return;
  doc.undo.push(previous);
  let chars = doc.undo.reduce((sum, entry) => sum + entry.length, 0);
  while (doc.undo.length > HISTORY_ENTRIES || (chars > HISTORY_CHARS && doc.undo.length > 1)) {
    chars -= doc.undo[0].length;
    doc.undo.shift();
  }
  doc.redo = [];
};

const findDoc = (state: NotepadState, id?: string) =>
  state.docs.find((doc) => doc.id === id) ??
  state.docs.find((doc) => doc.id === state.activeId) ??
  state.docs[0];

const initialState: NotepadState = {
  docs: [],
  activeId: null,
  fontSize: 13,
  wordWrap: false,
  hydrated: false,
};

const notepadSlice = createSlice({
  name: 'notepad',
  initialState,
  reducers: {
    /** Replace the whole set from disk. Undo history intentionally starts empty:
     * a restored draft is a starting point, not a replayable session. */
    hydrateNotepad(
      state,
      action: PayloadAction<{ docs: NotepadDoc[]; activeId: string | null } | null>,
    ) {
      const restored = (action.payload?.docs ?? []).filter((doc) => typeof doc?.id === 'string');
      state.docs = restored.map((doc) => ({
        ...doc,
        undo: [],
        redo: [],
        findOpen: false,
      }));
      if (state.docs.length === 0) state.docs = [blankDoc()];
      const wanted = action.payload?.activeId;
      state.activeId = state.docs.find((doc) => doc.id === wanted)?.id ?? state.docs[0].id;
      state.hydrated = true;
    },

    newDocument(state) {
      const doc = blankDoc(nextUntitled(state.docs));
      state.docs.push(doc);
      state.activeId = doc.id;
    },

    /** Open a file in its own tab; reopening a path that is already open just
     * refreshes that tab (and keeps its history) instead of duplicating it. */
    openDocument(state, action: PayloadAction<OpenedFile>) {
      const file = action.payload;
      const existing =
        state.docs.find((doc) => doc.path && doc.path.toLowerCase() === file.path.toLowerCase()) ??
        state.docs.find((doc) => doc.id === state.activeId && doc.path === null && !doc.content);
      if (existing) {
        if (existing.content !== file.content) pushHistory(existing, existing.content);
        existing.path = file.path;
        existing.name = file.name;
        existing.content = file.content;
        existing.savedContent = file.content;
        existing.encoding = file.encoding;
        existing.eol = file.eol;
        existing.readOnly = file.readOnly;
        existing.undo = [];
        existing.redo = [];
        state.activeId = existing.id;
        return;
      }
      const doc: NotepadDoc = {
        ...blankDoc(file.name),
        path: file.path,
        name: file.name,
        content: file.content,
        savedContent: file.content,
        encoding: file.encoding,
        eol: file.eol,
        readOnly: file.readOnly,
      };
      state.docs.push(doc);
      state.activeId = doc.id;
    },

    closeDocument(state, action: PayloadAction<string>) {
      const index = state.docs.findIndex((doc) => doc.id === action.payload);
      if (index === -1) return;
      state.docs.splice(index, 1);
      if (state.docs.length === 0) {
        state.docs = [blankDoc()];
        state.activeId = state.docs[0].id;
        return;
      }
      if (state.activeId === action.payload) {
        // Focus the neighbour that took its place, like a browser tab.
        const next = state.docs[Math.min(index, state.docs.length - 1)];
        state.activeId = next.id;
      }
    },

    activateDocument(state, action: PayloadAction<string>) {
      if (state.docs.some((doc) => doc.id === action.payload)) state.activeId = action.payload;
    },

    /** Ctrl+Tab / Ctrl+Shift+Tab. Wraps around both ends. */
    cycleDocument(state, action: PayloadAction<number>) {
      if (state.docs.length < 2) return;
      const index = state.docs.findIndex((doc) => doc.id === state.activeId);
      const step = action.payload >= 0 ? 1 : -1;
      const next = (index + step + state.docs.length) % state.docs.length;
      state.activeId = state.docs[next].id;
    },

    contentChanged(state, action: PayloadAction<{ id: string; content: string }>) {
      const doc = findDoc(state, action.payload.id);
      if (!doc || doc.content === action.payload.content) return;
      pushHistory(doc, doc.content);
      doc.content = action.payload.content;
    },

    undo(state, action: PayloadAction<string>) {
      const doc = findDoc(state, action.payload);
      const previous = doc?.undo.pop();
      if (!doc || previous === undefined) return;
      doc.redo.push(doc.content);
      doc.content = previous;
    },

    redo(state, action: PayloadAction<string>) {
      const doc = findDoc(state, action.payload);
      const next = doc?.redo.pop();
      if (!doc || next === undefined) return;
      doc.undo.push(doc.content);
      doc.content = next;
    },

    documentSaved(
      state,
      action: PayloadAction<{
        id: string;
        path: string;
        name: string;
        encoding: TextEncoding;
        eol: TextEol;
      }>,
    ) {
      const doc = findDoc(state, action.payload.id);
      if (!doc) return;
      doc.path = action.payload.path;
      doc.name = action.payload.name;
      doc.encoding = action.payload.encoding;
      doc.eol = action.payload.eol;
      doc.savedContent = doc.content;
    },

    encodingChanged(state, action: PayloadAction<{ id: string; encoding: TextEncoding }>) {
      const doc = findDoc(state, action.payload.id);
      if (doc && !doc.readOnly) doc.encoding = action.payload.encoding;
    },

    eolChanged(state, action: PayloadAction<{ id: string; eol: TextEol }>) {
      const doc = findDoc(state, action.payload.id);
      if (doc) doc.eol = action.payload.eol;
    },

    fontSizeChanged(state, action: PayloadAction<number>) {
      state.fontSize = Math.min(28, Math.max(10, action.payload));
    },

    wordWrapToggled(state) {
      state.wordWrap = !state.wordWrap;
    },

    findOpenChanged(state, action: PayloadAction<{ id: string; open: boolean }>) {
      const doc = findDoc(state, action.payload.id);
      if (doc) doc.findOpen = action.payload.open;
    },

    findQueryChanged(state, action: PayloadAction<{ id: string; query: string }>) {
      const doc = findDoc(state, action.payload.id);
      if (doc) doc.findQuery = action.payload.query;
    },

    replaceQueryChanged(state, action: PayloadAction<{ id: string; query: string }>) {
      const doc = findDoc(state, action.payload.id);
      if (doc) doc.replaceQuery = action.payload.query;
    },
  },
});

export const {
  hydrateNotepad,
  newDocument,
  openDocument,
  closeDocument,
  activateDocument,
  cycleDocument,
  contentChanged,
  undo,
  redo,
  documentSaved,
  encodingChanged,
  eolChanged,
  fontSizeChanged,
  wordWrapToggled,
  findOpenChanged,
  findQueryChanged,
  replaceQueryChanged,
} = notepadSlice.actions;

export const notepadReducer = notepadSlice.reducer;

export const isDirty = (doc: NotepadDoc) => doc.content !== doc.savedContent;
