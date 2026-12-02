export {
  MODULES,
  MODULE_IDS,
  moduleById,
  type ModuleDef,
  type ModuleId,
  type ModuleRequirement,
  type NavEntry,
} from './modules.config';
export {
  ALL_MODULES,
  availableModules,
  isModuleAvailable,
  isTabVisible,
  migrateModules,
  sanitizeModules,
  visibleNav,
  visibleTabs,
} from './selectors';
export {
  useEnabledModules,
  useModuleAvailabilityDeps,
  type ModuleAvailabilityDeps,
  useModuleAvailable,
  useModuleEnabled,
  useVisibleNav,
  useVisibleTabs,
} from './useEnabledModules';
export { useClaudeInstalled } from './useClaudeInstalled';
export { useOpencodeInstalled } from './useOpencodeInstalled';
export { useQoderInstalled } from './useQoderInstalled';
export { useFreebuffInstalled } from './useFreebuffInstalled';
export { useCursorInstalled } from './useCursorInstalled';
