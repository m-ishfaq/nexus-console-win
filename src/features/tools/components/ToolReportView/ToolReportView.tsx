import { FolderGit2, Terminal } from 'lucide-react';
import { formatBytes, formatRelative } from '@/shared/lib/format';
import { EmptyState } from '@/shared/ui/EmptyState';
import { Spinner } from '@/shared/ui/Spinner';
import { StatusChip } from '@/shared/ui/StatusChip';
import { useToolReport } from '../../api/useToolReport';

/** Shared page body for the AI tools that keep local state worth showing.
 * Everything comes from one `tool_report` call, so all three pages explain
 * "installed but nothing here yet" the same way. */
export const ToolReportView = ({ id }: { id: string }) => {
  const report = useToolReport(id);

  if (report.isPending) {
    return (
      <div className="flex h-full items-center justify-center">
        <Spinner />
      </div>
    );
  }

  if (report.isError) {
    return (
      <div className="p-6">
        <div className="rounded-lg border border-danger/30 bg-danger-soft px-4 py-3 text-sm text-danger">
          {report.error instanceof Error ? report.error.message : 'Could not read local data'}
        </div>
      </div>
    );
  }

  const data = report.data;
  const projects = data.projects;

  return (
    <div className="flex h-full flex-col">
      <header className="border-b border-border px-6 py-4">
        <h1 className="text-lg font-semibold tracking-tight text-fg">{data.label}</h1>
        <p className="text-sm text-fg-muted tabular-nums">
          {data.installed
            ? `${projects.length} project${projects.length === 1 ? '' : 's'}${
                data.version ? ` · v${data.version}` : ''
              }`
            : 'Not installed on this machine'}
        </p>
      </header>

      <div className="min-h-0 flex-1 space-y-6 overflow-auto p-6">
        <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
          <div className="rounded-xl border border-border bg-paper px-4 py-3">
            <p className="text-xs text-fg-subtle">Status</p>
            <div className="mt-1">
              <StatusChip status={data.installed ? 'running' : 'notInstalled'} />
            </div>
          </div>
          <div className="rounded-xl border border-border bg-paper px-4 py-3">
            <p className="text-xs text-fg-subtle">Version</p>
            <p className="mt-1 text-sm text-fg tabular-nums">{data.version ?? '—'}</p>
          </div>
          <div className="min-w-0 rounded-xl border border-border bg-paper px-4 py-3">
            <p className="text-xs text-fg-subtle">CLI</p>
            <p
              className="mt-1 truncate font-mono text-xs text-fg"
              title={data.cliPath ?? undefined}
            >
              {data.cliPath ?? 'not on PATH'}
            </p>
          </div>
        </div>

        {data.note && (
          <p className="rounded-lg border border-border bg-paper px-4 py-3 text-sm text-fg-muted">
            {data.note}
          </p>
        )}

        {data.dataFiles.length > 0 && (
          <section className="overflow-hidden rounded-xl border border-border bg-paper">
            <header className="flex items-center gap-2 border-b border-border px-4 py-3">
              <Terminal className="h-4 w-4 text-fg-subtle" />
              <h2 className="text-sm font-semibold text-fg">Local data</h2>
            </header>
            <ul>
              {data.dataFiles.map((file) => (
                <li
                  key={`${file.label}-${file.path}`}
                  className="flex items-center justify-between gap-4 border-b border-border px-4 py-2.5 last:border-0"
                >
                  <div className="min-w-0">
                    <p className="text-sm text-fg">{file.label}</p>
                    <p className="truncate font-mono text-xs text-fg-subtle" title={file.path}>
                      {file.path}
                    </p>
                  </div>
                  <span className="shrink-0 text-xs text-fg-muted tabular-nums">
                    {file.sizeBytes != null ? formatBytes(file.sizeBytes) : 'folder'}
                  </span>
                </li>
              ))}
            </ul>
          </section>
        )}

        <section className="overflow-hidden rounded-xl border border-border bg-paper">
          <header className="border-b border-border px-4 py-3">
            <h2 className="text-sm font-semibold text-fg">Projects</h2>
          </header>
          {projects.length === 0 ? (
            <EmptyState
              icon={<FolderGit2 className="h-8 w-8" />}
              title="Nothing to list"
              description={
                data.installed
                  ? `${data.label} has not recorded any project on this machine yet.`
                  : `Install ${data.label} and open a project once; it will show up here.`
              }
            />
          ) : (
            <ul>
              {projects.map((project) => (
                <li
                  key={project.path}
                  className="flex items-center justify-between gap-4 border-b border-border px-4 py-3 last:border-b-0"
                >
                  <div className="min-w-0">
                    <p className="truncate text-sm font-medium text-fg">{project.name}</p>
                    <p className="truncate font-mono text-xs text-fg-muted" title={project.path}>
                      {project.path}
                    </p>
                  </div>
                  <div className="flex shrink-0 items-center gap-4 text-xs text-fg-muted tabular-nums">
                    {project.sessions != null && (
                      <span>
                        {project.sessions} session{project.sessions === 1 ? '' : 's'}
                      </span>
                    )}
                    <span className="w-24 text-right">
                      {project.lastUsedMs ? formatRelative(project.lastUsedMs) : '—'}
                    </span>
                  </div>
                </li>
              ))}
            </ul>
          )}
        </section>
      </div>
    </div>
  );
};
