import {
  Archive,
  Clock,
  Container,
  Database,
  FileText,
  FolderTree,
  History,
  KeyRound,
  LayoutGrid,
  ListTree,
  MessagesSquare,
  Network,
  Package,
  Play,
  SlidersHorizontal,
  Terminal,
  Stethoscope,
  type LucideIcon,
} from 'lucide-react';
import type { Tab } from '@/shared/state/uiSlice';

/** The six things this app actually is. Order is nav order. */
export const MODULE_IDS = [
  'homebrew',
  'ports',
  'processes',
  'docker',
  'databases',
  'credentials',
  'chats',
  'profiles',
  'activity',
  'notepad',
  'wsl',
  'system',
  'doctor',
  'claude',
  'opencode',
  'qoder',
  'freebuff',
  'cursor',
] as const;
export type ModuleId = (typeof MODULE_IDS)[number];

/** What a module needs on this machine to be offered at all.
 * Each module may require its own tool to be installed.
 * Homebrew is deliberately NOT a requirement — it can be installed later. */
export type ModuleRequirement = 'claude' | 'opencode' | 'qoder' | 'freebuff' | 'cursor';

export interface NavEntry {
  tab: Tab;
  label: string;
  icon: LucideIcon;
}

export interface ModuleDef {
  id: ModuleId;
  label: string;
  icon: LucideIcon;
  /** The tabs this module owns, in nav order. */
  nav: NavEntry[];
  /** One line: what you get. */
  blurb: string;
  /** One line: what runs while it's on. null = nothing in the background. */
  background: string | null;
  requires?: ModuleRequirement;
  /** A capability that only exists on Windows — hidden elsewhere instead of
   * offering a tab that can only report "unsupported". */
  windowsOnly?: boolean;
  /** Keep the module's tabs routable but give it no sidebar row. Used by the
   * per-tool AI pages: the Agents page lists every tool's conversations and
   * links to its report, so a separate nav row each was pure clutter. */
  hiddenFromNav?: boolean;
}

/** THE registry — the sidebar, the first-run screen and Settings → Features are
 * all derived from this array. Nothing else may define which tabs exist.
 * `settings` deliberately belongs to no module: it must stay reachable however
 * the rest is configured (see visibleNav). */
export const MODULES: ModuleDef[] = [
  {
    id: 'homebrew',
    label: 'Homebrew',
    icon: LayoutGrid,
    nav: [
      { tab: 'services', label: 'Services', icon: LayoutGrid },
      { tab: 'packages', label: 'Packages', icon: Package },
      { tab: 'sessions', label: 'Sessions', icon: Clock },
    ],
    blurb: 'Services, packages and versions.',
    background: 'Checks Homebrew every few seconds and keeps the menu-bar count live.',
  },
  {
    id: 'ports',
    label: 'Ports',
    icon: Network,
    nav: [{ tab: 'ports', label: 'Ports', icon: Network }],
    blurb: "See what's listening, kill what's stuck.",
    background: null,
  },
  {
    id: 'processes',
    label: 'Processes',
    icon: ListTree,
    nav: [{ tab: 'processes', label: 'Processes', icon: ListTree }],
    blurb: 'Everything running, with end-task controls.',
    background: 'Samples process CPU every few seconds while the page is open.',
  },
  {
    id: 'docker',
    label: 'Docker',
    icon: Container,
    nav: [{ tab: 'docker', label: 'Docker', icon: Container }],
    blurb: 'Container state, from the Docker CLI.',
    background: 'Polls Docker every 15 seconds while the page is open.',
  },
  {
    id: 'databases',
    label: 'Databases',
    icon: Database,
    nav: [{ tab: 'databases', label: 'Databases', icon: Database }],
    blurb: 'Your SQLite files and their tables.',
    background: null,
  },
  {
    id: 'credentials',
    label: 'Vault',
    icon: KeyRound,
    nav: [{ tab: 'credentials', label: 'Vault', icon: KeyRound }],
    blurb: 'Passwords and logins, held by the Windows credential vault.',
    background: null,
  },
  {
    id: 'chats',
    label: 'Agents',
    icon: MessagesSquare,
    nav: [{ tab: 'chats', label: 'Agents Chat', icon: MessagesSquare }],
    blurb: 'Every local AI agent conversation in one list.',
    background: null,
  },
  {
    id: 'profiles',
    label: 'Profiles',
    icon: Play,
    nav: [{ tab: 'profiles', label: 'Profiles', icon: Play }],
    blurb: 'Start a group of projects in dependency order.',
    background: null,
  },
  {
    id: 'activity',
    label: 'Activity',
    icon: History,
    nav: [{ tab: 'activity', label: 'Activity', icon: History }],
    blurb: 'What the app started, stopped and changed.',
    background: 'Refreshes every 10 seconds while the page is open.',
  },
  {
    id: 'notepad',
    label: 'Notepad',
    icon: FileText,
    nav: [{ tab: 'notepad', label: 'Notepad', icon: FileText }],
    blurb: 'Plain-text editing that keeps encoding and line endings intact.',
    background: null,
  },
  {
    id: 'wsl',
    label: 'WSL',
    icon: Terminal,
    nav: [{ tab: 'wsl', label: 'WSL', icon: Terminal }],
    blurb: 'Linux distros on this machine — state, start, terminate.',
    background: null,
    windowsOnly: true,
  },
  {
    id: 'system',
    label: 'System',
    icon: SlidersHorizontal,
    nav: [
      { tab: 'hosts', label: 'Hosts file', icon: Network },
      { tab: 'env', label: 'Environment', icon: SlidersHorizontal },
      { tab: 'startup', label: 'Startup', icon: Play },
      { tab: 'files', label: 'Files', icon: FolderTree },
    ],
    blurb: 'Hosts overrides, PATH and variables, sign-in programs, temp files.',
    background: null,
    windowsOnly: true,
  },
  {
    id: 'doctor',
    label: 'Doctor',
    icon: Stethoscope,
    nav: [{ tab: 'doctor', label: 'Doctor', icon: Stethoscope }],
    blurb: 'Read-only machine health checks and cleanup.',
    background: 'Optional daily VSCode cleanup while the app sits in the tray.',
  },
  {
    id: 'claude',
    label: 'Claude Chats',
    icon: Archive,
    nav: [{ tab: 'archiver', label: 'Claude Chats', icon: Archive }],
    blurb: 'Browse and archive your Claude Code history.',
    background: 'Optional daily chat archiving while the app sits in the tray.',
    requires: 'claude',
    hiddenFromNav: true,
  },
  {
    id: 'opencode',
    label: 'OpenCode',
    icon: Stethoscope,
    nav: [{ tab: 'opencode', label: 'OpenCode', icon: Stethoscope }],
    blurb: 'AI-assisted code editing and completion.',
    background: 'Optional real-time code suggestions while the app sits in the tray.',
    requires: 'opencode',
    hiddenFromNav: true,
  },
  {
    id: 'qoder',
    label: 'Qoder',
    icon: Package,
    nav: [{ tab: 'qoder', label: 'Qoder', icon: Package }],
    blurb: 'AI code generation and refactoring.',
    background: 'Optional background code generation while the app sits in the tray.',
    requires: 'qoder',
    hiddenFromNav: true,
  },
  {
    id: 'freebuff',
    label: 'Freebuff',
    icon: Archive,
    nav: [{ tab: 'freebuff', label: 'Freebuff', icon: Archive }],
    blurb: 'Free AI coding assistance.',
    background: 'Optional AI assistance while the app sits in the tray.',
    requires: 'freebuff',
    hiddenFromNav: true,
  },
  {
    id: 'cursor',
    label: 'Cursor',
    icon: Network,
    nav: [{ tab: 'cursor', label: 'Cursor', icon: Network }],
    blurb: 'AI-powered code editor.',
    background: 'Optional AI code completion while the app sits in the tray.',
    requires: 'cursor',
    hiddenFromNav: true,
  },
];

export const moduleById = (id: ModuleId): ModuleDef =>
  MODULES.find((m) => m.id === id) ?? MODULES[0];
