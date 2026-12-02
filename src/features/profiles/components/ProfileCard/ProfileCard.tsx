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
import { cn } from '@/shared/lib/cn';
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
    className={cn(
      'inline-flex max-w-[16rem] items-center gap-1 rounded-md px-1.5 py-0.5 text-[11px] ring-1',
      muted ? 'bg-list/50 text-fg-subtle ring-border' : 'bg-paper text-fg-muted ring-border',
    )}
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

  const hasAfterStart =
    profile.dependencies.length > 0 ||
    profile.openInIde ||
    profile.openInBrowser ||
    profile.openInTerminal ||
    profile.autoStart ||
    profile.services.length > 0;

  return (
    <li
      className={cn(
        'group border-b border-border px-4 py-3.5 transition-colors last:border-b-0 hover:bg-list/30',
        profile.running && 'bg-running-soft/20',
      )}
    >
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="flex min-w-0 flex-1 items-start gap-3">
          <span
            aria-hidden
            className={cn(
              'flex h-9 w-9 shrink-0 items-center justify-center rounded-lg ring-1',
              profile.running
                ? 'bg-running-soft text-running ring-running/20'
                : 'bg-accent-soft text-accent ring-accent/15',
            )}
          >
            <Play className="h-4 w-4" />
          </span>

          <div className="min-w-0 flex-1">
            <div className="flex flex-wrap items-center gap-2">
              <p className="truncate text-sm font-medium text-fg">{profile.name}</p>
              <StatusChip status={profile.running ? 'running' : 'stopped'} />
              <span className="text-[11px] text-fg-subtle tabular-nums">
                {profile.projects.length} project{profile.projects.length === 1 ? '' : 's'}
                {profile.services.length > 0 &&
                  ` · ${profile.services.length} service${profile.services.length === 1 ? '' : 's'}`}
              </span>
            </div>

            {profile.projects.length > 0 && (
              <div className="mt-1.5 flex flex-wrap items-center gap-1.5">
                {profile.projects.map((path) => {
                  const port = runPort(path);
                  return (
                    <Chip key={path} title={path} muted={missing(path)}>
                      {nameOf(path)}
                      {missing(path) && <span className="text-danger">missing</span>}
                      {port != null && (
                        <span className="font-mono text-[10.5px] text-running">:{port}</span>
                      )}
                    </Chip>
                  );
                })}
              </div>
            )}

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
                      {live && (
                        <span
                          className={cn(
                            'text-[10px] font-medium uppercase',
                            live.running ? 'text-running' : 'text-fg-subtle',
                          )}
                        >
                          {live.running ? 'up' : 'down'}
                        </span>
                      )}
                    </Chip>
                  );
                })}
              </div>
            )}

            <div className="mt-1.5 flex flex-wrap items-center gap-x-3 gap-y-1 text-[11px] text-fg-subtle">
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
                <span className="inline-flex items-center gap-1 text-accent">
                  <Zap className="h-3 w-3" aria-hidden />
                  Starts with Nexus
                </span>
              )}
              {!hasAfterStart && <span>Projects only</span>}
            </div>
          </div>
        </div>

        <div className="flex shrink-0 items-center gap-1">
          <Button
            variant={profile.running ? 'dangerGhost' : 'secondary'}
            size="sm"
            onClick={onToggle}
            disabled={busy}
          >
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
