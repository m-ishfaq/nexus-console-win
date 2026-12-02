import { createListenerMiddleware, isAnyOf } from '@reduxjs/toolkit';
import { load, type Store } from '@tauri-apps/plugin-store';
import type { RootState } from './rootReducer';
import {
  activateDocument,
  closeDocument,
  contentChanged,
  documentSaved,
  hydrateNotepad,
  encodingChanged,
  eolChanged,
  newDocument,
  openDocument,
  redo,
  undo,
  type NotepadDoc,
} from './notepadSlice';

/** Drafts live in the app data directory, so a closed window, a crash or a
 * shutdown does not lose text that was never saved to a file. Only filesystem
 * writes remove a draft: saving to a path, or closing the tab. */
const FILE = 'notepad.json';
const KEY = 'session';

/** Undo stacks are deliberately not written — they would multiply the file size
 * for history nobody can use after a restart. */
export type PersistedNotepad = { docs: NotepadDoc[]; activeId: string | null };

let cached: Promise<Store> | null = null;
const getStore = () => (cached ??= load(FILE, { autoSave: false, defaults: {} }));

const stripDoc = (doc: NotepadDoc): NotepadDoc => ({ ...doc, undo: [], redo: [], findOpen: false });

export async function loadPersistedNotepad(): Promise<PersistedNotepad | null> {
  try {
    const store = await getStore();
    const raw = await store.get<PersistedNotepad>(KEY);
    if (!raw || !Array.isArray(raw.docs)) return null;
    const docs = raw.docs
      .filter((doc): doc is NotepadDoc => Boolean(doc) && typeof doc.id === 'string')
      .map(stripDoc);
    return docs.length > 0 ? { docs, activeId: raw.activeId ?? null } : null;
  } catch {
    return null;
  }
}

export const notepadListener = createListenerMiddleware();

let pending: ReturnType<typeof setTimeout> | null = null;
let queued: PersistedNotepad | null = null;

const flush = async () => {
  const payload = queued;
  queued = null;
  if (!payload) return;
  try {
    const store = await getStore();
    await store.set(KEY, payload);
    await store.save();
  } catch {
    // The in-memory document is untouched; the next edit tries again.
  }
};

notepadListener.startListening({
  matcher: isAnyOf(
    newDocument,
    openDocument,
    closeDocument,
    activateDocument,
    contentChanged,
    documentSaved,
    undo,
    redo,
    encodingChanged,
    eolChanged,
    hydrateNotepad,
  ),
  effect: async (_action, api) => {
    const { docs, activeId } = (api.getState() as RootState).notepad;
    queued = { docs: docs.map(stripDoc), activeId };
    // Debounced so typing does not hammer the disk, but short enough that a
    // shutdown right after typing still keeps the text.
    if (pending) clearTimeout(pending);
    pending = setTimeout(() => {
      pending = null;
      void flush();
    }, 400);
  },
});
