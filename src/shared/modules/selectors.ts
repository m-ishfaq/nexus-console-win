import { FolderKanban, LayoutDashboard, Settings } from 'lucide-react';
import type { Tab } from '@/shared/state/uiSlice';
import { MODULES, MODULE_IDS, type ModuleId, type NavEntry } from './modules.config';

export const ALL_MODULES: ModuleId[] = [...MODULE_IDS];

/** Core destinations belong to no module: Dashboard is the landing view,
 * Projects is the app's primary workspace, and Settings must stay reachable
 * however the rest is configured — so a bad module choice is always recoverable
 * from inside the app. */
const DASHBOARD_NAV: NavEntry = { tab: 'dashboard', label: 'Dashboard', icon: LayoutDashboard };
const PROJECTS_NAV: NavEntry = { tab: 'projects', label: 'Projects', icon: FolderKanban };
const SETTINGS_NAV: NavEntry = { tab: 'settings', label: 'Settings', icon: Settings };

/** Sidebar nav: Dashboard, Projects, the enabled modules in registry order, Settings last.
 * Modules marked `hiddenFromNav` keep their tabs routable but own no row — the
 * sidebar is what the user navigates, so it stays short. */
export function visibleNav(enabled: ModuleId[]): NavEntry[] {
  const owned = MODULES.filter((m) => enabled.includes(m.id) && !m.hiddenFromNav).flatMap(
    (m) => m.nav,
  );
  return [DASHBOARD_NAV, PROJECTS_NAV, ...owned, SETTINGS_NAV];
}

export function visibleTabs(enabled: ModuleId[]): Tab[] {
  const hidden = MODULES.filter((m) => enabled.includes(m.id) && m.hiddenFromNav).flatMap((m) =>
    m.nav.map((n) => n.tab),
  );
  return [...visibleNav(enabled).map((n) => n.tab), ...hidden];
}

export function isTabVisible(tab: Tab, enabled: ModuleId[]): boolean {
  return visibleTabs(enabled).includes(tab);
}

/** Does this Mac have what the module needs? See ModuleRequirement for why only
 * Claude Code counts — each module may require its own tool to be installed. */
export function isModuleAvailable(
  id: ModuleId,
  deps: {
    claudeInstalled: boolean;
    opencodeInstalled?: boolean;
    qoderInstalled?: boolean;
    freebuffInstalled?: boolean;
    cursorInstalled?: boolean;
    /** `undefined` while app context is still loading — a Windows-only module
     * stays hidden until we know, rather than flashing and disappearing. */
    platform?: string;
  },
): boolean {
  const module = MODULES.find((m) => m.id === id);
  if (module?.windowsOnly && deps.platform !== 'windows') return false;
  const req = module?.requires;
  if (!req) return true;
  switch (req) {
    case 'claude':
      return deps.claudeInstalled;
    case 'opencode':
      return deps.opencodeInstalled === true;
    case 'qoder':
      return deps.qoderInstalled === true;
    case 'freebuff':
      return deps.freebuffInstalled === true;
    case 'cursor':
      return deps.cursorInstalled === true;
    default:
      return true;
  }
}

/** Enabled AND available — what the sidebar and the router go by. */
export function availableModules(
  enabled: ModuleId[],
  deps: {
    claudeInstalled: boolean;
    opencodeInstalled?: boolean;
    qoderInstalled?: boolean;
    freebuffInstalled?: boolean;
    cursorInstalled?: boolean;
    platform?: string;
  },
): ModuleId[] {
  return enabled.filter((id) => isModuleAvailable(id, deps));
}

/** Normalize the module list read off disk. `settings.json` is user-editable, so
 * this is a trust boundary — and the one place in the app that fails OPEN:
 * failing closed here would render a window with no tabs, which no user could
 * recover from. Unknown ids are dropped (a renamed module can never brick the
 * app) and the result is put back in registry order.
 *
 * `hasPersistedSettings` distinguishes "never chosen" (→ null, show the first-run
 * screen) from "existing install, key not written yet" (→ everything on, no
 * onboarding wall for someone mid-flow). */
/** Module ids that existed before per-install bookkeeping (`knownModules`).
 * Used only for installs whose settings predate that field. */
const BASELINE_KNOWN: ModuleId[] = MODULE_IDS.filter((id) => id !== 'system');

/** Enable modules that this build has but the stored settings never saw.
 *
 * A module that ships after someone installed the app is absent from their
 * saved list — indistinguishable from one they switched off. `knownModules`
 * records what was on offer when the list was written, so only genuinely new
 * modules are added back; anything the user turned off stays off. */
export function migrateModules(
  enabled: ModuleId[],
  known: ModuleId[] | null | undefined,
): ModuleId[] {
  const seen = known ?? BASELINE_KNOWN;
  const added = MODULE_IDS.filter((id) => !seen.includes(id));
  if (added.length === 0) return enabled;
  return MODULE_IDS.filter((id) => enabled.includes(id) || added.includes(id));
}

export function sanitizeModules(raw: unknown, hasPersistedSettings: boolean): ModuleId[] | null {
  if (!Array.isArray(raw)) return hasPersistedSettings ? [...ALL_MODULES] : null;
  const known = MODULE_IDS.filter((id) => raw.includes(id));
  return known.length > 0 ? known : [...ALL_MODULES];
}
