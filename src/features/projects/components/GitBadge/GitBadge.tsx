import { ArrowDown, ArrowUp, GitBranch } from 'lucide-react';
import { useProjectGitStatus } from '../../api/useProjects';

/** Branch + working-tree state for one project folder. Renders nothing for a
 * folder that is not a git repository (or when git cannot answer), so a
 * non-repo project never grows a fake "clean" chip. */
export const GitBadge = ({ path, enabled = true }: { path: string; enabled?: boolean }) => {
  const { data } = useProjectGitStatus(path, enabled);
  if (!data?.isRepo) return null;

  const changes = data.staged + data.unstaged + data.untracked;
  const breakdown = [
    data.staged > 0 ? `${data.staged} staged` : null,
    data.unstaged > 0 ? `${data.unstaged} unstaged` : null,
    data.untracked > 0 ? `${data.untracked} untracked` : null,
  ]
    .filter(Boolean)
    .join(', ');
  const title = [
    data.branch ? `Branch ${data.branch}` : 'Detached HEAD',
    changes > 0 ? `${changes} changed${breakdown ? ` (${breakdown})` : ''}` : 'Working tree clean',
    data.ahead > 0 ? `${data.ahead} ahead` : null,
    data.behind > 0 ? `${data.behind} behind` : null,
    data.lastCommit
      ? `Last commit ${data.lastCommit.hash} · ${data.lastCommit.subject}`
      : 'No commits yet',
  ]
    .filter(Boolean)
    .join(' · ');

  return (
    <span
      title={title}
      className="inline-flex max-w-full items-center gap-1 overflow-hidden rounded border border-border px-1.5 py-0.5 font-mono text-[11px] text-fg-muted"
    >
      <GitBranch className="h-3 w-3 shrink-0 text-fg-subtle" aria-hidden />
      <span className="truncate">{data.branch ?? 'detached'}</span>
      {changes > 0 && <span className="shrink-0 text-warn">● {changes}</span>}
      {data.ahead > 0 && (
        <span className="inline-flex shrink-0 items-center text-fg-subtle">
          <ArrowUp className="h-2.5 w-2.5" aria-hidden />
          {data.ahead}
        </span>
      )}
      {data.behind > 0 && (
        <span className="inline-flex shrink-0 items-center text-fg-subtle">
          <ArrowDown className="h-2.5 w-2.5" aria-hidden />
          {data.behind}
        </span>
      )}
    </span>
  );
};
