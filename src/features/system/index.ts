export { HostsPage } from './pages/HostsPage';
export { EnvPage } from './pages/EnvPage';
export { StartupPage } from './pages/StartupPage';
export { FilesPage } from './pages/FilesPage';
export type {
  Env,
  EnvVar,
  HostsEntry,
  HostsFile,
  PathEntry,
  StartupItem,
} from './api/system.schema';
export type { FixedDrive, TempCleanReport, TempLocation, TempScan } from './api/temp.schema';
export type { FileEntry, FileListing, LogicalDrive } from './api/files.schema';
