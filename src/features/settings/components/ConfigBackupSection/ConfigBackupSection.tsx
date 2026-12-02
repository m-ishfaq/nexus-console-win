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
      className="xl:col-span-2"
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
        <p className="flex items-start gap-2 py-2 text-sm text-fg-muted">
          <History className="mt-0.5 h-4 w-4 shrink-0 text-fg-subtle" aria-hidden />
          No snapshots yet. The first one includes every file that exists right now.
        </p>
      ) : (
        <ul className="divide-y divide-border">
          {snapshots.slice(0, 5).map((snapshot) => (
            <li
              key={snapshot.path}
              className="flex flex-wrap items-center justify-between gap-2 py-2 first:pt-0 last:pb-0"
            >
              <div className="flex min-w-0 items-center gap-3">
                <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-list text-fg-subtle">
                  <History className="h-4 w-4" aria-hidden />
                </span>
                <div className="min-w-0">
                  <p className="text-sm font-medium text-fg tabular-nums">
                    {when(snapshot.createdMs)}
                  </p>
                  <p
                    className="truncate text-xs text-fg-subtle"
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
