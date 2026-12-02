import { createSlice, type PayloadAction } from '@reduxjs/toolkit';
import type { ProjectInfo } from '@/shared/tauri';

/** A registered project. Detection is re-run on demand, so `missing` records
 * that the folder disappeared rather than silently dropping the entry. */
export interface ProjectRecord extends ProjectInfo {
  addedAt: number;
  missing?: boolean;
}

interface ProjectsState {
  items: ProjectRecord[];
  /** false until the persisted registry has been read from tauri-store. */
  hydrated: boolean;
}

const initialState: ProjectsState = { items: [], hydrated: false };

const projectsSlice = createSlice({
  name: 'projects',
  initialState,
  reducers: {
    // `addedAt` is passed in so the reducer stays pure (no Date.now() inside).
    addProject(state, action: PayloadAction<{ info: ProjectInfo; addedAt: number }>) {
      const { info, addedAt } = action.payload;
      const existing = state.items.find((p) => p.path === info.path);
      if (existing) {
        Object.assign(existing, info, { missing: false });
      } else {
        state.items.push({ ...info, addedAt, missing: false });
      }
    },
    removeProject(state, action: PayloadAction<string>) {
      state.items = state.items.filter((p) => p.path !== action.payload);
    },
    /** Re-detection result for a project the user already registered. */
    updateProject(state, action: PayloadAction<ProjectInfo>) {
      const entry = state.items.find((p) => p.path === action.payload.path);
      if (entry) Object.assign(entry, action.payload, { missing: false });
    },
    markProjectMissing(state, action: PayloadAction<string>) {
      const entry = state.items.find((p) => p.path === action.payload);
      if (entry) entry.missing = true;
    },
    hydrateProjects(state, action: PayloadAction<ProjectRecord[]>) {
      state.items = action.payload;
      state.hydrated = true;
    },
  },
});

export const { addProject, removeProject, updateProject, markProjectMissing, hydrateProjects } =
  projectsSlice.actions;
export const projectsReducer = projectsSlice.reducer;
