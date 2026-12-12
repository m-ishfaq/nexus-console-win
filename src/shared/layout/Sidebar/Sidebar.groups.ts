import type { NavEntry } from '@/shared/modules';
import type { Tab } from '@/shared/state/uiSlice';

export interface NavSection {
  id: string;
  /** `null` for the top run of core destinations — a heading there would only
   * repeat what the app name already says. */
  label: string | null;
  items: NavEntry[];
}

/** How the sidebar groups the modules the user enabled. This is a presentation
 * decision, so it lives with the layout, not in the module registry: adding a
 * module never requires editing this file, and an unknown tab falls into a
 * trailing "More" section instead of disappearing. */
const SECTIONS: { id: string; label: string | null; tabs: Tab[] }[] = [
  {
    id: 'workspace',
    label: null,
    tabs: ['dashboard', 'projects', 'activity', 'notepad'],
  },
  {
    id: 'environment',
    label: 'Environment',
    tabs: ['services', 'packages', 'sessions', 'ports', 'processes', 'docker'],
  },
  {
    id: 'data',
    label: 'Data & access',
    tabs: ['databases', 'credentials', 'chats', 'profiles'],
  },
  {
    id: 'system',
    label: 'System',
    tabs: ['wsl', 'hosts', 'env', 'startup', 'files', 'doctor'],
  },
  {
    id: 'settings',
    label: null,
    tabs: ['settings'],
  },
];

/** Split the visible nav into sections while keeping the registry's order for
 * anything the map does not name. Empty sections are dropped, so a user who
 * switched a whole group off never sees a bare heading. */
export function groupNav(nav: NavEntry[]): NavSection[] {
  const byTab = new Map(nav.map((entry) => [entry.tab, entry]));
  const placed = new Set<Tab>();
  const sections: NavSection[] = [];

  for (const section of SECTIONS) {
    const items = section.tabs
      .map((tab) => byTab.get(tab))
      .filter((entry): entry is NavEntry => entry != null);
    if (items.length === 0) continue;
    items.forEach((entry) => placed.add(entry.tab));
    sections.push({ id: section.id, label: section.label, items });
  }

  const leftover = nav.filter((entry) => !placed.has(entry.tab));
  if (leftover.length > 0) {
    sections.push({ id: 'more', label: 'More', items: leftover });
  }
  return sections;
}
