import { createSlice, nanoid, type PayloadAction } from '@reduxjs/toolkit';
import { env } from '@/config/env';

export type TerminalKind = 'cli' | 'logs';

export interface TerminalSession {
  id: string;
  formula: string;
  title: string;
  kind: TerminalKind;
}

export const MIN_PANEL_HEIGHT = 120;
export const DEFAULT_PANEL_HEIGHT = 288;

interface TerminalsState {
  sessions: TerminalSession[];
  activeId: string | null;
  drawerOpen: boolean;
  /** Resizable panel height in px (ignored while maximized). */
  panelHeight: number;
  maximized: boolean;
}

const initialState: TerminalsState = {
  sessions: [],
  activeId: null,
  drawerOpen: false,
  panelHeight: DEFAULT_PANEL_HEIGHT,
  maximized: false,
};

const terminalsSlice = createSlice({
  name: 'terminals',
  initialState,
  reducers: {
    // The ONE cross-feature seam: Services dispatches this; the terminal feature reacts.
    openTerminal: {
      reducer(state, action: PayloadAction<TerminalSession>) {
        const existing = state.sessions.find(
          (s) => s.formula === action.payload.formula && s.kind === action.payload.kind,
        );
        if (existing) {
          state.activeId = existing.id;
        } else if (state.sessions.length < env.VITE_PTY_CAP) {
          state.sessions.push(action.payload);
          state.activeId = action.payload.id;
        }
        state.drawerOpen = true;
      },
      prepare(input: { formula: string; title: string; kind: TerminalKind }) {
        return { payload: { ...input, id: nanoid() } };
      },
    },
    closeTerminal(state, action: PayloadAction<string>) {
      const idx = state.sessions.findIndex((s) => s.id === action.payload);
      if (idx >= 0) state.sessions.splice(idx, 1);
      if (state.activeId === action.payload) {
        state.activeId = state.sessions.at(-1)?.id ?? null;
      }
      if (state.sessions.length === 0) state.drawerOpen = false;
    },
    setActiveTerminal(state, action: PayloadAction<string>) {
      state.activeId = action.payload;
      state.drawerOpen = true;
    },
    setDrawerOpen(state, action: PayloadAction<boolean>) {
      state.drawerOpen = action.payload;
      // Hiding a maximized panel must not leave the app laid out for it.
      if (!action.payload) state.maximized = false;
    },
    setPanelHeight(state, action: PayloadAction<number>) {
      state.panelHeight = Math.max(MIN_PANEL_HEIGHT, Math.round(action.payload));
    },
    toggleMaximized(state) {
      state.maximized = !state.maximized;
      state.drawerOpen = true;
    },
  },
});

export const {
  openTerminal,
  closeTerminal,
  setActiveTerminal,
  setDrawerOpen,
  setPanelHeight,
  toggleMaximized,
} = terminalsSlice.actions;
export const terminalsReducer = terminalsSlice.reducer;
