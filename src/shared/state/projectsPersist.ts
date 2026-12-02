import { createListenerMiddleware, isAnyOf } from '@reduxjs/toolkit';
import { load, type Store } from '@tauri-apps/plugin-store';
import type { RootState } from './rootReducer';
import {
  addProject,
  removeProject,
  updateProject,
  markProjectMissing,
  type ProjectRecord,
} from './projectsSlice';

const FILE = 'projects.json';
const KEY = 'projects';

let cached: Promise<Store> | null = null;
const getStore = () => (cached ??= load(FILE, { autoSave: false, defaults: {} }));

export async function loadPersistedProjects(): Promise<ProjectRecord[] | null> {
  try {
    const store = await getStore();
    return (await store.get<ProjectRecord[]>(KEY)) ?? null;
  } catch {
    return null;
  }
}

export const projectsListener = createListenerMiddleware();
projectsListener.startListening({
  matcher: isAnyOf(addProject, removeProject, updateProject, markProjectMissing),
  effect: async (_action, api) => {
    const { items } = (api.getState() as RootState).projects;
    const store = await getStore();
    await store.set(KEY, items);
    await store.save();
  },
});
