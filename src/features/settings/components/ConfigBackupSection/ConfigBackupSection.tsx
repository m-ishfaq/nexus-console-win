import { ArchiveRestore, History, ShieldCheck } from 'lucide-react';
import { toast } from 'sonner';
import { Button } from '@/shared/ui/Button';
import { Spinner } from '@/shared/ui/Spinner';
import { SettingsSection } from '@/features/settings/components/SettingsSection';
import { useConfigBackupNow, useConfigBackups, useConfigRestore } from '../../api/useConfigBackup';

const when = (ms: number) => new Date(ms).toLocaleString();

/** Timestamped snapshots of the files Nexus owns, with a restore that can itself
 * be undone. The restore button shows the native confirmation raised in Rust. */
export const ConfigBackupSection = () => {
  const backups = useConfigBackups();
  const backupNow = useConfigBackupNow();
  const restore = useConfigRestore();
  const snapshots = backups.data ?? [];

  const runBackup = () => {
    backupNow.mutate(undefined, {
      onSuccess: (snapshot) =>
        toast.success(
          `Backed up ${snapshot.files.length} file${snapshot.files.length === 1 ? '' : 's'}`,
          { description: when(snapshot.createdMs) },
        ),
      onError: (error) => toast.error(error.message),
    });
  };

  const runRestore = (path: string) => {
    restore.mutate(path, {
      onSuccess: (result) => {
        if (result.restored.length === 0) {
          toast.warning('Nothing was restored');
          return;
        }
        toast.success(`Restored ${result.restored.length} file(s)`, {
          description: result.skipped.length
            ? `Skipped: ${result.skipped.join(', ')}. Restart Nexus to load the restored configuration.`
            : 'Restart Nexus to load the restored configuration.',
        });
      },
      // Closing the native confirmation is a cancel, not a failure.
      onError: (error) => {
        if (/cancel/i.test(error.message)) return;
        toast.error(error.message);
      },
    });
  };

  return (
    <SettingsSection
      icon={ArchiveRestore}
      title="Configuration backup"
      description="Settings, projects, managed services, sessions and startup profiles — snapshotted into Nexus's data folder. The newest ten are kept; nothing outside the app's own files is touched."
      action={
        <Button size="sm" variant="secondary" onClick={runBackup} disabled={backupNow.isPending}>
          {backupNow.isPending ? <Spinner /> : <ArchiveRestore className="h-3.5 w-3.5" />}
          {backupNow.isPending ? 'Backing up…' : 'Back up now'}
        </Button>
      }
    >
      {backups.isPending ? (
        <p className="flex items-center gap-2 py-2 text-sm text-fg-muted">
          <Spinner /> Looking for snapshots…
        </p>
      ) : backups.isError ? (
        <p className="py-2 text-sm text-danger">
          Could not read the backup folder: {backups.error.message}
        </p>
      ) : snapshots.length === 0 ? (
        <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border bg-list/40 px-4 py-7 text-center">
          <span className="flex h-9 w-9 items-center justify-center rounded-lg bg-paper text-fg-subtle ring-1 ring-border/60">
            <History className="h-4 w-4" aria-hidden />
          </span>
          <p className="text-sm font-medium text-fg">No snapshots yet</p>
          <p className="max-w-md text-xs text-fg-muted">
            Back up now to capture settings, projects, services and sessions. The first snapshot
            includes every file that exists right now.
          </p>
        </div>
      ) : (
        <ul className="flex flex-col gap-1.5">
          {snapshots.slice(0, 5).map((snapshot, index) => (
            <li
              key={snapshot.path}
              className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-border/60 bg-list/40 px-2.5 py-2 transition-colors hover:border-border-strong"
            >
              <div className="flex min-w-0 items-center gap-2.5">
                <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-paper text-fg-subtle ring-1 ring-border/50">
                  <History className="h-4 w-4" aria-hidden />
                </span>
                <div className="min-w-0">
                  <p className="flex flex-wrap items-center gap-1.5 text-[13px] font-medium text-fg tabular-nums">
                    {when(snapshot.createdMs)}
                    {index === 0 && (
                      <span className="rounded-full bg-accent-soft px-1.5 py-0.5 text-[9px] font-semibold tracking-wider text-accent uppercase">
                        Latest
                      </span>
                    )}
                  </p>
                  <p
                    className="truncate text-[11px] text-fg-subtle"
                    title={snapshot.files.map((file) => file.name).join(', ')}
                  >
                    {snapshot.files.length} file{snapshot.files.length === 1 ? '' : 's'} ·{' '}
                    {snapshot.files.map((file) => file.name).join(', ')}
                  </p>
                </div>
              </div>
              <Button
                size="sm"
                variant="ghost"
                onClick={() => runRestore(snapshot.path)}
                disabled={restore.isPending}
              >
                {restore.isPending ? <Spinner /> : <ShieldCheck className="h-3.5 w-3.5" />}
                Restore
              </Button>
            </li>
          ))}
        </ul>
      )}
    </SettingsSection>
  );
};
