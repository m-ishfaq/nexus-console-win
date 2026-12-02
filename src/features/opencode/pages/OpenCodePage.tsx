import { useState } from 'react';
import { ChevronRight, FolderGit2 } from 'lucide-react';
import { formatRelative } from '@/shared/lib/format';
import { EmptyState } from '@/shared/ui/EmptyState';
import { useOpenCodeProjects, useOpenCodeVersion } from '../api/useOpenCode';
import type { OpenCodeProject } from '../api/opencode.schema';
import { ProjectSessionsDialog } from '../components/ProjectSessionsDialog';

const SKELETON_ROWS = [0, 1, 2, 3];

const ProjectsSkeleton = () => (
  <div aria-hidden>
    {SKELETON_ROWS.map((i) => (
      <div
        key={i}
        className="flex items-center justify-between gap-4 border-b border-border px-4 py-3"
      >
        <div className="flex-1 space-y-2">
          <div className="h-4 w-40 animate-pulse rounded bg-list" />
          <div className="h-3 w-64 animate-pulse rounded bg-list" />
        </div>
        <div className="h-4 w-28 animate-pulse rounded bg-list" />
      </div>
    ))}
  </div>
);

/** OpenCode: the projects it has worked in, with session counts. Read-only —
 * nothing here launches or edits OpenCode's own data. */
export const OpenCodePage = () => {
  const version = useOpenCodeVersion();
  const projects = useOpenCodeProjects();
  const rows = projects.data ?? [];
  const [openProject, setOpenProject] = useState<OpenCodeProject | null>(null);

  const subtitle = projects.isPending
    ? 'Reading OpenCode data…'
    : `${rows.length} project${rows.length === 1 ? '' : 's'}${
        version.data ? ` · v${version.data}` : ''
      }`;

  return (
    <div className="flex h-full flex-col">
      <header className="border-b border-border px-6 py-4">
        <h1 className="text-lg font-semibold tracking-tight text-fg">OpenCode</h1>
        <p className="text-sm text-fg-muted tabular-nums">{subtitle}</p>
      </header>

      <div className="min-h-0 flex-1 overflow-auto p-6">
        <div className="overflow-hidden rounded-xl border border-border bg-paper">
          {projects.isPending ? (
            <ProjectsSkeleton />
          ) : projects.isError ? (
            <div className="px-4 py-6">
              <p className="text-sm font-medium text-fg">Couldn&rsquo;t read OpenCode data</p>
              <p className="mt-1 text-sm text-fg-muted">
                {projects.error instanceof Error
                  ? projects.error.message
                  : 'The OpenCode database could not be opened.'}
              </p>
            </div>
          ) : rows.length === 0 ? (
            <EmptyState
              icon={<FolderGit2 className="h-8 w-8" />}
              title="No OpenCode projects yet"
              description="Open a project in OpenCode once and it will show up here with its session count."
            />
          ) : (
            <ul>
              {rows.map((project) => (
                <li key={project.id} className="border-b border-border last:border-b-0">
                  <button
                    type="button"
                    onClick={() => setOpenProject(project)}
                    className="flex w-full items-center justify-between gap-4 px-4 py-3 text-left transition-colors hover:bg-list focus:outline-none focus-visible:ring-2 focus-visible:ring-accent focus-visible:ring-inset"
                    title="View this project’s sessions"
                  >
                    <div className="min-w-0">
                      <p className="truncate text-sm font-medium text-fg">{project.name}</p>
                      <p className="truncate font-mono text-xs text-fg-muted">{project.path}</p>
                    </div>
                    <div className="flex shrink-0 items-center gap-4 text-xs text-fg-muted tabular-nums">
                      <span>
                        {project.sessions} session{project.sessions === 1 ? '' : 's'}
                      </span>
                      <span className="w-24 text-right">
                        {project.lastActiveMs ? formatRelative(project.lastActiveMs) : '—'}
                      </span>
                      <ChevronRight className="h-4 w-4 shrink-0 text-fg-subtle" />
                    </div>
                  </button>
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>

      <ProjectSessionsDialog
        key={openProject?.id ?? 'none'}
        project={openProject}
        onClose={() => setOpenProject(null)}
      />
    </div>
  );
};
