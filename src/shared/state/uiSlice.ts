import { createSlice, type PayloadAction } from '@reduxjs/toolkit';

export const TABS = [
  'dashboard',
  'projects',
  'services',
  'doctor',
  'archiver',
  'opencode',
  'packages',
  'qoder',
  'ports',
  'processes',
  'freebuff',
  'sessions',
  'cursor',
  'docker',
  'databases',
  'credentials',
  'chats',
  'profiles',
  'activity',
  'notepad',
  'wsl',
  'hosts',
  'env',
  'startup',
  'files',
  'settings',
] as const;
export type Tab = (typeof TABS)[number];

interface UiState {
  activeTab: Tab;
}

const initialState: UiState = { activeTab: 'dashboard' };

const uiSlice = createSlice({
  name: 'ui',
  initialState,
  reducers: {
    setActiveTab(state, action: PayloadAction<Tab>) {
      state.activeTab = action.payload;
    },
  },
});

export const { setActiveTab } = uiSlice.actions;
export const uiReducer = uiSlice.reducer;
