import { test, expect } from 'vitest';
import { settingsReducer, setEnabledModules } from '@/shared/state/settingsSlice';
import {
  ALL_MODULES,
  isTabVisible,
  migrateModules,
  sanitizeModules,
  visibleNav,
  visibleTabs,
} from './selectors';

test('migrateModules: a module shipped after the settings were written comes on', () => {
  // `system` is the module that exposed this: an install from before it existed
  // stored a list without it and the tab silently never appeared.
  const knownBefore = ALL_MODULES.filter((id) => id !== 'system');
  // Added in registry order, and only the module that is genuinely new.
  expect(migrateModules(['ports'], knownBefore)).toEqual(['ports', 'system']);
  // Old installs carry no `knownModules` at all — same outcome.
  expect(migrateModules(['ports'], null)).toEqual(['ports', 'system']);
  // A module the user switched off is not resurrected.
  expect(migrateModules(['ports'], ALL_MODULES)).toEqual(['ports']);
});

test('visibleTabs: Dashboard and Projects first, modules in registry order, Settings last', () => {
  // The per-tool AI pages lost their sidebar rows (Agents lists every tool), but
  // their tabs stay routable so the Agents page can still open them.
  expect(visibleTabs(['claude'])).toEqual(['dashboard', 'projects', 'settings', 'archiver']);
  expect(visibleTabs(['homebrew'])).toEqual([
    'dashboard',
    'projects',
    'services',
    'packages',
    'sessions',
    'settings',
  ]);
  // Order comes from the registry, not from the order the user picked.
  expect(visibleTabs(['claude', 'homebrew'])).toEqual([
    'dashboard',
    'projects',
    'services',
    'packages',
    'sessions',
    'settings',
    'archiver',
  ]);
});

test('visibleNav: hidden modules own no sidebar row', () => {
  const tabs = visibleNav(ALL_MODULES).map((entry) => entry.tab);
  expect(tabs).not.toContain('archiver');
  expect(tabs).not.toContain('cursor');
  expect(tabs).toContain('chats');
});

test('isTabVisible: Dashboard, Projects and Settings are reachable however the rest is configured', () => {
  expect(isTabVisible('settings', ['ports'])).toBe(true);
  expect(isTabVisible('dashboard', [])).toBe(true);
  expect(isTabVisible('projects', [])).toBe(true);
  expect(isTabVisible('services', ['ports'])).toBe(false);
});

test('sanitizeModules: no persisted settings → null (first run)', () => {
  expect(sanitizeModules(undefined, false)).toBeNull();
});

test('sanitizeModules: existing install without the key → everything on', () => {
  expect(sanitizeModules(undefined, true)).toEqual(ALL_MODULES);
});

test('sanitizeModules: unknown ids are dropped, order normalized', () => {
  expect(sanitizeModules(['claude', 'nope', 'ports'], true)).toEqual(['ports', 'claude']);
});

test('sanitizeModules: garbage or empty fails OPEN, never a tabless window', () => {
  expect(sanitizeModules([], true)).toEqual(ALL_MODULES);
  expect(sanitizeModules(['nope'], true)).toEqual(ALL_MODULES);
  expect(sanitizeModules('homebrew', true)).toEqual(ALL_MODULES);
  expect(sanitizeModules({ homebrew: true }, true)).toEqual(ALL_MODULES);
});

test('setEnabledModules: normalizes order and drops unknown ids', () => {
  const state = settingsReducer(undefined, setEnabledModules(['claude', 'homebrew']));
  expect(state.enabledModules).toEqual(['homebrew', 'claude']);
});

test('setEnabledModules: emptying the list is a no-op (last module can never go)', () => {
  const one = settingsReducer(undefined, setEnabledModules(['doctor']));
  const still = settingsReducer(one, setEnabledModules([]));
  expect(still.enabledModules).toEqual(['doctor']);
});
