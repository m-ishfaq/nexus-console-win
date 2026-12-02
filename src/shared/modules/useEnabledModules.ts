import { useAppSelector } from '@/shared/state/hooks';
import {
  ALL_MODULES,
  availableModules,
  isModuleAvailable,
  visibleNav,
  visibleTabs,
} from './selectors';
import { type ModuleId, type NavEntry } from './modules.config';
import { useClaudeInstalled } from './useClaudeInstalled';
import { useOpencodeInstalled } from './useOpencodeInstalled';
import { useQoderInstalled } from './useQoderInstalled';
import { useFreebuffInstalled } from './useFreebuffInstalled';
import { useCursorInstalled } from './useCursorInstalled';
import type { Tab } from '@/shared/state/uiSlice';
import { useAppContext } from '@/shared/tauri';

/** The user's choice, before machine availability. `null` (never chosen) reads as
 * everything on, so the app is fully usable while the first-run picker decides. */
export function useEnabledModules(): ModuleId[] {
  return useAppSelector((s) => s.settings.enabledModules) ?? ALL_MODULES;
}

export function useModuleEnabled(id: ModuleId): boolean {
  return useEnabledModules().includes(id);
}

/** Everything `isModuleAvailable` needs. One hook so every surface — the sidebar,
 * Settings and the first-run screen — asks the same question. Passing only
 * `claudeInstalled` elsewhere silently disabled every other tool module. */
export interface ModuleAvailabilityDeps {
  claudeInstalled: boolean;
  opencodeInstalled: boolean;
  qoderInstalled: boolean;
  freebuffInstalled: boolean;
  cursorInstalled: boolean;
  /** Needed for Windows-only modules (WSL); undefined until context resolves. */
  platform: string | undefined;
}

export function useModuleAvailabilityDeps(): ModuleAvailabilityDeps {
  return {
    claudeInstalled: useClaudeInstalled(),
    opencodeInstalled: useOpencodeInstalled(),
    qoderInstalled: useQoderInstalled(),
    freebuffInstalled: useFreebuffInstalled(),
    cursorInstalled: useCursorInstalled(),
    platform: useAppContext().data?.platform,
  };
}

export function useModuleAvailable(id: ModuleId): boolean {
  return isModuleAvailable(id, useModuleAvailabilityDeps());
}

function useEffectiveModules(): ModuleId[] {
  return availableModules(useEnabledModules(), useModuleAvailabilityDeps());
}

export function useVisibleNav(): NavEntry[] {
  return visibleNav(useEffectiveModules());
}

export function useVisibleTabs(): Tab[] {
  return visibleTabs(useEffectiveModules());
}
