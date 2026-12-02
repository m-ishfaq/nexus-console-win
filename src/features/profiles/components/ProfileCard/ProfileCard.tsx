import type { ReactNode } from 'react';
import {
  Code2,
  Globe2,
  Pencil,
  Play,
  Server,
  Square,
  TerminalSquare,
  Trash2,
  Zap,
} from 'lucide-react';
import { Button } from '@/shared/ui/Button';
import { StatusChip } from '@/shared/ui/StatusChip';
import type { ProjectRecord } from '@/shared/state/projectsSlice';
import type { Profile } from '../../api/profiles.schema';

const EDITOR_LABEL: Record<string, string> = {
  vscode: 'VS Code',
  cursor: 'Cursor',
  qoder: 'Qoder',
};

const Chip = ({
  children,
  title,
  muted,
}: {
  children: ReactNode;
  title?: string;
  muted?: boolean;
}) => (
  <span
    title={title}
    className={`inline-flex max-w-[16rem] items-center gap-1 rounded border border-border px-1.5 py-0.5 text-[11px] ${
      muted ? 'text-fg-subtle' : 'text-fg-muted'
    }`}
  >
    {children}
  </span>
);

/** One saved profile, showing everything it will do before it is started:
 * projects (with the port each run actually holds), services, ordering and the
 * "after starting" actions. */
export const ProfileCard = ({
  profile,
  projects,
  services,
  dependencyName,
  runPort,
  busy,
  onToggle,
  onEdit,
  onDelete,
}: {
  profile: Profile;
  projects: ProjectRecord[];
  services: { name: string; running: boolean }[];
  dependencyName: (id: string) => string;
  runPort: (path: string) => number | null;
  busy: boolean;
  onToggle: () => void;
  onEdit: () => void;
  onDelete: () => void;
}) => {
  const nameOf = (path: string) => projects.find((project) => project.path === path)?.name ?? path;
  const missing = (path: string) =>
    projects.find((project) => project.path === path)?.missing === true;

  return (
    <li className="border-b border-border px-4 py-3 last:border-b-0">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="min-w-0 flex-1">
          <p className="flex items-center gap-2 text-sm font-medium text-fg">
            {profile.name}
            <StatusChip status={profile.running ? 'running' : 'stopped'} />
            <span className="text-xs font-normal text-fg-subtle">
              {profile.projects.length} project{profile.projects.length === 1 ? '' : 's'}
              {profile.services.length > 0 &&
                ` · ${profile.services.length} service${profile.services.length === 1 ? '' : 's'}`}
            </span>
          </p>

          <div className="mt-1.5 flex flex-wrap items-center gap-1.5">
            {profile.projects.map((path) => {
              const port = runPort(path);
              return (
                <Chip key={path} title={path} muted={missing(path)}>
                  {nameOf(path)}
                  {missing(path) && <span className="text-danger">missing</span>}
                  {port != null && <span className="text-fg-subtle">:{port}</span>}
                </Chip>
              );
            })}
          </div>

          {profile.services.length > 0 && (
            <div className="mt-1.5 flex flex-wrap items-center gap-1.5">
              <Server className="h-3 w-3 text-fg-subtle" aria-hidden />
              {profile.services.map((name) => {
                const live = services.find((service) => service.name === name);
                return (
                  <Chip
                    key={name}
                    muted={!live?.running}
                    title={live ? live.name : `${name} (not installed)`}
                  >
                    {name}
                    {live && <span className="text-fg-subtle">{live.running ? 'up' : 'down'}</span>}
                  </Chip>
                );
              })}
            </div>
          )}

          <div className="mt-1.5 flex flex-wrap items-center gap-2 text-[11px] text-fg-subtle">
            {profile.dependencies.length > 0 && (
              <span>Starts after {profile.dependencies.map(dependencyName).join(', ')}</span>
            )}
            {profile.openInIde && (
              <span className="inline-flex items-center gap-1">
                <Code2 className="h-3 w-3" aria-hidden />
                Opens {EDITOR_LABEL[profile.ide ?? ''] ?? 'the default editor'}
              </span>
            )}
            {profile.openInBrowser && (
              <span className="inline-flex items-center gap-1">
                <Globe2 className="h-3 w-3" aria-hidden />
                Opens the browser
              </span>
            )}
            {profile.openInTerminal && (
              <span className="inline-flex items-center gap-1">
                <TerminalSquare className="h-3 w-3" aria-hidden />
                Opens a cmd window
              </span>
            )}
            {profile.autoStart && (
              <span className="inline-flex items-center gap-1">
                <Zap className="h-3 w-3" aria-hidden />
                Starts with Nexus
              </span>
            )}
            {profile.dependencies.length === 0 &&
              !profile.openInIde &&
              !profile.openInBrowser &&
              !profile.openInTerminal &&
              !profile.autoStart &&
              profile.services.length === 0 && <span>Projects only</span>}
          </div>
        </div>

        <div className="flex shrink-0 items-center gap-1">
          <Button variant="secondary" size="sm" onClick={onToggle} disabled={busy}>
            {profile.running ? (
              <>
                <Square className="h-3.5 w-3.5" /> Stop
              </>
            ) : (
              <>
                <Play className="h-3.5 w-3.5" /> Start
              </>
            )}
          </Button>
          <Button
            variant="ghost"
            size="sm"
            onClick={onEdit}
            disabled={busy}
            aria-label={`Edit ${profile.name}`}
            title="Edit this profile"
          >
            <Pencil className="h-3.5 w-3.5" />
          </Button>
          <Button
            variant="dangerGhost"
            size="sm"
            onClick={onDelete}
            disabled={busy}
            aria-label={`Delete ${profile.name}`}
            title="Delete this profile"
          >
            <Trash2 className="h-3.5 w-3.5" />
          </Button>
        </div>
      </div>
    </li>
  );
};
