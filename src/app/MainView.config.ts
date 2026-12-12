import { lazy, type ComponentType } from 'react';
import type { Tab } from '@/shared/state/uiSlice';

// Lazy pages. `.then(m => ({ default }))` keeps named exports (no default export
// in feature code) while satisfying React.lazy's default-import contract.
export const PAGES: Record<Tab, ComponentType> = {
  dashboard: lazy(() => import('@/features/dashboard').then((m) => ({ default: m.DashboardPage }))),
  projects: lazy(() => import('@/features/projects').then((m) => ({ default: m.ProjectsPage }))),
  services: lazy(() => import('@/features/services').then((m) => ({ default: m.ServicesPage }))),
  packages: lazy(() => import('@/features/packages').then((m) => ({ default: m.PackagesPage }))),
  ports: lazy(() => import('@/features/ports').then((m) => ({ default: m.PortsPage }))),
  processes: lazy(() => import('@/features/processes').then((m) => ({ default: m.ProcessesPage }))),
  sessions: lazy(() => import('@/features/sessions').then((m) => ({ default: m.SessionsPage }))),
  doctor: lazy(() => import('@/features/doctor').then((m) => ({ default: m.DoctorPage }))),
  archiver: lazy(() => import('@/features/archiver').then((m) => ({ default: m.ArchiverPage }))),
  opencode: lazy(() => import('@/features/opencode').then((m) => ({ default: m.OpenCodePage }))),
  qoder: lazy(() => import('@/features/qoder').then((m) => ({ default: m.QoderPage }))),
  freebuff: lazy(() => import('@/features/freebuff').then((m) => ({ default: m.FreebuffPage }))),
  cursor: lazy(() => import('@/features/cursor').then((m) => ({ default: m.CursorPage }))),
  docker: lazy(() => import('@/features/docker').then((m) => ({ default: m.DockerPage }))),
  databases: lazy(() => import('@/features/databases').then((m) => ({ default: m.DatabasesPage }))),
  credentials: lazy(() =>
    import('@/features/credentials').then((m) => ({ default: m.CredentialsPage })),
  ),
  chats: lazy(() => import('@/features/chats').then((m) => ({ default: m.ChatsPage }))),
  profiles: lazy(() => import('@/features/profiles').then((m) => ({ default: m.ProfilesPage }))),
  activity: lazy(() => import('@/features/activity').then((m) => ({ default: m.ActivityPage }))),
  notepad: lazy(() => import('@/features/notepad').then((m) => ({ default: m.NotepadPage }))),
  wsl: lazy(() => import('@/features/wsl').then((m) => ({ default: m.WslPage }))),
  hosts: lazy(() => import('@/features/system').then((m) => ({ default: m.HostsPage }))),
  env: lazy(() => import('@/features/system').then((m) => ({ default: m.EnvPage }))),
  startup: lazy(() => import('@/features/system').then((m) => ({ default: m.StartupPage }))),
  files: lazy(() => import('@/features/system').then((m) => ({ default: m.FilesPage }))),
  settings: lazy(() => import('@/features/settings').then((m) => ({ default: m.SettingsPage }))),
};
