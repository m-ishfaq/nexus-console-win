import { useEffect, useRef, useState } from 'react';
import { toast } from 'sonner';
import {
  Code2,
  ExternalLink,
  FileText,
  FolderKanban,
  FolderOpen,
  Play,
  Plus,
  RefreshCw,
  Square,
  TerminalSquare,
  Trash2,
  TriangleAlert,
} from 'lucide-react';
import { IpcError, type ProjectKind, type ProjectRun } from '@/shared/tauri';
import { formatDuration } from '@/shared/lib/format';
import { Button } from '@/shared/ui/Button';
import { EmptyState } from '@/shared/ui/EmptyState';
import { Spinner } from '@/shared/ui/Spinner';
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

const KIND_LABEL: Record<ProjectKind, string> = {
  laravel: 'Laravel',
  next: 'Next.js',
  vite: 'Vite',
  react: 'React',
  node: 'Node',
  php: 'PHP',
  unknown: 'Unrecognized',
};

const errorText = (error: unknown): string =>
  error instanceof IpcError || error instanceof Error
    ? error.message
    : 'Could not inspect that folder';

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

  // Follow the tail while it streams; only when the panel is open.
  useEffect(() => {
    if (!showOutput) return;
    const el = logRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [lineCount, showOutput]);

  return (
    <article className="rounded-xl border border-border bg-paper p-4">
      <div className="flex items-start justify-between gap-3">
        <div className="min-w-0">
          <h2 className="truncate text-sm font-semibold text-fg" title={project.name}>
            {project.name}
          </h2>
          <p className="truncate font-mono text-xs text-fg-subtle" title={project.path}>
            {project.path}
          </p>
          <div className="mt-1.5">
            <GitBadge path={project.path} enabled={!project.missing} />
          </div>
        </div>
        <span className="shrink-0 rounded-md bg-list px-1.5 py-0.5 text-xs text-fg-muted">
          {KIND_LABEL[project.kind]}
        </span>
      </div>

      {project.missing && (
        <p className="mt-3 flex items-start gap-2 rounded-md bg-warn-soft px-2.5 py-2 text-xs text-warn">
          <TriangleAlert className="mt-0.5 h-3.5 w-3.5 shrink-0" />
          <span>This folder is no longer there. Reconnect the drive, or remove the project.</span>
        </p>
      )}

      <dl className="mt-3 space-y-1.5 text-xs">
        <div className="flex items-baseline gap-2">
          <dt className="w-16 shrink-0 text-fg-subtle">Command</dt>
          <dd className="min-w-0">
            {project.devCommand ? (
              <code className="block truncate rounded bg-list px-1.5 py-0.5 font-mono text-fg">
                {project.devCommand}
              </code>
            ) : (
              <span className="text-fg-muted">No dev command detected</span>
            )}
          </dd>
        </div>
        <div className="flex items-baseline gap-2">
          <dt className="w-16 shrink-0 text-fg-subtle">Port</dt>
          <dd className="font-mono text-fg-muted">
            {run?.port != null ? (
              <>
                :{run.port} <span className="text-accent">live</span>
              </>
            ) : project.port != null ? (
              <>
                :{project.port} <span className="text-fg-subtle">detected</span>
              </>
            ) : (
              '—'
            )}
          </dd>
        </div>
        <div className="flex items-baseline gap-2">
          <dt className="w-16 shrink-0 text-fg-subtle">Package</dt>
          <dd className="text-fg-muted">{project.packageManager ?? '—'}</dd>
        </div>
      </dl>

      {!run && conflict && (
        <p className="mt-3 flex items-start gap-2 rounded-md bg-warn-soft px-2.5 py-2 text-xs text-warn">
          <TriangleAlert className="mt-0.5 h-3.5 w-3.5 shrink-0" />
          <span>
            Port :{project.port} is currently used by {conflict.name} (pid {conflict.pid}). Starting
            this project will move it to the next free port.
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

      <div className="mt-4 flex items-center justify-between gap-2">
        <div className="min-w-0 text-xs text-fg-muted">
          {run ? (
            <span className="inline-flex items-center gap-1.5 tabular-nums">
              <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-accent" aria-hidden />
              Running · pid {run.pid} · {formatDuration(run.uptimeSecs)}
              {run.port != null && ` · :${run.port}`}
            </span>
          ) : (
            <span>Stopped</span>
          )}
        </div>
        <div className="flex shrink-0 items-center gap-1">
          {run?.port != null && (
            <Button
              variant="secondary"
              size="sm"
              disabled={openUrl.isPending}
              onClick={() => openUrl.mutate(run.port!)}
              title={`Open http://127.0.0.1:${run.port} in the browser`}
            >
              <ExternalLink className="h-3.5 w-3.5" />
              Open
            </Button>
          )}
          <Button
            variant="ghost"
            size="sm"
            disabled={openEditor.isPending || project.missing}
            onClick={() => openEditor.mutate({ path: project.path })}
            title="Open this folder in your editor (VS Code / Cursor / Qoder)"
          >
            <Code2 className="h-3.5 w-3.5" />
            IDE
          </Button>
          <Button
            variant="ghost"
            size="sm"
            onClick={() => setShowOutput((open) => !open)}
            aria-expanded={showOutput}
            title={showOutput ? 'Hide output' : 'Show output'}
          >
            <TerminalSquare className="h-3.5 w-3.5" />
            {showOutput ? 'Hide output' : 'Output'}
          </Button>
          {run ? (
            <Button variant="dangerOutline" size="sm" onClick={onStop} disabled={busy}>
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
          <Button variant="dangerGhost" size="sm" onClick={onRemove} title="Remove from projects">
            <Trash2 className="h-3.5 w-3.5" />
            Remove
          </Button>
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

  // Warn about a detected port that something else is already holding, so a
  // project card never claims a port it hasn't actually bound.
  const projectPorts = projects.map((p) => p.port).filter((p): p is number => p != null);
  const ownPids = (runs.data ?? []).map((run) => run.pid);
  const { data: conflictData } = usePortConflicts(projectPorts, ownPids);
  const conflictByPort = new Map((conflictData ?? []).map((c) => [c.port, c]));
  const busyFor = (path: string) =>
    (launch.isPending && launch.variables?.path === path) ||
    (stop.isPending && stop.variables?.path === path);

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
        {add.isError && (
          <div className="mb-4 rounded-lg border border-danger/30 bg-danger-soft px-4 py-3 text-sm text-danger">
            {errorText(add.error)}
          </div>
        )}

        {!hydrated ? (
          <div className="grid grid-cols-1 gap-4 xl:grid-cols-2">
            {[0, 1].map((i) => (
              <div
                key={i}
                className="h-44 animate-pulse rounded-xl border border-border bg-paper"
                aria-hidden
              />
            ))}
          </div>
        ) : projects.length === 0 ? (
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
        ) : (
          <div className="grid grid-cols-1 gap-4 xl:grid-cols-2">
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
          </div>
        )}
      </div>
    </div>
  );
};
