import { useEffect, useRef, useState } from 'react';
import { toast } from 'sonner';
import {
  Activity,
  Atom,
  Code2,
  ExternalLink,
  FileText,
  Flame,
  FolderKanban,
  FolderOpen,
  FolderSearch,
  Hexagon,
  Network,
  Play,
  Plus,
  RefreshCw,
  Square,
  TerminalSquare,
  Trash2,
  Triangle,
  TriangleAlert,
  Zap,
  type LucideIcon,
} from 'lucide-react';
import { cn } from '@/shared/lib/cn';
import { IpcError, type ProjectKind, type ProjectRun } from '@/shared/tauri';
import { formatDuration } from '@/shared/lib/format';
import { Button } from '@/shared/ui/Button';
import { EmptyState } from '@/shared/ui/EmptyState';
import { Spinner } from '@/shared/ui/Spinner';
import { Tooltip } from '@/shared/ui/Tooltip';
import type { ProjectRecord } from '@/shared/state/projectsSlice';
import { GitBadge } from '@/features/projects/components/GitBadge';
import { usePortConflicts } from '@/features/ports/api/usePortConflicts';
import type { PortConflict } from '@/features/ports/api/ports.schema';
import {
  useAddProject,
  useLaunchProject,
  useOpenProjectInEditor,
  useOpenProjectUrl,
  useProjectOutput,
  useProjectRuns,
  useExportProjectLog,
  useRevealProjectLog,
  useProjects,
  useProjectsHydrated,
  useRefreshProjects,
  useRemoveProject,
  useStopProject,
} from '../../api/useProjects';

const KIND_META: Record<ProjectKind, { label: string; icon: LucideIcon; tone: string }> = {
  laravel: { label: 'Laravel', icon: Flame, tone: 'bg-danger-soft text-danger' },
  next: { label: 'Next.js', icon: Triangle, tone: 'bg-list text-fg' },
  vite: { label: 'Vite', icon: Zap, tone: 'bg-warn-soft text-warn' },
  react: { label: 'React', icon: Atom, tone: 'bg-accent-2-soft text-accent-2' },
  node: { label: 'Node', icon: Hexagon, tone: 'bg-running-soft text-running' },
  php: { label: 'PHP', icon: Code2, tone: 'bg-accent-soft text-accent' },
  unknown: { label: 'Unrecognized', icon: FolderSearch, tone: 'bg-list text-fg-subtle' },
};

const errorText = (error: unknown): string =>
  error instanceof IpcError || error instanceof Error
    ? error.message
    : 'Could not inspect that folder';

const iconButton = 'h-8 w-8';

/** Running/stopped/missing is the first thing the card has to say, so it gets
 * a dot and a tint instead of a grey word in the footer. */
const ProjectStatus = ({ run, missing }: { run?: ProjectRun; missing?: boolean }) => (
  <span
    className={cn(
      'inline-flex shrink-0 items-center gap-1 rounded-full px-2 py-0.5 text-[10.5px] font-medium',
      run
        ? 'bg-running-soft text-running'
        : missing
          ? 'bg-warn-soft text-warn'
          : 'bg-stopped-soft text-stopped',
    )}
  >
    <span
      aria-hidden
      className={cn(
        'h-1.5 w-1.5 rounded-full',
        run ? 'bg-running-dot' : missing ? 'bg-warn-dot' : 'bg-stopped-dot',
      )}
    />
    {run ? 'Running' : missing ? 'Missing' : 'Stopped'}
  </span>
);

const StatTile = ({
  icon,
  label,
  value,
  tone,
}: {
  icon: React.ReactNode;
  label: string;
  value: number;
  tone: string;
}) => (
  <div className="flex items-center gap-3 rounded-xl border border-border bg-paper px-4 py-3 shadow-card">
    <span
      className={cn('flex h-9 w-9 shrink-0 items-center justify-center rounded-lg', tone)}
      aria-hidden
    >
      {icon}
    </span>
    <div className="min-w-0">
      <div className="text-[10.5px] font-medium tracking-wider text-fg-subtle uppercase">
        {label}
      </div>
      <div className="text-lg leading-tight font-semibold text-fg tabular-nums">{value}</div>
    </div>
  </div>
);

interface ProjectCardProps {
  project: ProjectRecord;
  run: ProjectRun | undefined;
  busy: boolean;
  /** A foreign listener currently holding the detected port, if any. */
  conflict: PortConflict | undefined;
  onStart: () => void;
  onStop: () => void;
  onRemove: () => void;
}

const ProjectCard = ({
  project,
  run,
  busy,
  conflict,
  onStart,
  onStop,
  onRemove,
}: ProjectCardProps) => {
  const canStart = Boolean(project.devCommand) && !project.missing;
  const [showOutput, setShowOutput] = useState(false);
  const output = useProjectOutput(project.path, showOutput, Boolean(run));
  const openUrl = useOpenProjectUrl();
  const openEditor = useOpenProjectInEditor();
  const revealLog = useRevealProjectLog();
  const exportLog = useExportProjectLog();
  const logRef = useRef<HTMLPreElement>(null);
  const lineCount = output.data?.length ?? 0;
  const kind = KIND_META[project.kind];
  const KindIcon = kind.icon;

  // Follow the tail while it streams; only when the panel is open.
  useEffect(() => {
    if (!showOutput) return;
    const el = logRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [lineCount, showOutput]);

  return (
    <article className="flex flex-col overflow-hidden rounded-xl border border-border bg-paper shadow-card transition-colors hover:border-border-strong">
      <div className="p-4">
        <div className="flex items-start gap-3">
          <span
            className={cn(
              'flex h-10 w-10 shrink-0 items-center justify-center rounded-xl',
              kind.tone,
            )}
            aria-hidden
          >
            <KindIcon className="h-5 w-5" />
          </span>
          <div className="min-w-0 flex-1">
            <div className="flex flex-wrap items-center gap-2">
              <h2 className="truncate text-sm font-semibold text-fg" title={project.name}>
                {project.name}
              </h2>
              <ProjectStatus run={run} missing={project.missing} />
            </div>
            <p className="truncate font-mono text-[11px] text-fg-subtle" title={project.path}>
              {project.path}
            </p>
            <div className="mt-1.5 flex flex-wrap items-center gap-1.5">
              <span className="rounded-md bg-list px-1.5 py-0.5 text-[10.5px] font-medium text-fg-muted">
                {kind.label}
              </span>
              <GitBadge path={project.path} enabled={!project.missing} />
              {run && (
                <span className="font-mono text-[10.5px] text-fg-subtle tabular-nums">
                  pid {run.pid}
                </span>
              )}
            </div>
          </div>
        </div>

        {project.missing && (
          <p className="mt-3 flex items-start gap-2 rounded-md bg-warn-soft px-2.5 py-2 text-xs text-warn">
            <TriangleAlert className="mt-0.5 h-3.5 w-3.5 shrink-0" aria-hidden />
            <span>This folder is no longer there. Reconnect the drive, or remove the project.</span>
          </p>
        )}

        <dl className="mt-3 grid grid-cols-2 gap-2 text-xs">
          <div className="col-span-2 rounded-lg border border-border/60 bg-list/30 px-2.5 py-2">
            <dt className="text-[10.5px] font-medium tracking-wider text-fg-subtle uppercase">
              Command
            </dt>
            <dd className="mt-0.5 min-w-0">
              {project.devCommand ? (
                <code
                  className="block truncate font-mono text-[11.5px] text-fg"
                  title={project.devCommand}
                >
                  {project.devCommand}
                </code>
              ) : (
                <span className="text-fg-muted">No dev command detected</span>
              )}
            </dd>
          </div>
          <div className="rounded-lg border border-border/60 bg-list/30 px-2.5 py-2">
            <dt className="flex items-center gap-1 text-[10.5px] font-medium tracking-wider text-fg-subtle uppercase">
              <Network className="h-3 w-3" aria-hidden />
              Port
            </dt>
            <dd className="mt-0.5 font-mono text-fg-muted">
              {run?.port != null ? (
                <>
                  :{run.port} <span className="text-[10px] text-accent">live</span>
                </>
              ) : project.port != null ? (
                <>
                  :{project.port} <span className="text-[10px] text-fg-subtle">detected</span>
                </>
              ) : (
                '—'
              )}
            </dd>
          </div>
          <div className="rounded-lg border border-border/60 bg-list/30 px-2.5 py-2">
            <dt
              className="text-[10.5px] font-medium tracking-wider text-fg-subtle uppercase"
              title="Detected from JavaScript lockfiles. Laravel and PHP apps often use npm for their frontend assets."
            >
              JS package
            </dt>
            <dd className="mt-0.5 flex items-baseline gap-1 text-fg-muted">
              {project.packageManager ?? '—'}
              {project.packageManager && (project.kind === 'laravel' || project.kind === 'php') && (
                <span className="text-[10px] text-fg-subtle">frontend</span>
              )}
            </dd>
          </div>
        </dl>

        {!run && conflict && (
          <p className="mt-3 flex items-start gap-2 rounded-md bg-warn-soft px-2.5 py-2 text-xs text-warn">
            <TriangleAlert className="mt-0.5 h-3.5 w-3.5 shrink-0" aria-hidden />
            <span>
              Port :{project.port} is currently used by {conflict.name} (pid {conflict.pid}).
              Starting this project will move it to the next free port.
            </span>
          </p>
        )}

        {showOutput && (
          <div className="mt-3 overflow-hidden rounded-lg border border-border bg-list">
            <div className="flex items-center justify-between gap-2 border-b border-border px-2 py-1">
              <span className="truncate text-[11px] text-fg-subtle">
                Live window · the whole log is kept on disk
              </span>
              <div className="flex shrink-0 items-center gap-1">
                <Button
                  variant="ghost"
                  size="sm"
                  disabled={revealLog.isPending}
                  onClick={() =>
                    revealLog.mutate(project.path, {
                      onError: (error) => toast.error(error.message),
                    })
                  }
                  title="Show the full log file in your file manager"
                >
                  <FolderOpen className="h-3.5 w-3.5" />
                  Show file
                </Button>
                <Button
                  variant="ghost"
                  size="sm"
                  disabled={exportLog.isPending}
                  onClick={() =>
                    exportLog.mutate(project.path, {
                      onSuccess: (saved) => {
                        if (saved) toast.success(`Log exported to ${saved}`);
                      },
                      onError: (error) => toast.error(error.message),
                    })
                  }
                  title="Copy the full log to a file you choose"
                >
                  <FileText className="h-3.5 w-3.5" />
                  Export
                </Button>
              </div>
            </div>
            {output.isPending ? (
              <div className="p-3">
                <Spinner className="h-3.5 w-3.5" />
              </div>
            ) : (
              <pre
                ref={logRef}
                className="max-h-48 overflow-auto p-2.5 font-mono text-[11px] leading-relaxed break-words whitespace-pre-wrap text-fg-muted"
              >
                {lineCount > 0 ? output.data?.join('\n') : 'No output yet.'}
              </pre>
            )}
          </div>
        )}
      </div>

      <div className="mt-auto flex flex-wrap items-center justify-between gap-2 border-t border-border/70 px-4 py-2.5">
        <span className="min-w-0 text-[11.5px] text-fg-muted tabular-nums">
          {run ? (
            <span className="inline-flex items-center gap-1.5">
              <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-running-dot" aria-hidden />
              Running · {formatDuration(run.uptimeSecs)}
              {run.port != null && ` · :${run.port}`}
            </span>
          ) : project.missing ? (
            'Folder unavailable'
          ) : (
            'Not running'
          )}
        </span>

        <div className="flex shrink-0 flex-wrap items-center gap-1">
          {run?.port != null && (
            <Button
              variant="secondary"
              size="sm"
              className="h-8"
              disabled={openUrl.isPending}
              onClick={() => openUrl.mutate(run.port!)}
              title={`Open http://127.0.0.1:${run.port} in the browser`}
            >
              <ExternalLink className="h-3.5 w-3.5" />
              Open
            </Button>
          )}
          <Tooltip title="Open in your editor">
            <Button
              variant="ghost"
              size="icon"
              className={iconButton}
              disabled={openEditor.isPending || project.missing}
              onClick={() => openEditor.mutate({ path: project.path })}
              aria-label={`Open ${project.name} in your editor`}
            >
              <Code2 className="h-4 w-4" />
            </Button>
          </Tooltip>
          <Button
            variant="ghost"
            size="sm"
            className="h-8"
            onClick={() => setShowOutput((open) => !open)}
            aria-expanded={showOutput}
            title={showOutput ? 'Hide output' : 'Show output'}
          >
            <TerminalSquare className="h-3.5 w-3.5" />
            {showOutput ? 'Hide' : 'Output'}
          </Button>
          {run ? (
            <Button
              variant="dangerOutline"
              size="sm"
              className="h-8"
              onClick={onStop}
              disabled={busy}
            >
              {busy ? (
                <Spinner className="h-3.5 w-3.5 text-current" />
              ) : (
                <Square className="h-3.5 w-3.5" />
              )}
              Stop
            </Button>
          ) : (
            <Button
              variant="primaryOutline"
              size="sm"
              className="h-8"
              onClick={onStart}
              disabled={busy || !canStart}
              title={canStart ? 'Start under supervision' : 'No runnable dev command detected'}
            >
              {busy ? (
                <Spinner className="h-3.5 w-3.5 text-current" />
              ) : (
                <Play className="h-3.5 w-3.5" />
              )}
              Start
            </Button>
          )}
          <Tooltip title="Remove from projects">
            <Button
              variant="dangerGhost"
              size="icon"
              className={iconButton}
              onClick={onRemove}
              aria-label={`Remove ${project.name}`}
            >
              <Trash2 className="h-4 w-4" />
            </Button>
          </Tooltip>
        </div>
      </div>
    </article>
  );
};

export const ProjectsPage = () => {
  const projects = useProjects();
  const hydrated = useProjectsHydrated();
  const runs = useProjectRuns();
  const add = useAddProject();
  const refresh = useRefreshProjects();
  const launch = useLaunchProject();
  const stop = useStopProject();
  const remove = useRemoveProject();

  const runByPath = new Map((runs.data ?? []).map((run) => [run.path, run]));
  const projectPaths = new Set(projects.map((project) => project.path));
  const runningRuns = (runs.data ?? []).filter((run) => projectPaths.has(run.path));

  // Warn about a detected port that something else is already holding, so a
  // project card never claims a port it hasn't actually bound.
  const projectPorts = projects.map((p) => p.port).filter((p): p is number => p != null);
  const ownPids = (runs.data ?? []).map((run) => run.pid);
  const { data: conflictData } = usePortConflicts(projectPorts, ownPids);
  const conflictByPort = new Map((conflictData ?? []).map((c) => [c.port, c]));
  const busyFor = (path: string) =>
    (launch.isPending && launch.variables?.path === path) ||
    (stop.isPending && stop.variables?.path === path);

  const conflictCount = projects.filter(
    (project) =>
      !runByPath.get(project.path) && project.port != null && conflictByPort.has(project.port),
  ).length;
  const missingCount = projects.filter((project) => project.missing).length;

  return (
    <div className="flex h-full flex-col">
      <header className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper/50 px-6 py-4 backdrop-blur-xl">
        <div>
          <h1 className="text-lg font-semibold tracking-tight text-fg">Projects</h1>
          <p className="text-sm text-fg-muted">
            Register a folder to see how it runs. Starting one is supervised: Stop kills that
            project&apos;s process tree, nothing else.
          </p>
        </div>
        <div className="flex items-center gap-2">
          <Button
            variant="secondary"
            size="sm"
            onClick={() => refresh.mutate(projects)}
            disabled={refresh.isPending || projects.length === 0}
          >
            {refresh.isPending ? (
              <Spinner className="h-3.5 w-3.5 text-current" />
            ) : (
              <RefreshCw className="h-3.5 w-3.5" />
            )}
            Refresh
          </Button>
          <Button size="sm" onClick={() => add.mutate()} disabled={add.isPending}>
            {add.isPending ? (
              <Spinner className="h-3.5 w-3.5 text-current" />
            ) : (
              <Plus className="h-3.5 w-3.5" />
            )}
            Add project
          </Button>
        </div>
      </header>

      <div className="min-h-0 flex-1 overflow-auto p-6">
        <div className="flex w-full flex-col gap-4">
          {add.isError && (
            <div className="rounded-lg border border-danger/30 bg-danger-soft px-4 py-3 text-sm text-danger">
              {errorText(add.error)}
            </div>
          )}

          {!hydrated ? (
            <div className="grid grid-cols-1 gap-4 xl:grid-cols-2">
              {[0, 1].map((i) => (
                <div
                  key={i}
                  className="h-52 animate-pulse rounded-xl border border-border bg-paper"
                  aria-hidden
                />
              ))}
            </div>
          ) : projects.length === 0 ? (
            <div className="rounded-xl border border-border bg-paper">
              <EmptyState
                icon={<FolderKanban className="h-8 w-8" />}
                title="No projects yet"
                description="Choose a project folder. Detection is read-only and works offline."
                action={
                  <Button size="sm" onClick={() => add.mutate()} disabled={add.isPending}>
                    <Plus className="h-3.5 w-3.5" />
                    Select a folder…
                  </Button>
                }
              />
            </div>
          ) : (
            <>
              <section className="grid grid-cols-2 gap-3 xl:grid-cols-4">
                <StatTile
                  icon={<FolderKanban className="h-4 w-4" />}
                  label="Projects"
                  value={projects.length}
                  tone="bg-accent-soft text-accent"
                />
                <StatTile
                  icon={<Play className="h-4 w-4" />}
                  label="Running now"
                  value={runningRuns.length}
                  tone="bg-running-soft text-running"
                />
                <StatTile
                  icon={<Network className="h-4 w-4" />}
                  label="Detected ports"
                  value={projectPorts.length}
                  tone="bg-accent-2-soft text-accent-2"
                />
                <StatTile
                  icon={<TriangleAlert className="h-4 w-4" />}
                  label="Needs attention"
                  value={conflictCount + missingCount}
                  tone={
                    conflictCount + missingCount > 0
                      ? 'bg-warn-soft text-warn'
                      : 'bg-list text-fg-subtle'
                  }
                />
              </section>

              <section className="grid grid-cols-1 gap-4 xl:grid-cols-2">
                {projects.map((project) => (
                  <ProjectCard
                    key={project.path}
                    project={project}
                    run={runByPath.get(project.path)}
                    conflict={project.port != null ? conflictByPort.get(project.port) : undefined}
                    busy={busyFor(project.path)}
                    onStart={() =>
                      launch.mutate({ path: project.path, command: project.devCommand!.trim() })
                    }
                    onStop={() => stop.mutate({ path: project.path, name: project.name })}
                    onRemove={() => remove(project.path)}
                  />
                ))}
              </section>

              <section className="overflow-hidden rounded-xl border border-border bg-paper shadow-card">
                <header className="flex flex-wrap items-center justify-between gap-2 border-b border-border px-4 py-2.5">
                  <h2 className="flex items-center gap-2 text-sm font-semibold text-fg">
                    <Activity className="h-4 w-4 text-fg-subtle" aria-hidden />
                    Supervised processes
                    <span className="font-normal text-fg-subtle tabular-nums">
                      {runningRuns.length} running
                    </span>
                  </h2>
                  <span className="text-[11px] text-fg-subtle">
                    Nexus stops only the process tree it started
                  </span>
                </header>
                {runningRuns.length === 0 ? (
                  <p className="px-4 py-4 text-sm text-fg-subtle">
                    Nothing is running. Start a project and it shows up here with its pid, port and
                    uptime.
                  </p>
                ) : (
                  <ul className="divide-y divide-border/60">
                    {runningRuns.map((run) => {
                      const project = projects.find((entry) => entry.path === run.path);
                      return (
                        <li
                          key={run.path}
                          className="flex flex-wrap items-center gap-3 px-4 py-2.5"
                        >
                          <span
                            aria-hidden
                            className="h-1.5 w-1.5 shrink-0 rounded-full bg-running-dot"
                          />
                          <span className="min-w-0 flex-1 truncate text-[13px] font-medium text-fg">
                            {project?.name ?? run.path}
                          </span>
                          <span className="text-[11px] text-fg-subtle tabular-nums">
                            pid {run.pid} · {formatDuration(run.uptimeSecs)}
                          </span>
                          {run.port != null && (
                            <span className="font-mono text-[11px] text-accent tabular-nums">
                              :{run.port}
                            </span>
                          )}
                          <Button
                            variant="dangerGhost"
                            size="sm"
                            className="h-8"
                            disabled={busyFor(run.path)}
                            onClick={() =>
                              stop.mutate({
                                path: run.path,
                                name: project?.name ?? run.path,
                              })
                            }
                          >
                            <Square className="h-3.5 w-3.5" />
                            Stop
                          </Button>
                        </li>
                      );
                    })}
                  </ul>
                )}
              </section>
            </>
          )}
        </div>
      </div>
    </div>
  );
};
